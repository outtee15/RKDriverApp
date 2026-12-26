//! Snap tap for W/S and A/D on any keyboard: of two opposite keys the one pressed
//! last counts, and letting go of it brings the other back if it is still held.
//!
//! This sits in the path of every key press on the PC, so the hook has a thread of
//! its own at the highest priority and never locks, allocates, draws or waits.
//! While snap tap is off there is no hook at all.
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadInformation, SetThreadPriority,
    THREAD_POWER_THROTTLING_CURRENT_VERSION, THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE,
    THREAD_PRIORITY_TIME_CRITICAL, ThreadPowerThrottling,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_QUIT,
};

/// Places of the keys on the keyboard, so other layouts keep the same four keys.
/// Opposites are two apart: W-S and A-D.
const SCANCODES: [u16; 4] = [0x11, 0x1E, 0x1F, 0x20];
pub const NAMES: [&str; 4] = ["W", "A", "S", "D"];
#[cfg(not(test))]
fn codes() -> &'static [u16; 4] {
    &SCANCODES
}
#[cfg(test)]
use tests::codes;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    /// Windows handles the key itself; the usual case, nothing is added.
    Pass,
    Drop,
    /// Release the first key and press the second in one go.
    Swap(usize, usize),
}

/// One bit for each key.
#[derive(Clone, Copy, Default)]
struct Keys {
    held: u8,
    sent: u8,
}

impl Keys {
    fn press(&mut self, k: usize) -> Act {
        let (me, other) = (1 << k, 1 << (k ^ 2));
        if self.held & me != 0 {
            // Auto-repeat of a held key.
            return if self.sent & me != 0 { Act::Pass } else { Act::Drop };
        }
        self.held |= me;
        self.sent |= me;
        if self.sent & other != 0 {
            self.sent &= !other;
            return Act::Swap(k ^ 2, k);
        }
        Act::Pass
    }

    fn release(&mut self, k: usize) -> Act {
        let (me, other) = (1 << k, 1 << (k ^ 2));
        if self.held & me == 0 {
            // Was already down when snap tap started.
            return Act::Pass;
        }
        self.held &= !me;
        if self.sent & me == 0 {
            return Act::Drop;
        }
        self.sent &= !me;
        if self.held & other != 0 {
            self.sent |= other;
            return Act::Swap(k, k ^ 2);
        }
        Act::Pass
    }

    fn forget(&mut self, k: usize) {
        self.held &= !(1 << k);
        self.sent &= !(1 << k);
    }
}

thread_local! {
    static KEYS: Cell<Keys> = const { Cell::new(Keys { held: 0, sent: 0 }) };
}
/// Copies for the page to look at; the hook only ever writes them.
static HELD: AtomicU8 = AtomicU8::new(0);
static SENT: AtomicU8 = AtomicU8::new(0);

fn send(up: usize, down: usize) -> bool {
    let key = |k: usize, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: 0, wScan: codes()[k], dwFlags: KEYEVENTF_SCANCODE | flags, time: 0, dwExtraInfo: 0 },
        },
    };
    let both = [key(up, KEYEVENTF_KEYUP), key(down, 0)];
    // SAFETY: the array outlives the call and its length and item size are given.
    unsafe { SendInput(2, both.as_ptr(), size_of::<INPUT>() as i32) != 0 }
}

/// Whether the event is swallowed.
fn handle(e: &KBDLLHOOKSTRUCT) -> bool {
    let Some(k) = codes().iter().position(|s| *s as u32 == e.scanCode) else { return false };
    #[cfg(test)]
    let (made_up, stale_check) = tests::rules(e);
    #[cfg(not(test))]
    let (made_up, stale_check) = (e.flags & LLKHF_INJECTED != 0, true);
    // Keys made by programs, this one included, are left alone.
    if e.flags & LLKHF_EXTENDED != 0 || made_up {
        return false;
    }
    let mut keys = KEYS.get();
    let act = if e.flags & LLKHF_UP != 0 {
        keys.release(k)
    } else {
        let other = k ^ 2;
        // A release can be missed, for example on the lock screen. Windows knows.
        // SAFETY: plain query.
        if stale_check && keys.sent & (1 << other) != 0 && unsafe { GetAsyncKeyState(VK.get()[other] as i32) } >= 0 {
            keys.forget(other);
            keys.forget(k);
        }
        let mut vk = VK.get();
        vk[k] = e.vkCode as u8;
        VK.set(vk);
        keys.press(k)
    };
    // Stored first: sending calls this hook again for the new events.
    KEYS.set(keys);
    HELD.store(keys.held, Relaxed);
    SENT.store(keys.sent, Relaxed);
    match act {
        Act::Pass => false,
        Act::Drop => true,
        // If Windows refuses, the real key goes through instead of getting lost.
        Act::Swap(up, down) => send(up, down),
    }
}

thread_local! {
    static VK: Cell<[u8; 4]> = const { Cell::new([0; 4]) };
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: for HC_ACTION Windows passes a valid KBDLLHOOKSTRUCT.
    unsafe {
        if code == HC_ACTION as i32 && handle(&*(lp as *const KBDLLHOOKSTRUCT)) {
            return 1;
        }
        CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
    }
}

/// For key `k` of [`NAMES`]: is it held, and does Windows see it as pressed.
pub fn key(k: usize) -> (bool, bool) {
    (HELD.load(Relaxed) & (1 << k) != 0, SENT.load(Relaxed) & (1 << k) != 0)
}

/// When snap tap should be on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    pub always: bool,
    /// Keyboards that turn it on while they are plugged in.
    pub keyboards: std::collections::BTreeSet<String>,
}

/// Snap tap is on for as long as this exists.
pub struct SnapTap {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl SnapTap {
    pub fn start() -> Option<Self> {
        let (ready, started) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            // SAFETY: the hook lives on this thread, which runs the message loop it needs.
            unsafe {
                SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                // Windows slows down programs in the background, which is where this runs during a game.
                let full_speed = THREAD_POWER_THROTTLING_STATE {
                    Version: THREAD_POWER_THROTTLING_CURRENT_VERSION,
                    ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
                    StateMask: 0,
                };
                SetThreadInformation(
                    GetCurrentThread(),
                    ThreadPowerThrottling,
                    (&raw const full_speed).cast(),
                    size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
                );
                let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(std::ptr::null()), 0);
                let _ = ready.send((!h.is_null()).then(|| GetCurrentThreadId()));
                if h.is_null() {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
                UnhookWindowsHookEx(h);
            }
            HELD.store(0, Relaxed);
            SENT.store(0, Relaxed);
        });
        let thread_id = started.recv().ok()??;
        Some(SnapTap { thread_id, thread: Some(thread) })
    }
}

impl Drop for SnapTap {
    fn drop(&mut self) {
        // SAFETY: posting to a thread id is harmless even if it already ended.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    const W: usize = 0;
    const A: usize = 1;
    const S: usize = 2;
    const D: usize = 3;

    #[test]
    fn last_key_wins_and_the_first_comes_back() {
        let mut k = Keys::default();
        assert_eq!(k.press(A), Act::Pass);
        assert_eq!(k.press(A), Act::Pass, "repeat");
        assert_eq!(k.press(D), Act::Swap(A, D));
        assert_eq!(k.press(A), Act::Drop, "repeat of the key that lost");
        assert_eq!(k.release(D), Act::Swap(D, A));
        assert_eq!(k.release(A), Act::Pass);
        assert_eq!((k.held, k.sent), (0, 0));
    }

    #[test]
    fn letting_go_of_the_losing_key_changes_nothing() {
        let mut k = Keys::default();
        k.press(W);
        assert_eq!(k.press(S), Act::Swap(W, S));
        assert_eq!(k.release(W), Act::Drop);
        assert_eq!(k.release(S), Act::Pass);
        assert_eq!(k.release(S), Act::Pass, "unknown release");
    }

    /// Every order of presses and releases: opposites are never down together, a held
    /// key always counts unless its opposite does, and nothing stays stuck.
    #[test]
    fn no_order_of_keys_gets_stuck() {
        for n in 0..8u32.pow(7) {
            let (mut k, mut seen, mut n) = (Keys::default(), 0u8, n);
            let mut step = |k: &mut Keys, key: usize, down: bool| {
                let act = if down { k.press(key) } else { k.release(key) };
                match act {
                    Act::Pass if down => seen |= 1 << key,
                    Act::Pass => seen &= !(1 << key),
                    Act::Drop => {}
                    Act::Swap(up, new) => seen = seen & !(1 << up) | 1 << new,
                }
                assert_eq!(seen, k.sent);
                assert!(seen & 5 != 5 && seen & 10 != 10);
                for pair in [5, 10] {
                    assert_eq!(seen & pair != 0, k.held & pair != 0);
                }
            };
            for _ in 0..7 {
                step(&mut k, (n % 4) as usize, n % 8 < 4);
                n /= 8;
            }
            for key in 0..4 {
                step(&mut k, key, false);
            }
            assert_eq!((k.held, k.sent), (0, 0));
        }
    }

    const TEST_MARK: usize = 0x524B_5445;
    /// F21 to F24 instead of WASD, so real typing and these tests cannot meet.
    static STAND_INS: AtomicBool = AtomicBool::new(false);
    static SWALLOW: AtomicBool = AtomicBool::new(true);

    pub fn codes() -> &'static [u16; 4] {
        if STAND_INS.load(Relaxed) { &[0x6C, 0x6D, 0x6E, 0x76] } else { &SCANCODES }
    }

    /// Whether to leave the event alone, and whether to ask Windows about missed releases.
    /// Swallowed keys never reach Windows' own key state, so it only knows those let through.
    pub fn rules(e: &KBDLLHOOKSTRUCT) -> (bool, bool) {
        let marked = e.dwExtraInfo == TEST_MARK;
        (e.flags & LLKHF_INJECTED != 0 && !marked, !marked || !SWALLOW.load(Relaxed))
    }

    static SEEN: Mutex<Vec<(usize, bool, Instant)>> = Mutex::new(vec![]);

    /// Called after snap tap's hook. Notes made-up WASD keys and keeps them from every other program.
    unsafe extern "system" fn watch(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let now = Instant::now();
        let e = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        if let Some(k) = codes().iter().position(|s| *s as u32 == e.scanCode) {
            SEEN.lock().unwrap().push((k, e.flags & LLKHF_UP == 0, now));
            if e.flags & LLKHF_INJECTED != 0 && SWALLOW.load(Relaxed) {
                return 1;
            }
        }
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
    }

    fn tap(k: usize, down: bool) {
        let flags = KEYEVENTF_SCANCODE | if down { 0 } else { KEYEVENTF_KEYUP };
        let ki = KEYBDINPUT { wVk: 0, wScan: codes()[k], dwFlags: flags, time: 0, dwExtraInfo: TEST_MARK };
        let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
        assert_eq!(unsafe { SendInput(1, &i, size_of::<INPUT>() as i32) }, 1);
    }

    /// Microseconds until `n` more events have arrived.
    fn timed(k: usize, down: bool, n: usize) -> f64 {
        SEEN.lock().unwrap().clear();
        let start = Instant::now();
        tap(k, down);
        while SEEN.lock().unwrap().len() < n {
            assert!(
                start.elapsed() < Duration::from_secs(1),
                "event lost: {} {} wanted {n}, saw {:?}, held {:04b}, sent {:04b}",
                NAMES[k],
                if down { "press" } else { "release" },
                SEEN.lock().unwrap().iter().map(|e| (NAMES[e.0], e.1)).collect::<Vec<_>>(),
                HELD.load(Relaxed),
                SENT.load(Relaxed),
            );
            std::thread::yield_now();
        }
        let last = SEEN.lock().unwrap().last().unwrap().2;
        (last - start).as_secs_f64() * 1e6
    }

    fn report(what: &str, mut v: Vec<f64>) -> f64 {
        v.sort_by(f64::total_cmp);
        let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
        println!("{what:<34} median {:6.1} us   99% {:6.1} us   worst {:6.1} us", at(0.5), at(0.99), v[v.len() - 1]);
        at(0.5)
    }

    /// Run by hand: `cargo test --release snap_tap_with_real_events -- --ignored --nocapture`
    #[test]
    #[ignore = "puts real key events through Windows"]
    fn snap_tap_with_real_events() {
        STAND_INS.store(true, Relaxed);
        let (ready, started) = std::sync::mpsc::channel();
        let watcher = std::thread::spawn(move || unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(watch), GetModuleHandleW(std::ptr::null()), 0);
            assert!(!h.is_null());
            ready.send(GetCurrentThreadId()).unwrap();
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
            UnhookWindowsHookEx(h);
        });
        let watcher_id = started.recv().unwrap();
        const N: usize = 1500;
        let rest = || std::thread::sleep(Duration::from_micros(500));
        let plain = |v: &mut Vec<f64>| {
            for down in [true, false] {
                v.push(timed(A, down, 1));
                rest();
            }
        };
        let (mut off, mut on, mut swap) = (vec![], vec![], vec![]);
        (0..N).for_each(|_| plain(&mut off));

        let snap = SnapTap::start().expect("hook");
        (0..N).for_each(|_| plain(&mut on));
        for _ in 0..N {
            timed(A, true, 1);
            swap.push(timed(D, true, 2));
            let order: Vec<_> = SEEN.lock().unwrap().iter().map(|e| (e.0, e.1)).collect();
            assert_eq!(order, [(A, false), (D, true)]);
            assert_eq!((key(A), key(D)), ((true, false), (true, true)));
            swap.push(timed(D, false, 2));
            let order: Vec<_> = SEEN.lock().unwrap().iter().map(|e| (e.0, e.1)).collect();
            assert_eq!(order, [(D, false), (A, true)]);
            timed(A, false, 1);
            rest();
        }
        // The same through all of Windows, checking what programs would see.
        SWALLOW.store(false, Relaxed);
        let down = |k: usize| unsafe { GetAsyncKeyState(0x84 + k as i32) } < 0;
        let sees = |a, b, want: (bool, bool)| {
            rest();
            assert_eq!((down(a), down(b)), want, "{} and {}", NAMES[a], NAMES[b]);
        };
        for _ in 0..100 {
            for (first, second) in [(A, D), (D, A), (W, S), (S, W)] {
                timed(first, true, 1);
                sees(first, second, (true, false));
                timed(second, true, 2);
                sees(first, second, (false, true));
                timed(second, false, 2);
                sees(first, second, (true, false));
                timed(first, false, 1);
                sees(first, second, (false, false));
            }
        }
        // A release that snap tap never heard of must not revive the key later.
        timed(A, true, 1);
        rest();
        let up = KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP;
        let ki = KEYBDINPUT { wVk: 0, wScan: codes()[A], dwFlags: up, time: 0, dwExtraInfo: 0 };
        let missed = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
        unsafe { SendInput(1, &missed, size_of::<INPUT>() as i32) };
        rest();
        timed(D, true, 1);
        sees(A, D, (false, true));
        timed(D, false, 1);
        sees(A, D, (false, false));
        drop(snap);
        unsafe { PostThreadMessageW(watcher_id, WM_QUIT, 0, 0) };
        watcher.join().unwrap();
        let base = report("snap tap off", off);
        let normal = report("snap tap on, one key", on) - base;
        let both = report("snap tap on, switching sides", swap) - base;
        println!("added by snap tap: {normal:.1} us for one key, {both:.1} us when switching");
        assert!(normal < 200.0 && both < 400.0, "too slow");
    }
}
