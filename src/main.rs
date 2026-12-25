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
mod theme;
#[cfg(test)]
mod ui_tests;

use eframe::egui;

fn main() -> eframe::Result {
    let demo = std::env::args().any(|a| a == "--demo");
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
            let prefs = prefs::Prefs::load(prefs::Prefs::default_path());
            Ok(Box::new(app::App::new(&cc.egui_ctx, demo, library, prefs)))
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
    r
}

/// A keycap: orange rounded square with a lighter top.
fn icon() -> egui::IconData {
    const N: i32 = 64;
    let inside = |x: i32, y: i32, lo: i32, hi: i32, r: i32| {
        let d = |v: i32| {
            if v < lo + r {
                lo + r - v
            } else if v > hi - r {
                v - (hi - r)
            } else {
                0
            }
        };
        (lo..=hi).contains(&x) && (lo..=hi).contains(&y) && d(x).pow(2) + d(y).pow(2) <= r * r
    };
    let rgba = (0..N * N)
        .flat_map(|i| {
            let (x, y) = (i % N, i / N);
            if inside(x, y + 4, 14, 49, 8) {
                [255, 150, 110, 255]
            } else if inside(x, y, 3, 60, 12) {
                [232, 84, 48, 255]
            } else {
                [0; 4]
            }
        })
        .collect();
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}
