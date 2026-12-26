use crate::app::{App, Ask, SITE, credit, model_name};
use crate::prefs::Look;
use crate::theme;
use eframe::egui::*;
use rk_install::Starts;
use rk_protocol::{Os, State};

pub fn show(app: &mut App, ui: &mut Ui, s: Option<&State>) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.set_max_width(640.0);
            theme::card(theme::surface()).inner_margin(26).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    body(app, ui, s);
                });
            });
            ui.add_space(24.0);
        });
    });
}

fn body(app: &mut App, ui: &mut Ui, s: Option<&State>) {
    ui.label(theme::heading("Appearance"));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (look, name) in [(Look::Light, "Light"), (Look::Dark, "Dark"), (Look::System, "Match Windows")] {
            if theme::radio(ui, app.prefs.look == look, name).clicked() && app.prefs.look != look {
                app.set_look(ui.ctx(), look);
            }
        }
    });
    ui.add_space(12.0);
    ui.label(theme::heading("When you close the window"));
    ui.horizontal(|ui| {
        let mut on = app.prefs.tray;
        if theme::switch(ui, &mut on, "Keep snap tap running in the system tray").changed() {
            app.set_tray(ui.ctx(), on);
        }
        ui.label("Keep snap tap running in the system tray");
    });
    let what = if app.prefs.tray && !app.prefs.has_snap_tap() {
        "Snap tap is off everywhere, so closing the window still closes the app. Turn it on first, on the WASD Snap Tap \
         page or for one keyboard under Performance Settings."
    } else {
        "Only snap tap stays on, as an icon near the clock. Click the icon to open RK Driver again, or right-click it to \
         exit. Windows may put it behind the small arrow."
    };
    ui.add(Label::new(theme::small(what)).wrap());
    ui.add_space(12.0);
    startup(app, ui);
    ui.add_space(12.0);
    ui.label(theme::heading("Keyboard info"));
    Frame::new().fill(theme::lavender()).corner_radius(6).inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let Some(s) = s else {
            ui.label("No keyboard connected.");
            return;
        };
        Grid::new("info").num_columns(2).spacing(vec2(28.0, 8.0)).show(ui, |ui| {
            let p = s.info.protocol;
            for (k, v) in [
                ("Name", model_name(s)),
                ("Serial number", if s.info.serial.is_empty() { "Not reported".into() } else { s.info.serial.clone() }),
                ("Firmware version", s.info.firmware.clone()),
                ("Protocol", format!("{}.{}.{}", p[0], p[1], p[2])),
                ("Run mode", if s.info.bootloader { "Firmware update".into() } else { "Normal".into() }),
                (
                    "Key layout",
                    match s.os {
                        Some(Os::Mac) => "Mac".into(),
                        Some(Os::Windows) => "Windows".into(),
                        None => "Not reported".into(),
                    },
                ),
            ] {
                ui.label(RichText::new(k).font(FontId::new(15.0, theme::bold())));
                ui.add(Label::new(v).selectable(true));
                ui.end_row();
            }
        });
    });
    ui.add_space(12.0);
    let wide = vec2(ui.available_width(), 40.0);
    ui.with_layout(Layout::top_down(Align::Center), |ui| buttons(app, ui, s, wide));
    ui.add_space(14.0);
    ui.label(theme::heading("Credits"));
    credit(ui, "Design and functions follow the Royal Kludge web driver at ");
    ui.add(
        Label::new(theme::small(
            "Royal Kludge and RK are trademarks of their owner. This independent app is not made, endorsed or supported by \
             Royal Kludge. The app icon is their logo.",
        ))
        .wrap(),
    );
    ui.label(theme::small(format!("RK Driver {}", env!("CARGO_PKG_VERSION"))));
}

fn startup(app: &mut App, ui: &mut Ui) {
    ui.label(theme::heading("When Windows starts"));
    // Asked each time, as it can also be changed in Windows.
    let state = app.startup.as_ref().map_or(Starts::Off, |s| s.state());
    let mut on = state != Starts::Off;
    ui.horizontal(|ui| {
        if theme::switch(ui, &mut on, "Start RK Driver with Windows").changed() {
            app.set_startup(ui.ctx(), on);
        }
        ui.label("Start RK Driver with Windows");
    });
    ui.add_enabled_ui(on, |ui| {
        ui.horizontal(|ui| {
            let mut small = app.prefs.start_minimized;
            if theme::switch(ui, &mut small, "Start minimized").changed() {
                app.set_start_minimized(ui.ctx(), small);
            }
            ui.label("Start minimized");
        });
    });
    let what = match (state, app.prefs.start_minimized) {
        (Starts::Blocked, _) => {
            "Windows has this switched off. Turn RK Driver on in the Windows settings, under Apps, Startup."
        }
        (Starts::Off, _) => "Snap tap then works without opening RK Driver first.",
        (Starts::On, false) => "The window opens after you sign in to Windows.",
        (Starts::On, true) if app.prefs.keeps_running() => {
            "Only snap tap starts, as an icon near the clock. Click the icon to open the window."
        }
        (Starts::On, true) if app.prefs.tray => {
            "Starts as a minimized window on the taskbar, because snap tap is off everywhere."
        }
        (Starts::On, true) => {
            "Starts as a minimized window on the taskbar. To start as an icon near the clock, also turn on the system tray \
             above."
        }
    };
    ui.add(Label::new(theme::small(what)).wrap());
}

fn buttons(app: &mut App, ui: &mut Ui, s: Option<&State>, wide: Vec2) {
    if theme::plain(ui, "Update firmware on the official site", wide).on_hover_text(SITE).clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(SITE));
    }
    ui.label(theme::small("Flashing firmware can brick a keyboard, so this app leaves it to Royal Kludge's own page."));
    ui.add_space(4.0);
    if theme::plain(ui, "Clear local data", wide).clicked() {
        app.ask = Some(Ask::ClearLocal);
    }
    let r = ui.add_enabled_ui(s.is_some(), |ui| theme::filled(ui, "Restore Factory Settings", theme::RED, wide)).inner;
    if r.clicked() {
        app.ask = Some(Ask::RestoreFactory);
    }
}
