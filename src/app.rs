//! Window frame, navigation and everything the pages share.
use crate::layout::{self, Layout};
use crate::link::{Command, Event, Link, Source};
use crate::macros::Library;
use crate::prefs::{Look, Prefs, keyboard_id};
use crate::recorder::Recorder;
use crate::snap::Rule;
use crate::{board, keys, pages, theme};
use eframe::egui::{self, *};
use rk_install::Startup;
use rk_protocol::transport::Found;
use rk_protocol::{Adv, Key, Keyboard, Live, State, adv_type, models, slot};
use std::sync::Arc;

pub const SITE: &str = "https://drive.rkgaming.com/";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Keys,
    Performance,
    Advanced,
    Macros,
    Lighting,
    SnapTap,
    Settings,
}

pub const NAV: [(Page, &str); 8] = [
    (Page::Home, "Home"),
    (Page::Keys, "Key Settings"),
    (Page::Performance, "Performance Settings"),
    (Page::Advanced, "Advanced Keys"),
    (Page::Macros, "Macro Manager"),
    (Page::Lighting, "Lighting Mode"),
    (Page::SnapTap, "WASD Snap Tap"),
    (Page::Settings, "Settings"),
];

/// Actions that ask first.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    RestoreKeys,
    RestoreColors,
    RestoreFactory,
    PollingRate(u8),
    RemoveMacro(usize),
    ClearLocal,
}

struct Toast {
    text: String,
    error: bool,
    until: f64,
}

pub struct App {
    pub link: Link,
    pub state: Option<Arc<State>>,
    pub layout: Layout,
    pub page: Page,
    pub live: Option<Live>,
    pub library: Library,
    pub prefs: Prefs,
    /// Starting with Windows; Windows itself remembers it.
    pub startup: Option<Startup>,
    pub ask: Option<Ask>,
    pub recorder: Option<Recorder>,
    /// Whether snap tap is working right now, for whichever reason.
    pub snap_on: bool,
    pub keys: pages::keys::View,
    pub perf: pages::performance::View,
    pub adv: pages::advanced::View,
    pub macros: pages::macros::View,
    pub light: pages::lighting::View,
    pub source: Option<Source>,
    /// Open the first keyboard found without being asked.
    pub auto_select: bool,
    connecting: bool,
    /// Failed attempts in a row to open a keyboard.
    failures: u8,
    /// Keyboard to pick up again after it went away by itself.
    lost: Option<(Found, f64)>,
    devices: Vec<Found>,
    watching: Option<bool>,
    toast: Option<Toast>,
}

impl App {
    pub fn new(ctx: &Context, demo: bool, library: (Library, Option<String>), prefs: Prefs) -> Self {
        theme::install(ctx);
        ctx.set_theme(preference(prefs.look));
        let wake = ctx.clone();
        let mut app = App {
            link: Link::start(move || wake.request_repaint()),
            state: None,
            layout: Layout::default(),
            page: Page::Home,
            live: None,
            library: library.0,
            prefs,
            startup: None,
            ask: None,
            recorder: None,
            snap_on: false,
            keys: Default::default(),
            perf: Default::default(),
            adv: Default::default(),
            macros: Default::default(),
            light: Default::default(),
            source: None,
            auto_select: false,
            connecting: false,
            failures: 0,
            lost: None,
            devices: vec![],
            watching: None,
            toast: None,
        };
        if let Some(w) = library.1 {
            app.error(ctx, w);
        }
        app.send_snap_rule();
        if demo {
            app.connect(Source::Demo);
        }
        app
    }

    pub fn connect(&mut self, s: Source) {
        self.source = Some(s.clone());
        self.connecting = true;
        self.link.send(Command::Connect(s));
    }

    /// Opens another keyboard. The page stays, but nothing chosen on it for the old one does.
    fn switch(&mut self, s: Source) {
        self.failures = 0;
        self.lost = None;
        self.ask = None;
        self.live = None;
        self.keys = Default::default();
        self.perf = Default::default();
        self.adv = Default::default();
        self.light = Default::default();
        self.connect(s);
    }

    /// Takes in which keyboards are plugged in, and opens a new one if none is open yet.
    pub fn noticed(&mut self, found: Vec<Found>) {
        let new = found.iter().find(|d| !self.devices.contains(d)).cloned();
        self.devices = found;
        if let Some(d) = new
            && self.auto_select
            && self.state.is_none()
            && !self.connecting
            && self.lost.is_none()
        {
            self.switch(Source::Usb(d));
        }
    }

    /// Queues a change; the page updates once the keyboard has confirmed it.
    pub fn change(&mut self, job: impl FnOnce(&mut Keyboard, &mut State) -> anyhow::Result<()> + Send + 'static) {
        self.link.send(Command::Run(Box::new(job)));
    }

    fn notify(&mut self, ctx: &Context, text: String, error: bool) {
        let secs = if error { 8.0 } else { 3.0 };
        self.toast = Some(Toast { text, error, until: ctx.input(|i| i.time) + secs });
        ctx.request_repaint_after_secs(secs as f32 + 0.1);
    }

    pub fn error(&mut self, ctx: &Context, text: impl Into<String>) {
        self.notify(ctx, text.into(), true);
    }

    pub fn inform(&mut self, ctx: &Context, text: impl Into<String>) {
        self.notify(ctx, text.into(), false);
    }

    pub fn set_look(&mut self, ctx: &Context, look: Look) {
        self.prefs.look = look;
        ctx.set_theme(preference(look));
        ctx.request_repaint();
        if let Err(e) = self.prefs.save() {
            self.error(ctx, e);
        }
    }

    fn send_snap_rule(&mut self) {
        let rule = Rule { always: self.prefs.snap_tap, keyboards: self.prefs.snap_keyboards.clone() };
        self.link.send(Command::SnapTap(rule));
    }

    /// Snap tap with every keyboard.
    pub fn set_snap(&mut self, ctx: &Context, on: bool) {
        self.prefs.snap_tap = on;
        self.snap_changed(ctx);
    }

    pub fn snap_for(&self, s: &State) -> bool {
        self.prefs.snap_keyboards.contains(&keyboard_id(s.pid, &s.info.serial))
    }

    /// Snap tap whenever this keyboard is plugged in.
    pub fn set_snap_for(&mut self, ctx: &Context, s: &State, on: bool) {
        let id = keyboard_id(s.pid, &s.info.serial);
        if on {
            self.prefs.snap_keyboards.insert(id);
        } else {
            self.prefs.snap_keyboards.remove(&id);
        }
        self.snap_changed(ctx);
    }

    /// Whether snap tap goes on in the system tray after the window closes.
    pub fn set_tray(&mut self, ctx: &Context, on: bool) {
        self.prefs.tray = on;
        self.save_prefs(ctx);
    }

    pub fn set_startup(&mut self, ctx: &Context, on: bool) {
        if let Some(Err(e)) = self.startup.as_ref().map(|s| s.set(on)) {
            self.error(ctx, format!("{e:#}"));
        }
    }

    pub fn set_start_minimized(&mut self, ctx: &Context, on: bool) {
        self.prefs.start_minimized = on;
        self.save_prefs(ctx);
    }

    fn save_prefs(&mut self, ctx: &Context) {
        if let Err(e) = self.prefs.save() {
            self.error(ctx, e);
        }
    }

    fn snap_changed(&mut self, ctx: &Context) {
        self.send_snap_rule();
        if let Err(e) = self.prefs.save() {
            self.error(ctx, e);
        }
    }

    pub fn save_library(&mut self, ctx: &Context) {
        if let Err(e) = self.library.save() {
            self.error(ctx, e);
        }
    }

    fn adopt(&mut self, s: Box<State>) {
        self.layout = layout::build(&s.keys);
        self.state = Some(Arc::from(s));
    }

    fn receive(&mut self, ctx: &Context) {
        while let Some(e) = self.link.poll() {
            match e {
                Event::Devices(d) => self.noticed(d),
                Event::Connected(s) => {
                    self.connecting = false;
                    self.failures = 0;
                    self.lost = None;
                    self.adopt(s);
                    // Local slider positions belong to the previous contents.
                    self.perf.forget();
                    self.light.forget();
                    self.watching = None;
                }
                Event::Disconnected(why) => {
                    if self.perf.calibrating {
                        self.perf.calibrating = false;
                    }
                    self.failures = if self.connecting { self.failures + 1 } else { 0 };
                    self.connecting = false;
                    self.state = None;
                    self.live = None;
                    self.watching = None;
                    self.ask = None;
                    self.adv.editor = None;
                    self.page = Page::Home;
                    match (why, self.source.take()) {
                        (Some(why), Some(Source::Usb(f))) => {
                            self.error(ctx, why);
                            // One that cannot be opened is not tried for ever.
                            if self.failures < 3 {
                                self.lost = Some((f, ctx.input(|i| i.time) + 1.0));
                            }
                        }
                        (Some(why), _) => self.error(ctx, why),
                        _ => {}
                    }
                }
                Event::State { done, state } => {
                    if self.link.is_latest(done) && self.state.is_some() {
                        self.adopt(state);
                        self.perf.forget();
                        self.light.forget();
                    }
                }
                Event::Failed(m) => {
                    if self.perf.calibrating && m.starts_with("Calibration") {
                        self.perf.calibrating = false;
                    }
                    self.watching = None;
                    self.error(ctx, m);
                }
                Event::SnapTap(on) => {
                    self.snap_on = on == Some(true);
                    if on.is_none() {
                        self.error(ctx, "Windows did not allow snap tap to start.");
                    }
                }
                Event::Live(l) => {
                    if self.watching.is_some() {
                        self.live = Some(*l);
                    }
                }
            }
        }
        // Keyboards restart after a polling rate change or factory reset.
        let now = ctx.input(|i| i.time);
        if let Some((f, at)) = &self.lost
            && self.state.is_none()
            && !self.connecting
        {
            if now < *at {
                ctx.request_repaint_after_secs((*at - now) as f32);
            } else if let Some(d) = self.devices.iter().find(|d| (d.vid, d.pid) == (f.vid, f.pid)).cloned() {
                self.lost = None;
                self.connect(Source::Usb(d));
            } else if self.auto_select && !self.devices.is_empty() {
                // Gone for good, it seems, but there is another one.
                if now > *at + 4.0 {
                    self.switch(Source::Usb(self.devices[0].clone()));
                } else {
                    ctx.request_repaint_after_secs(1.0);
                }
            }
        }
    }

    /// Live readings and the key listener run only while something shows them.
    fn background(&mut self, ctx: &Context) {
        let shown = self.state.is_some() && self.page == Page::Performance;
        let want = if self.perf.calibrating {
            Some(true)
        } else {
            (shown && self.perf.travel_test && self.perf.tab != 3).then_some(false)
        };
        if self.watching != want {
            self.watching = want;
            if !self.perf.calibrating {
                self.link.send(Command::Watch(want));
            }
            if want.is_none() {
                self.live = None;
            }
        }
        let listen = self.macros.recording || (self.page == Page::Advanced && self.state.is_some());
        if !listen {
            self.recorder = None;
        } else if self.recorder.is_none() {
            let wake = ctx.clone();
            self.recorder = Recorder::start(move || wake.request_repaint());
            if self.recorder.is_none() && self.macros.recording {
                self.macros.recording = false;
                self.error(ctx, "Windows did not allow reading key presses.");
            }
        }
    }

    pub fn go(&mut self, page: Page) {
        if page != self.page {
            if self.perf.calibrating {
                self.perf.calibrating = false;
                self.link.send(Command::Calibrate(false));
            }
            self.macros.recording = false;
            self.adv.editor = None;
            self.page = page;
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        theme::follow(&ctx);
        self.receive(&ctx);
        let header = (ui.available_height() * 0.133).clamp(72.0, 120.0);
        Panel::top("header")
            .exact_size(header)
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::header()).inner_margin(Margin::symmetric(18, 0)).shadow(Shadow {
                offset: [0, 1],
                blur: 8,
                spread: 0,
                color: Color32::from_black_alpha(14),
            }))
            .show(ui, |ui| self.header(ui));
        let connected = self.state.clone();
        if connected.is_some() || matches!(self.page, Page::Macros | Page::SnapTap | Page::Settings) {
            Panel::left("nav")
                .exact_size(70.0)
                .resizable(false)
                .show_separator_line(false)
                .frame(Frame::new().fill(theme::surface()))
                .show(ui, |ui| self.nav(ui));
        }
        CentralPanel::default().frame(Frame::new().fill(theme::page())).show(ui, |ui| {
            // While switching, the page still shows the previous keyboard.
            if self.connecting && self.state.is_some() {
                ui.disable();
            }
            match (self.page, connected) {
                (Page::Home, None) => self.landing(ui),
                (Page::Home, Some(s)) => self.home(ui, &s),
                (Page::Macros, _) => pages::macros::show(self, ui),
                (Page::SnapTap, _) => pages::snap::show(self, ui),
                (Page::Settings, s) => pages::settings::show(self, ui, s.as_deref()),
                (Page::Keys, Some(s)) => pages::keys::show(self, ui, &s),
                (Page::Performance, Some(s)) => pages::performance::show(self, ui, &s),
                (Page::Advanced, Some(s)) => pages::advanced::show(self, ui, &s),
                (Page::Lighting, Some(s)) => pages::lighting::show(self, ui, &s),
                (_, None) => self.page = Page::Home,
            }
        });
        self.question(&ctx);
        self.show_toast(&ctx);
        self.background(&ctx);
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            wordmark(ui, 1.0);
            ui.add_space(14.0);
            ui.vertical(|ui| {
                let h = ui.available_height();
                ui.add_space(h / 2.0 - 20.0);
                ui.label(RichText::new("Unofficial desktop edition").size(13.0));
                credit(ui, "Based on ");
            });
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                self.switcher(ui);
                ui.add_space(4.0);
                match (&self.state, &self.source) {
                    (Some(_), _) if self.connecting => {
                        ui.label("Reading keyboard…");
                        ui.spinner();
                    }
                    (Some(_), Some(Source::Demo)) => {
                        ui.label(RichText::new("Demo keyboard, nothing is written").color(theme::ACCENT));
                    }
                    (Some(s), _) => {
                        ui.label(format!("{} connected", model_name(s)));
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.5, Color32::from_rgb(40, 170, 80));
                    }
                    (None, _) if self.connecting || self.lost.is_some() => {
                        ui.label(if self.connecting { "Reading keyboard…" } else { "Waiting for the keyboard…" });
                        ui.spinner();
                    }
                    _ => {
                        ui.label("No keyboard connected");
                    }
                }
            });
        });
    }

    fn nav(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        let mut go = None;
        let item = |app: &Self, ui: &mut Ui, page: Page, title: &str| {
            let (rect, r) = ui.allocate_exact_size(vec2(70.0, 52.0), Sense::click());
            let active = app.page == page;
            r.widget_info(|| WidgetInfo::selected(Role::Button, true, active, title));
            let color = match active {
                true => theme::ACCENT,
                false if r.hovered() || r.has_focus() => theme::link(),
                false => theme::icon(),
            };
            icon(ui.painter(), rect.center(), page, color);
            if r.has_focus() {
                ui.painter().rect_stroke(rect.shrink(6.0), 6, Stroke::new(1.5, theme::primary()), StrokeKind::Inside);
            }
            let r = r.on_hover_ui_at_pointer(|ui| {
                ui.label(title);
            });
            r.clicked()
        };
        for (page, title) in &NAV[..7] {
            if (self.state.is_some() || matches!(page, Page::Home | Page::Macros | Page::SnapTap))
                && item(self, ui, *page, title)
            {
                go = Some(*page);
            }
            ui.add_space(6.0);
        }
        ui.with_layout(egui::Layout::bottom_up(Align::Min), |ui| {
            ui.add_space(12.0);
            if item(self, ui, NAV[7].0, NAV[7].1) {
                go = Some(NAV[7].0);
            }
        });
        if let Some(p) = go {
            self.go(p);
        }
    }

    fn landing(&mut self, ui: &mut Ui) {
        let h = ui.available_height();
        ui.vertical_centered(|ui| {
            ui.add_space(h * 0.14);
            wordmark(ui, 2.1);
            ui.add_space(26.0);
            ui.label(
                RichText::new("Driver HUB for Windows").font(FontId::new(30.0, theme::bold())).color(theme::ink()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("Remap keys, tune magnetic switches, set up lighting and record macros.").size(16.0),
            );
            ui.label(
                RichText::new("Connect your keyboard by USB cable. It opens by itself, or you can select it.")
                    .size(16.0),
            );
            ui.add_space(26.0);
            if self.connecting {
                ui.spinner();
                ui.label("Reading keyboard…");
            } else {
                let b = Button::new(RichText::new("Select device").size(18.0).color(Color32::WHITE))
                    .fill(theme::ORANGE)
                    .stroke(Stroke::NONE)
                    .corner_radius(20)
                    .min_size(vec2(280.0, 42.0));
                let r = ui.add(b);
                Popup::menu(&r).width(320.0).gap(6.0).show(|ui| self.device_menu(ui));
                ui.add_space(6.0);
                if ui.add(Button::new("Try it without a keyboard").frame(false)).clicked() {
                    self.connect(Source::Demo);
                }
                if ui.add(Button::new("WASD snap tap for any keyboard").frame(false)).clicked() {
                    self.go(Page::SnapTap);
                }
            }
            ui.add_space(30.0);
            credit(ui, "All credit for the original web driver goes to Royal Kludge: ");
            ui.label(theme::small("This app is not made or endorsed by Royal Kludge."));
        });
    }

    /// The small icon in the top right corner.
    fn switcher(&mut self, ui: &mut Ui) {
        const TITLE: &str = "Switch keyboard";
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, TITLE));
        let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&r));
        let color = if open || r.hovered() || r.has_focus() { theme::link() } else { theme::icon() };
        let p = ui.painter();
        if open || r.hovered() || r.has_focus() {
            p.rect_filled(rect, 8, theme::lavender());
        }
        // A keyboard above two arrows.
        let (c, s) = (rect.center(), Stroke::new(1.6, color));
        p.rect_stroke(Rect::from_center_size(c - vec2(0.0, 5.0), vec2(24.0, 13.0)), 2, s, StrokeKind::Middle);
        for x in [-6.0, -2.0, 2.0, 6.0] {
            p.rect_filled(Rect::from_center_size(c + vec2(x, -7.5), Vec2::splat(2.0)), 0, color);
        }
        p.rect_filled(Rect::from_center_size(c + vec2(0.0, -3.0), vec2(10.0, 2.0)), 0, color);
        for (y, way) in [(6.0, 1.0), (11.0, -1.0)] {
            let tip = c + vec2(way * 9.0, y);
            p.line_segment([c + vec2(-way * 9.0, y), tip], s);
            p.line_segment([tip - vec2(way * 3.5, 2.5 * way), tip], s);
        }
        Popup::menu(&r).width(320.0).gap(6.0).show(|ui| {
            ui.label(theme::heading("Keyboards"));
            self.device_menu(ui);
        });
        if !open {
            r.on_hover_text(TITLE);
        }
    }

    fn device_menu(&mut self, ui: &mut Ui) {
        let mut chosen = None;
        let current = if self.state.is_some() || self.connecting { self.source.clone() } else { None };
        for (n, d) in self.devices.iter().enumerate() {
            let mut name = models::by_id(d.vid, d.pid).map_or(d.product.as_str(), |m| m.name).to_string();
            // Tells several of the same model apart.
            let same = |o: &&Found| (o.vid, o.pid) == (d.vid, d.pid);
            if self.devices.iter().filter(same).count() > 1 {
                name = format!("{name} ({})", self.devices[..=n].iter().filter(same).count());
            }
            let on = current == Some(Source::Usb(d.clone()));
            let b = Button::selectable(on, name).min_size(vec2(300.0, 32.0));
            if ui.add(b).clicked() {
                if on {
                    ui.close();
                    continue;
                }
                chosen = Some(d.clone());
            }
        }
        if self.devices.is_empty() {
            ui.label(theme::heading("No supported keyboard found"));
            ui.label("Use the USB cable, not Bluetooth or the 2.4 GHz receiver. The list updates by itself.");
        }
        if let Some(d) = chosen {
            self.switch(Source::Usb(d));
            ui.close();
        }
    }

    fn home(&mut self, ui: &mut Ui, s: &State) {
        let avail = ui.available_size();
        ui.vertical_centered(|ui| {
            ui.add_space(avail.y * 0.05);
            ui.label(RichText::new(model_name(s)).font(FontId::new(52.0, theme::bold())).color(theme::ink()));
            ui.add_space(avail.y * 0.04);
            let w = board::fit_width(&self.layout, vec2(avail.x - 80.0, avail.y - 260.0));
            board::show(ui, &self.layout, &s.keys, w, false, |k| board::Cap {
                text: factory_name(k),
                ..Default::default()
            });
            ui.add_space(24.0);
            if theme::filled(ui, "Select other device", theme::slate(), vec2(236.0, 42.0)).clicked() {
                self.source = None;
                self.link.send(Command::Disconnect);
            }
        });
    }

    /// The four on-board profiles, shown beside most pages.
    pub fn profile_list(&mut self, ui: &mut Ui, s: &State) {
        theme::list_title(ui, "Profile List");
        for n in 0..4u8 {
            if theme::list_item(ui, &format!("Profile {}", n + 1), n == s.profile).clicked() && n != s.profile {
                self.adv.editor = None;
                self.change(move |k, s| k.set_profile(s, n));
            }
        }
    }

    fn question(&mut self, ctx: &Context) {
        let Some(ask) = self.ask else { return };
        let (title, text, yes) = match ask {
            Ask::RestoreKeys => (
                "Restore default keys?",
                "All four Fn layers of this profile go back to the factory key map. Travel, lighting and advanced keys stay.".to_string(),
                "Restore",
            ),
            Ask::RestoreColors => {
                ("Restore default colors?", "Every key of this profile gets the same red color again.".to_string(), "Restore")
            }
            Ask::RestoreFactory => (
                "Restore factory settings?",
                "This erases all four profiles on the keyboard: key maps, travel, lighting and advanced keys. It cannot be undone."
                    .to_string(),
                "Erase and restore",
            ),
            Ask::PollingRate(i) => (
                "Change polling rate?",
                format!("The keyboard restarts to switch to {} and reconnects by itself.", pages::performance::rate_name(i)),
                "Change",
            ),
            Ask::RemoveMacro(i) => (
                "Delete this macro?",
                format!(
                    "“{}” is removed from this PC. Keys that already use it keep working.",
                    self.library.list.get(i).map_or("", |m| &m.name)
                ),
                "Delete",
            ),
            Ask::ClearLocal => (
                "Clear local data?",
                "This deletes the macro library on this PC. The keyboard's own settings stay.".to_string(),
                "Clear",
            ),
        };
        let mut answer = None;
        let modal = Modal::new(Id::unique("ask"))
            .frame(Frame::new().fill(theme::surface()).corner_radius(8).inner_margin(22))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(RichText::new(title).font(FontId::new(19.0, theme::bold())).color(theme::ink()));
                ui.add_space(4.0);
                ui.label(text);
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if theme::filled(ui, yes, theme::RED, vec2(100.0, 34.0)).clicked() {
                        answer = Some(true);
                    }
                    if theme::plain(ui, "Cancel", vec2(90.0, 34.0)).clicked() {
                        answer = Some(false);
                    }
                });
            });
        if modal.should_close() {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                self.ask = None;
                self.confirmed(ctx, ask);
            }
            Some(false) => self.ask = None,
            None => {}
        }
    }

    fn confirmed(&mut self, ctx: &Context, ask: Ask) {
        match ask {
            Ask::RestoreKeys => self.change(|k, s| {
                let pid = s.pid;
                let values: Vec<_> = s
                    .keys
                    .iter()
                    .flat_map(|key| {
                        (0..4u8)
                            .map(|l| rk_protocol::kv(key.code, slot::FN0 + l, crate::defaults::factory(pid, key, l)))
                    })
                    .collect();
                k.write_values(s, &values)
            }),
            Ask::RestoreColors => self.change(|k, s| {
                let all: Vec<_> = s.keys.iter().map(|k| (k.code, [255, 0, 0])).collect();
                k.write_rgb(s, &all)
            }),
            Ask::RestoreFactory => self.change(|k, s| {
                k.restore_factory()?;
                std::thread::sleep(std::time::Duration::from_millis(1500));
                *s = k.read_state(s.pid)?;
                Ok(())
            }),
            Ask::PollingRate(i) => self.change(move |k, s| {
                k.save()?;
                k.set_report_rate(i)?;
                s.rate = Some(i);
                Ok(())
            }),
            Ask::RemoveMacro(i) => {
                if i < self.library.list.len() {
                    self.library.list.remove(i);
                }
                if self.library.list.is_empty() {
                    self.library.list.push(crate::macros::Macro::new("Default Macro"));
                }
                self.macros = Default::default();
                self.save_library(ctx);
            }
            Ask::ClearLocal => {
                self.library.list = vec![crate::macros::Macro::new("Default Macro")];
                self.macros = Default::default();
                self.save_library(ctx);
                self.inform(ctx, "Local data cleared.");
            }
        }
    }

    fn show_toast(&mut self, ctx: &Context) {
        let Some(t) = &self.toast else { return };
        if ctx.input(|i| i.time) > t.until {
            self.toast = None;
            return;
        }
        let mut close = false;
        Area::new(Id::unique("toast")).order(Order::Tooltip).anchor(Align2::CENTER_TOP, vec2(0.0, 18.0)).show(
            ctx,
            |ui| {
                let fill = if t.error { theme::RED } else { theme::slate() };
                Frame::new().fill(fill).corner_radius(6).inner_margin(Margin::symmetric(16, 10)).show(ui, |ui| {
                    ui.set_max_width(620.0);
                    let r = ui.add(Label::new(RichText::new(&t.text).color(Color32::WHITE)).sense(Sense::click()));
                    close = r.clicked();
                });
            },
        );
        if close {
            self.toast = None;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        pages::macros::store_quietly(self);
    }

    /// While recording, keys belong to the macro and must not press buttons here.
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if self.macros.recording {
            input.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                )
            });
        }
    }
}

pub fn model_name(s: &State) -> String {
    models::by_id(models::VID, s.pid).map_or_else(|| s.info.name.clone(), |m| m.name.to_string())
}

pub fn factory_name(k: &Key) -> String {
    keys::name(k.plain_default(0))
}

/// Name of what a key does on the base layer.
pub fn base_name(k: &Key) -> String {
    keys::name(k.layer(0))
}

pub fn adv_badge(kind: u8) -> Option<(&'static str, Color32)> {
    Some(match kind {
        adv_type::NONE | 15 => return None,
        adv_type::DKS => ("DKS", Color32::from_rgb(28, 136, 27)),
        adv_type::MPT => ("MPT", Color32::from_rgb(0, 122, 204)),
        adv_type::MT => ("MT", Color32::from_rgb(214, 144, 0)),
        adv_type::TGL => ("TGL", Color32::from_rgb(150, 90, 220)),
        adv_type::END => ("END", theme::pick(Color32::from_rgb(25, 25, 25), Color32::from_rgb(104, 104, 120))),
        adv_type::MACRO => ("MACRO", Color32::from_rgb(196, 134, 0)),
        adv_type::SOCD => ("SOCD", Color32::from_rgb(40, 130, 215)),
        _ => ("ADV", Color32::DARK_GRAY),
    })
}

pub fn adv_summary(s: &State, a: &Adv) -> String {
    let n = |c: &u16| if *c == 0 { "–".to_string() } else { keys::name(*c) };
    let mm = |v: &u16| format!("{:.2}", *v as f64 / 1000.0);
    let pos = |c: u8| s.key(c).map_or("?".into(), factory_name);
    match a {
        Adv::Dks { keys, travel, .. } => {
            format!(
                "{} at {} / {} mm",
                keys.iter().map(n).collect::<Vec<_>>().join(", "),
                mm(&travel[0]),
                mm(&travel[1])
            )
        }
        Adv::Mpt { keys, travel } => {
            keys.iter().zip(travel).map(|(k, t)| format!("{} at {}", n(k), mm(t))).collect::<Vec<_>>().join(", ")
        }
        Adv::Mt { hold, tap, delay_ms } => format!("Hold: {}, tap: {} ({delay_ms} ms)", n(hold), n(tap)),
        Adv::Tgl { key, delay_ms } => format!("Repeats {} ({delay_ms} ms)", n(key)),
        Adv::End { key } => format!("Sends {} on release", n(key)),
        Adv::Socd { keys, .. } => format!("{} against {}", pos(keys[0]), pos(keys[1])),
        Adv::Macro { index, .. } => format!("Macro {}", index + 1),
        Adv::Other(_) => "Set by another program".into(),
    }
}

fn preference(look: Look) -> ThemePreference {
    match look {
        Look::Light => ThemePreference::Light,
        Look::Dark => ThemePreference::Dark,
        Look::System => ThemePreference::System,
    }
}

pub fn credit(ui: &mut Ui, before: &str) {
    // A plain horizontal layout would break the centring of its parent.
    let font = FontId::proportional(13.0);
    let mut job = text::LayoutJob::default();
    job.append(before, 0.0, TextFormat { font_id: font.clone(), color: theme::body(), ..Default::default() });
    let line = TextFormat {
        font_id: font,
        color: theme::link(),
        underline: Stroke::new(1.0, theme::link()),
        ..Default::default()
    };
    job.append("drive.rkgaming.com", 0.0, line);
    let r = ui.add(Label::new(job).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(SITE);
    if r.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(SITE));
    }
}

/// Text mark drawn for this app.
fn wordmark(ui: &mut Ui, k: f32) {
    let (rect, r) = ui.allocate_exact_size(vec2(132.0, 46.0) * k, Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Label, true, "RK Driver"));
    let p = ui.painter();
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * k;
    let mark = theme::pick(Color32::BLACK, Color32::WHITE);
    let on_mark = theme::pick(Color32::WHITE, Color32::BLACK);
    p.text(at(0.0, 23.0), Align2::LEFT_CENTER, "RK", FontId::new(42.0 * k, theme::bold()), mark);
    let slab = vec![at(64.0, 6.0), at(132.0, 6.0), at(124.0, 40.0), at(56.0, 40.0)];
    p.add(Shape::convex_polygon(slab, mark, Stroke::NONE));
    p.text(at(94.0, 23.0), Align2::CENTER_CENTER, "DRIVER", FontId::new(14.5 * k, theme::bold()), on_mark);
}

fn icon(p: &Painter, c: Pos2, page: Page, color: Color32) {
    let s = Stroke::new(1.8, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let frame = Rect::from_center_size(c, vec2(27.0, 25.0));
    let line = |pts: &[(f32, f32)]| p.add(Shape::line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), s));
    match page {
        Page::Home => {
            line(&[(-13.0, -1.0), (0.0, -14.0), (13.0, -1.0), (13.0, 14.0), (-13.0, 14.0), (-13.0, -1.0)]);
            line(&[(-4.0, 14.0), (-4.0, 5.0), (4.0, 5.0), (4.0, 14.0)]);
        }
        Page::Keys => {
            p.rect_stroke(frame, 3, s, StrokeKind::Middle);
            for (y, n) in [(-6.0, 4), (-0.5, 3)] {
                for i in 0..n {
                    let x = (i as f32 - (n - 1) as f32 / 2.0) * 5.4;
                    p.rect_filled(Rect::from_center_size(at(x, y), Vec2::splat(3.2)), 0, color);
                }
            }
            p.rect_filled(Rect::from_center_size(at(0.0, 5.5), vec2(12.0, 3.2)), 0, color);
        }
        Page::Performance => {
            for (x, h) in [(-10.0, 9.0), (-1.0, 17.0), (8.0, 25.0)] {
                p.rect_filled(Rect::from_min_max(at(x, 13.0 - h), at(x + 5.5, 13.0)), 1, color);
            }
        }
        Page::Advanced => {
            p.circle_stroke(at(-3.0, -6.5), 6.0, s);
            line(&[(-13.0, 13.0), (-12.0, 6.0), (-7.0, 2.0), (1.0, 2.0)]);
            line(&[(-13.0, 13.0), (0.0, 13.0)]);
            line(&[(3.0, 13.0), (12.0, 4.0)]);
            p.circle_stroke(at(11.5, 4.5), 3.0, s);
            p.circle_stroke(at(4.0, 12.5), 2.0, s);
        }
        Page::Macros => {
            p.rect_stroke(frame, 3, s, StrokeKind::Middle);
            line(&[(-7.5, -5.0), (-2.0, 0.0), (-7.5, 5.0)]);
            line(&[(0.5, 6.0), (7.5, 6.0)]);
        }
        Page::Lighting => {
            p.rect_stroke(frame, 3, s, StrokeKind::Middle);
            p.circle_stroke(at(0.0, -2.0), 5.6, s);
            line(&[(-2.5, 6.0), (2.5, 6.0)]);
            line(&[(-1.5, 8.8), (1.5, 8.8)]);
            line(&[(0.0, -2.0), (0.0, 3.0)]);
        }
        Page::SnapTap => {
            p.rect_stroke(frame, 3, s, StrokeKind::Middle);
            line(&[(-4.0, -4.5), (-8.5, 0.0), (-4.0, 4.5)]);
            line(&[(4.0, -4.5), (8.5, 0.0), (4.0, 4.5)]);
            line(&[(0.0, -6.0), (0.0, 6.0)]);
        }
        Page::Settings => {
            let hex: Vec<_> = (0..6)
                .map(|i| {
                    let a = std::f32::consts::TAU * (i as f32 + 0.5) / 6.0;
                    c + vec2(a.cos(), a.sin()) * 15.0
                })
                .collect();
            p.add(Shape::closed_line(hex, s));
            p.circle_stroke(c, 5.5, s);
        }
    }
}
