#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Setup window. `--quiet` installs without one, `--desktop` adds the desktop shortcut.
use eframe::egui::*;
use rk_install::Places;
use std::process::Command;

const APP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.bin"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn install(desktop: bool) -> Result<Places, String> {
    if APP.is_empty() {
        return Err("This setup was built without the app. Use tools\\build-setup.ps1.".into());
    }
    let p = Places::of_user().map_err(|e| format!("{e:#}"))?;
    // Snap tap in the system tray would keep the old file in use. It goes on afterwards,
    // with the old version if the update failed.
    let tray = rk_install::stop_tray();
    let r = p.install(APP, VERSION, desktop).map_err(|e| format!("{e:#}"));
    if tray {
        let _ = Command::new(p.exe()).arg("--tray").current_dir(&p.dir).spawn();
    }
    r?;
    Ok(p)
}

fn main() -> eframe::Result {
    let has = |a: &str| std::env::args().skip(1).any(|x| x == a);
    if has("--quiet") {
        std::process::exit(install(has("--desktop")).is_err() as i32);
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("RK Driver Setup")
            .with_inner_size([540.0, 430.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../../assets/window.png")).unwrap()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("RK Driver Setup", options, Box::new(|cc| Ok(Box::new(Setup::new(&cc.egui_ctx)))))
}

struct Setup {
    logo: TextureHandle,
    update: bool,
    desktop: bool,
    pin: bool,
    result: Option<Result<Places, String>>,
}

impl Setup {
    fn new(ctx: &Context) -> Self {
        let mut fonts = FontDefinitions::default();
        if let Some(root) = std::env::var_os("SystemRoot")
            && let Ok(b) = std::fs::read(std::path::Path::new(&root).join("Fonts\\segoeui.ttf"))
        {
            fonts.font_data.insert("segoe".into(), std::sync::Arc::new(FontData::from_owned(b)));
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "segoe".into());
        }
        ctx.set_fonts(fonts);
        ctx.all_styles_mut(|s| {
            for (kind, size) in [(TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Small, 12.5)] {
                s.text_styles.insert(kind, FontId::proportional(size));
            }
            s.spacing.item_spacing = vec2(8.0, 8.0);
            s.interaction.selectable_labels = false;
        });
        let i = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/logo.png")).unwrap();
        let image = ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
        Setup {
            logo: ctx.load_texture("logo", image, TextureOptions::LINEAR),
            update: Places::of_user().is_ok_and(|p| p.installed()),
            desktop: true,
            pin: true,
            result: None,
        }
    }

    fn choices(&mut self, ui: &mut Ui) {
        ui.label("Setup adds RK Driver to the programs in your Start menu, for your account only.");
        ui.add_space(6.0);
        ui.checkbox(&mut self.desktop, "Add a desktop shortcut");
        ui.checkbox(&mut self.pin, "Pin it to the Start menu");
        ui.small("Windows only lets you do the pinning yourself, so setup shows you where to click.");
        if let Some(Err(e)) = &self.result {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if big(ui, if self.update { "Update" } else { "Install" }, true) {
                let r = install(self.desktop);
                if let (Ok(p), true) = (&r, self.pin) {
                    let _ = p.reveal();
                }
                self.result = Some(r);
            }
            if big(ui, "Cancel", false) {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }
}

fn big(ui: &mut Ui, text: &str, main: bool) -> bool {
    let mut b = Button::new(text).min_size(vec2(130.0, 36.0));
    if main {
        b = Button::new(RichText::new(text).color(Color32::WHITE))
            .fill(Color32::from_rgb(71, 67, 167))
            .min_size(vec2(130.0, 36.0));
    }
    ui.add(b).clicked()
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        CentralPanel::default().frame(Frame::central_panel(ui.style()).inner_margin(26)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.image((self.logo.id(), Vec2::splat(96.0)));
                ui.vertical(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new("RK Driver").size(28.0).strong());
                    ui.label(format!("Unofficial edition, version {VERSION}"));
                });
            });
            ui.add_space(8.0);
            if let Some(Ok(p)) = &self.result {
                ui.label(RichText::new("RK Driver is installed.").size(18.0).strong());
                ui.label("You can find it by searching the Start menu.");
                if self.pin {
                    ui.label(
                        "To pin it: in the folder that just opened, right-click RK Driver and choose Pin to Start.",
                    );
                    if ui.link("Show the folder again").clicked() {
                        let _ = p.reveal();
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if big(ui, "Open RK Driver", true) {
                        let _ = Command::new(p.exe()).current_dir(&p.dir).spawn();
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    }
                    if big(ui, "Close", false) {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            } else {
                self.choices(ui);
            }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.small("The logo and the names Royal Kludge and RK belong to Royal Kludge.");
                ui.small("Not made, endorsed or supported by Royal Kludge. Based on drive.rkgaming.com.");
            });
        });
    }
}
