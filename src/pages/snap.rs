use crate::app::App;
use crate::snap::{self, NAMES};
use crate::theme;
use eframe::egui::*;

pub fn show(app: &mut App, ui: &mut Ui) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.set_max_width(640.0);
            theme::card(theme::surface()).inner_margin(26).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(Layout::top_down(Align::Min), |ui| body(app, ui));
            });
            ui.add_space(24.0);
        });
    });
}

fn body(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(theme::heading("WASD Snap Tap"));
        let mut on = app.prefs.snap_tap;
        if theme::switch(ui, &mut on, "Snap tap for every keyboard").changed() {
            app.set_snap(ui.ctx(), on);
        }
        ui.label(match (app.prefs.snap_tap, app.snap_on) {
            (true, true) => "On for every keyboard",
            (true, false) => "Not running",
            (false, true) => "On, because of a keyboard that is plugged in",
            (false, false) => "Off",
        });
    });
    let text = |ui: &mut Ui, t: &str| ui.add(Label::new(t).wrap());
    text(
        ui,
        "Works with every keyboard, also ones this app cannot set up. To use it only with one RK keyboard, leave this \
         off and turn it on under Performance Settings, Advanced Settings.",
    );
    text(
        ui,
        "When you hold A and press D, or hold W and press S, the key you pressed last counts. Let go of it and the \
         first key counts again if you still hold it. No other keys are touched.",
    );
    ui.add_space(8.0);
    keys(app, ui);
    ui.add_space(8.0);
    ui.label(theme::heading("Good to know"));
    for t in [
        if app.prefs.tray {
            "It works while RK Driver is open or in the system tray. To turn it off, use the switch above, or right-click \
             the icon near the clock and exit."
        } else {
            "It works while RK Driver is open, also when minimized. To keep it running after you close the window, turn on \
             the system tray under Settings."
        },
        "Some games forbid snap tap. Counter-Strike 2 kicks players for it on official servers, and anti-cheat programs \
         may object to key presses made by software. Check the rules of your game first.",
        "In a game that runs as administrator, RK Driver has to run as administrator too.",
        "RK magnetic keyboards can do this inside the keyboard, with no work for the PC: Advanced Keys, then SOCD. \
         Use one or the other.",
    ] {
        ui.add(Label::new(theme::small(t)).wrap());
    }
}

/// The four keys as Windows sees them.
fn keys(app: &App, ui: &mut Ui) {
    let (area, r) = ui.allocate_exact_size(vec2(ui.available_width(), 128.0), Sense::hover());
    r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "W, A, S and D keys"));
    let p = ui.painter();
    p.rect_filled(area, 6, theme::lavender());
    for (k, (x, y)) in [(0.0, -1.0), (-1.0, 0.0), (0.0, 0.0), (1.0, 0.0)].into_iter().enumerate() {
        let (held, sent) = snap::key(k);
        let c = area.center() + vec2(x * 54.0, y * 54.0 + 27.0);
        let (fill, ink) = if sent { (theme::primary(), Color32::WHITE) } else { (theme::list(), theme::body()) };
        let edge = Stroke::new(if held { 2.0 } else { 1.0 }, if held { theme::link() } else { theme::edge() });
        p.rect(Rect::from_center_size(c, Vec2::splat(48.0)), 6, fill, edge, StrokeKind::Inside);
        p.text(c, Align2::CENTER_CENTER, NAMES[k], FontId::new(17.0, theme::bold()), ink);
    }
    if app.snap_on {
        // Looked up from here, so that drawing can never hold up a key press.
        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    }
}
