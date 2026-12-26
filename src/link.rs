//! Owns the keyboard on a background thread so the window never waits for USB.
use crate::prefs::keyboard_id;
use crate::snap::{Rule, SnapTap};
use anyhow::{Result, anyhow};
use rk_protocol::transport::{self, Found};
use rk_protocol::{HidApi, Keyboard, Live, State, kv, sim::SimKeyboard, slot};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Work to run against the connected keyboard.
pub type Job = Box<dyn FnOnce(&mut Keyboard, &mut State) -> Result<()> + Send>;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Usb(Found),
    Demo,
}

pub enum Command {
    Connect(Source),
    Disconnect,
    Run(Job),
    /// Starts (with or without raw sensor data) or stops live key readings.
    Watch(Option<bool>),
    Calibrate(bool),
    SnapTap(Rule),
    /// Look for keyboards now, and for a few seconds more as they start up.
    Look,
}

pub enum Event {
    Devices(Vec<Found>),
    Connected(Box<State>),
    /// The keyboard went away or was closed; carries the reason unless asked for.
    Disconnected(Option<String>),
    /// All commands up to `done` have run; this is what the keyboard now holds.
    State {
        done: u64,
        state: Box<State>,
    },
    Failed(String),
    Live(Box<Live>),
    /// Snap tap went on or off, or (`None`) Windows refused it.
    SnapTap(Option<bool>),
}

pub struct Link {
    tx: Option<Sender<Command>>,
    rx: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
    sent: u64,
}

impl Link {
    /// `wake` is called whenever an event is waiting.
    pub fn start(wake: impl Fn() + Send + 'static) -> Self {
        Self::new(wake, None)
    }

    /// Only looks for keyboards after [`Command::Look`], and otherwise sleeps.
    pub fn on_demand(wake: impl Fn() + Send + 'static) -> Self {
        Self::new(wake, Some(0))
    }

    fn new(wake: impl Fn() + Send + 'static, looks: Option<u8>) -> Self {
        let (tx, commands) = channel();
        let (events, rx) = channel();
        let thread = std::thread::spawn(move || {
            Worker {
                events,
                wake: Box::new(wake),
                conn: None,
                watch: None,
                calibrating: false,
                seen: None,
                rule: Rule::default(),
                snap: None,
                plugged: HashMap::new(),
                looks,
            }
            .run(commands)
        });
        Link { tx: Some(tx), rx, thread: Some(thread), sent: 0 }
    }

    pub fn send(&mut self, c: Command) {
        self.sent += 1;
        if let Some(tx) = &self.tx {
            let _ = tx.send(c);
        }
    }

    /// True once the keyboard has caught up with everything sent so far.
    pub fn is_latest(&self, done: u64) -> bool {
        done == self.sent
    }

    pub fn poll(&self) -> Option<Event> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Link {
    /// Lets queued changes finish and be saved.
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Connection {
    source: Source,
    keyboard: Keyboard,
    state: State,
    /// Something was changed, so the keyboard has something to save.
    changed: bool,
}

struct Worker {
    events: Sender<Event>,
    wake: Box<dyn Fn() + Send>,
    conn: Option<Connection>,
    watch: Option<bool>,
    calibrating: bool,
    seen: Option<Vec<Found>>,
    /// Snap tap is looked after here because this thread also runs while the window
    /// is minimized, and notices keyboards coming and going.
    rule: Rule,
    snap: Option<SnapTap>,
    plugged: HashMap<std::ffi::CString, Plugged>,
    /// How many more times to look for keyboards; `None` is for ever.
    looks: Option<u8>,
}

/// A keyboard that is plugged in, whether or not the user has selected it.
#[derive(Default)]
struct Plugged {
    id: Option<String>,
    tries: u8,
}

/// One more than a silent keyboard is asked.
const LOOKS: u8 = 6;
const SCAN_EVERY: Duration = Duration::from_millis(1000);
/// Commands still arrive at once.
const ASLEEP: Duration = Duration::from_secs(24 * 3600);
const FRAME: Duration = Duration::from_millis(25);

impl Worker {
    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
        (self.wake)();
    }

    fn run(mut self, commands: Receiver<Command>) {
        let mut api = HidApi::new().ok();
        let mut next_scan = Instant::now();
        let mut done = 0;
        loop {
            let now = Instant::now();
            if self.looks != Some(0) && now >= next_scan {
                self.scan(&mut api);
                next_scan = Instant::now() + SCAN_EVERY;
                self.looks = self.looks.map(|n| n - 1);
            }
            let wait = match (self.watch, &self.conn) {
                (Some(_), Some(_)) => FRAME,
                _ if self.looks == Some(0) => ASLEEP,
                _ => next_scan.saturating_duration_since(Instant::now()),
            };
            let mut dirty = false;
            let mut next = commands.recv_timeout(wait).map_err(|e| e == RecvTimeoutError::Disconnected);
            // Work through everything queued, then report the result once.
            loop {
                match next {
                    Ok(c) => {
                        done += 1;
                        dirty |= self.handle(&mut api, c);
                    }
                    Err(true) => return self.close(),
                    Err(false) => break,
                }
                next = commands.try_recv().map_err(|e| e == TryRecvError::Disconnected);
            }
            if let (true, Some(c)) = (dirty, &self.conn) {
                self.emit(Event::State { done, state: Box::new(c.state.clone()) });
            }
            if let (Some(adc), Some(c)) = (self.watch, &mut self.conn) {
                match c.keyboard.live(adc) {
                    Ok(l) => self.emit(Event::Live(Box::new(l))),
                    Err(e) => {
                        self.watch = None;
                        self.emit(Event::Failed(format!("Live readings stopped: {e:#}")));
                    }
                }
            }
        }
    }

    /// Notices keyboards coming and going, and profile changes made on the keyboard.
    fn scan(&mut self, api: &mut Option<HidApi>) {
        if api.is_none() {
            *api = HidApi::new().ok();
        }
        let Some(api) = api else { return };
        let Ok(found) = transport::list(api) else { return };
        let gone = matches!(&self.conn, Some(Connection { source: Source::Usb(f), .. }) if !found.contains(f));
        self.identify(api, &found);
        if self.seen.as_ref() != Some(&found) {
            self.emit(Event::Devices(found.clone()));
            self.seen = Some(found);
        }
        self.update_snap();
        if gone {
            self.drop_connection(Some("The keyboard was disconnected.".into()));
            self.update_snap();
            return;
        }
        if self.watch.is_none()
            && let Some(c) = &mut self.conn
            && let Ok(p) = c.keyboard.active_profile()
            && p != c.state.profile
            && let Ok(s) = c.keyboard.read_state(c.state.pid)
        {
            c.state = s;
            let state = Box::new(c.state.clone());
            self.emit(Event::Connected(state));
        }
    }

    /// Asks new keyboards who they are, but only if the answer matters.
    fn identify(&mut self, api: &HidApi, found: &[Found]) {
        self.plugged.retain(|path, _| found.iter().any(|f| f.path == *path));
        if self.rule.keyboards.is_empty() {
            return;
        }
        for f in found {
            let p = self.plugged.entry(f.path.clone()).or_default();
            // One that was just plugged in may need a moment; a silent one is left alone.
            if p.id.is_some() || p.tries >= 5 {
                continue;
            }
            p.tries += 1;
            p.id = match &self.conn {
                Some(c) if c.source == Source::Usb(f.clone()) => Some(keyboard_id(c.state.pid, &c.state.info.serial)),
                _ => transport::open(api, f)
                    .and_then(|t| Keyboard::new(t).info())
                    .ok()
                    .map(|i| keyboard_id(f.pid, &i.serial)),
            };
        }
    }

    fn update_snap(&mut self) {
        let selected = self.conn.as_ref().map(|c| keyboard_id(c.state.pid, &c.state.info.serial));
        let mut present = self.plugged.values().filter_map(|p| p.id.as_ref()).chain(&selected);
        let want = self.rule.always || present.any(|id| self.rule.keyboards.contains(id));
        if want == self.snap.is_some() {
            return;
        }
        self.snap = want.then(SnapTap::start).flatten();
        if want && self.snap.is_none() {
            // Not tried again until the user changes something.
            self.rule = Rule::default();
            self.emit(Event::SnapTap(None));
        } else {
            self.emit(Event::SnapTap(Some(want)));
        }
    }

    fn drop_connection(&mut self, why: Option<String>) {
        self.conn = None;
        self.watch = None;
        self.calibrating = false;
        self.emit(Event::Disconnected(why));
    }

    fn open(&self, api: &mut Option<HidApi>, source: Source) -> Result<Connection> {
        let (mut keyboard, pid) = match &source {
            Source::Demo => (Keyboard::new(SimKeyboard::animated()), 5638),
            Source::Usb(f) => {
                let api = api.as_ref().ok_or_else(|| anyhow!("Windows HID is not available"))?;
                (Keyboard::new(transport::open(api, f)?), f.pid)
            }
        };
        let mut state = keyboard.read_state(pid)?;
        if source == Source::Demo {
            // Give the simulated keyboard its usual Fn-layer functions.
            let layers: Vec<_> = state
                .keys
                .iter()
                .flat_map(|k| (0..4).map(|l| kv(k.code, slot::FN0 + l, crate::defaults::factory(pid, k, l))))
                .collect();
            keyboard.write_values(&mut state, &layers)?;
        }
        Ok(Connection { source, keyboard, state, changed: false })
    }

    /// Returns whether the interface needs a fresh copy of the state.
    fn handle(&mut self, api: &mut Option<HidApi>, c: Command) -> bool {
        match c {
            Command::Connect(source) => {
                self.close();
                match self.open(api, source) {
                    Ok(c) => {
                        self.emit(Event::Connected(Box::new(c.state.clone())));
                        self.conn = Some(c);
                    }
                    Err(e) => self.drop_connection(Some(format!("Could not connect: {e:#}"))),
                }
                self.update_snap();
                false
            }
            Command::Disconnect => {
                self.close();
                self.drop_connection(None);
                self.update_snap();
                false
            }
            Command::Run(job) => {
                let Some(c) = &mut self.conn else { return false };
                c.changed = true;
                if let Err(e) = job(&mut c.keyboard, &mut c.state) {
                    // Show what the keyboard really holds after a failure.
                    match c.keyboard.read_state(c.state.pid) {
                        Ok(s) => {
                            c.state = s;
                            self.emit(Event::Failed(format!("{e:#}")));
                        }
                        Err(_) => self.drop_connection(Some(format!("Lost the keyboard: {e:#}"))),
                    }
                }
                true
            }
            Command::SnapTap(rule) => {
                self.rule = rule;
                self.update_snap();
                true
            }
            Command::Look => {
                self.looks = self.looks.map(|_| LOOKS);
                false
            }
            Command::Watch(w) => {
                self.watch = w;
                true
            }
            Command::Calibrate(on) => {
                let Some(c) = &mut self.conn else { return false };
                c.changed = true;
                match c.keyboard.calibration(on) {
                    Ok(()) => {
                        self.calibrating = on;
                        self.watch = on.then_some(true);
                    }
                    Err(e) => self.emit(Event::Failed(format!("Calibration: {e:#}"))),
                }
                true
            }
        }
    }

    /// Leaves the keyboard in a normal, saved state.
    fn close(&mut self) {
        self.watch = None;
        if let Some(mut c) = self.conn.take() {
            if self.calibrating {
                let _ = c.keyboard.calibration(false);
                self.calibrating = false;
            }
            if c.changed {
                let _ = c.keyboard.save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_demand_looks_only_when_told() {
        let mut l = Link::on_demand(|| {});
        std::thread::sleep(Duration::from_millis(300));
        assert!(l.poll().is_none(), "asleep");
        l.send(Command::Look);
        wait(&l, |e| matches!(e, Event::Devices(_)).then_some(()));
    }

    /// Run by hand with a keyboard attached. Only asks it who it is.
    #[test]
    #[ignore = "needs a real keyboard"]
    fn real_keyboard_turns_snap_tap_on_by_itself() {
        let mut api = HidApi::new().unwrap();
        let f = transport::list(&mut api).unwrap().into_iter().next().expect("no keyboard");
        let who = || keyboard_id(f.pid, &Keyboard::new(transport::open(&api, &f).unwrap()).info().unwrap().serial);
        let id = who();
        assert_eq!(id, who(), "the same keyboard has the same id");
        let snap = |l: &Link| wait(l, |e| if let Event::SnapTap(s) = e { Some(s) } else { None });
        // As in the system tray.
        let mut l = Link::on_demand(|| {});
        l.send(Command::SnapTap(Rule { always: false, keyboards: [id.clone()].into() }));
        l.send(Command::Look);
        assert_eq!(snap(&l), Some(true));
        drop(l);
        let mut l = Link::start(|| {});
        l.send(Command::SnapTap(Rule { always: false, keyboards: [id].into() }));
        assert_eq!(snap(&l), Some(true));
        l.send(Command::SnapTap(Rule { always: false, keyboards: [keyboard_id(f.pid, "another one")].into() }));
        assert_eq!(snap(&l), Some(false));
        l.send(Command::Disconnect);
        wait(&l, |e| match e {
            Event::Disconnected(_) => Some(()),
            Event::SnapTap(s) => panic!("another keyboard's setting was used: {s:?}"),
            _ => None,
        });
    }

    fn wait<T>(l: &Link, mut f: impl FnMut(Event) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            match l.poll() {
                Some(e) => {
                    if let Some(v) = f(e) {
                        return v;
                    }
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        panic!("no event");
    }

    #[test]
    fn jobs_run_in_order_and_failures_restore_the_view() {
        let mut l = Link::start(|| {});
        l.send(Command::Connect(Source::Demo));
        let s = wait(&l, |e| if let Event::Connected(s) = e { Some(s) } else { None });
        assert_eq!(s.keys.len(), 84);
        for v in [100, 200, 300] {
            l.send(Command::Run(Box::new(move |k, s| k.write_values(s, &[kv(4, slot::ACTUATION, v)]))));
        }
        let sent = l.sent;
        let s = wait(&l, |e| match e {
            Event::State { done, state } if done == sent => Some(state),
            _ => None,
        });
        assert_eq!(s.key(4).unwrap().get(slot::ACTUATION), 300);
        l.send(Command::Run(Box::new(|_, s| {
            s.profile = 3;
            anyhow::bail!("nope")
        })));
        let msg = wait(&l, |e| if let Event::Failed(m) = e { Some(m) } else { None });
        assert_eq!(msg, "nope");
        let s = wait(&l, |e| if let Event::State { state, .. } = e { Some(state) } else { None });
        assert_eq!(s.profile, 0);
        l.send(Command::Watch(Some(true)));
        wait(&l, |e| matches!(e, Event::Live(_)).then_some(()));
    }
}
