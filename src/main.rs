#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Unofficial native driver for Royal Kludge magnetic keyboards, modelled on
//! the web driver at https://drive.rkgaming.com/
mod app;
mod board;
mod defaults;
mod keys;
mod layout;
mod link;
mod macros;
mod pages;
mod prefs;
mod recorder;
mod snap;
mod theme;
mod tray;
#[cfg(test)]
mod ui_tests;

use eframe::egui;

fn main() -> eframe::Result {
    let has = |arg: &str| std::env::args().skip(1).any(|a| a == arg);
    if has("--uninstall") {
        std::process::exit(uninstall(has("--quiet")));
    }
    let prefs = prefs::Prefs::load(prefs::Prefs::default_path());
    let by_windows = has(rk_install::STARTUP_ARG);
    if by_windows && (tray::WindowOpen::any() || rk_install::tray_runs()) {
        return Ok(());
    }
    let minimized = by_windows && prefs.start_minimized;
    if has("--tray") || (minimized && prefs.keeps_running()) {
        tray::run(&prefs);
        return Ok(());
    }
    // From here on the window looks after snap tap.
    let open = tray::WindowOpen::mark();
    rk_install::stop_tray();
    let demo = has("--demo");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RK Driver")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1120.0, 700.0])
            .with_icon(icon()),
        centered: true,
        ..Default::default()
    };
    let r = eframe::run_native(
        "RK Driver",
        options,
        Box::new(move |cc| {
            let library = macros::Library::load(macros::Library::default_path());
            let mut app = app::App::new(&cc.egui_ctx, demo, library, prefs);
            app.startup = rk_install::Startup::of_user().ok();
            app.auto_select = !demo;
            if minimized {
                minimize(cc);
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &r {
        // Release builds have no console to print to.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("RK Driver")
            .set_description(format!("The window could not be opened: {e}"))
            .show();
    }
    drop(open);
    tray::take_over(&prefs::Prefs::load(prefs::Prefs::default_path()));
    r
}

/// Before eframe shows its window, which would otherwise flash up.
fn minimize(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, ShowWindow};
    if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
        // SAFETY: the window exists and belongs to this thread.
        unsafe { ShowWindow(h.hwnd.get() as _, SW_SHOWMINNOACTIVE) };
    }
}

/// `--uninstall`, as started from "Installed apps" in Windows.
fn uninstall(quiet: bool) -> i32 {
    let say = |level, text: &str, buttons| {
        rfd::MessageDialog::new()
            .set_level(level)
            .set_title("RK Driver")
            .set_description(text)
            .set_buttons(buttons)
            .show()
    };
    let run = || -> anyhow::Result<bool> {
        let places = rk_install::Places::of_user()?;
        // A copy started from elsewhere must not remove itself.
        anyhow::ensure!(
            rk_install::same(&std::env::current_exe()?, &places.exe()),
            "This copy of RK Driver was not installed by setup, so there is nothing to remove."
        );
        let ask = "Remove RK Driver from this PC?\n\nYour macros and settings stay in %APPDATA%\\RK Driver, and the \
                   keyboard keeps its own settings.";
        if !quiet && say(rfd::MessageLevel::Info, ask, rfd::MessageButtons::YesNo) != rfd::MessageDialogResult::Yes {
            return Ok(false);
        }
        rk_install::stop_tray();
        places.uninstall()?;
        Ok(true)
    };
    match run() {
        Ok(done) => {
            if done && !quiet {
                say(rfd::MessageLevel::Info, "RK Driver was removed.", rfd::MessageButtons::Ok);
            }
            0
        }
        Err(e) => {
            if !quiet {
                say(rfd::MessageLevel::Error, &format!("{e:#}"), rfd::MessageButtons::Ok);
            }
            1
        }
    }
}

fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/window.png")).expect("the icon is a valid picture")
}
