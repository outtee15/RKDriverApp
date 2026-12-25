//! Lighting: effects, and colours for the two modes that take them.
use crate::app::{App, Ask, base_name};
use crate::{board, pages, theme};
use eframe::egui::{self, *};
use rk_protocol::{Light, State, light_mode};

#[derive(Default)]
pub struct View {
    /// Settings being dragged, until the keyboard confirms them.
    draft: Option<Light>,
    color: Option<[u8; 3]>,
}

impl View {
    pub fn forget(&mut self) {
        self.draft = None;
    }
}

const MODES: [&str; 22] = [
    "Static",
    "Wave Ripple",
    "Tide Rise and Fall",
    "Ripple Light",
    "Rotating Storm",
    "Lucky Rainbow",
    "Shining Rainbow",
    "Brilliant Shine",
    "Moving Window",
    "Wave Transform",
    "Shape Shift",
    "Sine Curve",
    "Flowing Clouds",
    "Flowers Bloom",
    "Colorful Mosaic",
    "Rain Pouring",
    "Leaping Non-stop",
    "Snow Tracks",
    "Snow Seeking Plum",
    "Laser Through Clouds",
    "Water Wave Ripple",
    "SelfDefine",
];

const PRESETS: [[u8; 3]; 7] =
    [[255, 0, 0], [255, 128, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [0, 255, 255], [255, 0, 255]];

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn commit(app: &mut App, l: Light) {
    app.light.draft = Some(l.clone());
    app.change(move |k, s| k.write_light(s, &l));
}

pub fn show(app: &mut App, ui: &mut Ui, s: &State) {
    let l = app.light.draft.clone().unwrap_or_else(|| s.light.clone());
    pages::side_list(ui, 250.0, |ui| {
        theme::list_title(ui, "Light List");
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let order = std::iter::once(light_mode::OFF).chain(1..21).chain([light_mode::STATIC, light_mode::CUSTOM]);
            for m in order {
                let name = if m == light_mode::OFF { "Off" } else { MODES[m as usize] };
                let active = if l.on { l.mode == m } else { m == light_mode::OFF };
                if theme::list_item(ui, name, active).clicked() && !active {
                    let mut n = l.clone();
                    n.on = m != light_mode::OFF;
                    if n.on {
                        n.mode = m;
                    }
                    app.light.color = None;
                    commit(app, n);
                }
            }
        });
    });
    pages::tools(ui, 300.0, |ui| {
        theme::card(theme::surface()).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.label(theme::heading("Light Edit"));
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                let half = (ui.available_width() / 2.0 - 10.0).min(480.0);
                ui.allocate_ui_with_layout(
                    vec2(half, ui.available_height()),
                    egui::Layout::top_down(Align::Min),
                    |ui| {
                        sliders(app, ui, &l, half);
                    },
                );
                ui.add_space(12.0);
                if l.on && matches!(l.mode, light_mode::STATIC | light_mode::CUSTOM) {
                    ui.vertical(|ui| colors(app, ui, &l));
                }
            });
        });
    });
    CentralPanel::default().frame(Frame::new().inner_margin(Margin::symmetric(14, 10))).show(ui, |ui| {
        let avail = ui.available_size() - vec2(0.0, 24.0);
        let width = board::fit_width(&app.layout, avail);
        let custom = l.on && l.mode == light_mode::CUSTOM;
        let glow = |k: &rk_protocol::Key| match () {
            _ if custom => Some(rgb(k.rgb)),
            _ if l.on && l.mode == light_mode::STATIC => l.colors.get(l.static_index as usize).map(|c| rgb(*c)),
            _ => None,
        };
        ui.vertical_centered(|ui| {
            ui.add_space(((avail.y - board::height_for(&app.layout, width)) / 2.0).max(0.0));
            let r = board::show(ui, &app.layout, &s.keys, width, custom, |k| board::Cap {
                text: base_name(k),
                glow: glow(k),
                ..Default::default()
            });
            if custom {
                ui.label("Click keys or drag a box to paint them. Right-click takes a key's color.");
                let c = app.light.color.unwrap_or(PRESETS[0]);
                let mut painted: Vec<u8> = r.clicked.iter().map(|k| k.0).collect();
                painted.extend(r.boxed.into_iter().flatten());
                if !painted.is_empty() {
                    let v: Vec<_> = painted.into_iter().map(|k| (k, c)).collect();
                    app.change(move |k, s| k.write_rgb(s, &v));
                }
                if let Some(k) = r.secondary.and_then(|c| s.key(c)) {
                    app.light.color = Some(k.rgb);
                }
            }
        });
    });
}

fn sliders(app: &mut App, ui: &mut Ui, l: &Light, half: f32) {
    let mut n = l.clone();
    let mut done = false;
    let mut moved = false;
    ui.add_enabled_ui(l.on, |ui| {
        Grid::new("light").num_columns(2).spacing(vec2(18.0, 14.0)).show(ui, |ui| {
            let width = (half - 190.0).max(110.0);
            let mut row = |ui: &mut Ui, name: &str, v: &mut u8, max: u8, text: String| {
                ui.label(name);
                ui.horizontal(|ui| {
                    let mut x = *v as f64;
                    let r = theme::slider(ui, &mut x, 0.0..=max as f64, 1.0, width, name);
                    moved |= r.changed();
                    done |= r.drag_stopped() || (r.changed() && !r.dragged());
                    *v = x as u8;
                    ui.label(text);
                });
                ui.end_row();
            };
            let text = n.brightness.to_string();
            row(ui, "Brightness", &mut n.brightness, 4, text);
            let text = n.speed.to_string();
            row(ui, "Speed", &mut n.speed, 4, text);
            let text = if n.sleep_min == 0 { "Never".into() } else { format!("{} min", n.sleep_min) };
            row(ui, "Sleep time", &mut n.sleep_min, 120, text);
            ui.label("Reverse");
            let mut reverse = !n.forward;
            if theme::switch(ui, &mut reverse, "Reverse direction").changed() {
                n.forward = !reverse;
                (moved, done) = (true, true);
            }
            ui.end_row();
        });
    });
    if done {
        commit(app, n);
    } else if moved {
        app.light.draft = Some(n);
    }
}

fn colors(app: &mut App, ui: &mut Ui, l: &Light) {
    let fixed = l.mode == light_mode::STATIC;
    let index = (l.static_index as usize).min(6);
    let mut c = app.light.color.unwrap_or(if fixed { l.colors[index] } else { PRESETS[0] });
    let before = c;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(42.0, 38.0), Sense::hover());
        ui.painter().rect_filled(r, 4, rgb(c));
        if fixed {
            let mut pick = index;
            ComboBox::from_id_salt("slot").width(130.0).selected_text(format!("Color {}", index + 1)).show_ui(
                ui,
                |ui| {
                    for i in 0..7 {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                            ui.painter().rect_filled(r, 3, rgb(l.colors[i]));
                            ui.selectable_value(&mut pick, i, format!("Color {}", i + 1));
                        });
                    }
                },
            );
            if pick != index {
                app.light.color = None;
                commit(app, Light { static_index: pick as u8, ..l.clone() });
            }
        } else if theme::filled(ui, "One click restore default", theme::RED, vec2(190.0, 34.0)).clicked() {
            app.ask = Some(Ask::RestoreColors);
        }
    });
    let mut settled = false;
    ui.horizontal_top(|ui| {
        let r = theme::color_field(ui, &mut c, "picker");
        settled |= r.drag_stopped() || r.clicked();
        ui.add_space(8.0);
        ui.vertical(|ui| {
            let width = (ui.available_width() - 90.0).clamp(80.0, 220.0);
            for (i, name) in ["R", "G", "B"].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(12.0, 24.0), Label::new(*name));
                    let mut v = c[i] as f64;
                    let pure = rgb(std::array::from_fn(|n| if n == i { 255 } else { 0 }));
                    let r =
                        theme::colored_slider(ui, &mut v, 0.0..=255.0, 1.0, width, ["Red", "Green", "Blue"][i], pure);
                    settled |= r.drag_stopped() || (r.changed() && !r.dragged());
                    if r.changed() {
                        c[i] = v as u8;
                    }
                    let r = ui.add(DragValue::new(&mut c[i]));
                    settled |= r.drag_stopped() || r.lost_focus();
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, p) in PRESETS.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    resp.widget_info(|| {
                        WidgetInfo::selected(Role::Button, true, *p == c, format!("Preset color {}", i + 1))
                    });
                    if *p == c || resp.has_focus() {
                        ui.painter().rect_filled(r, 4, theme::active());
                    }
                    ui.painter().rect_filled(r.shrink(3.0), 3, rgb(*p));
                    if resp.clicked() {
                        c = *p;
                        settled = true;
                    }
                }
            });
        });
    });
    if c != before {
        app.light.color = Some(c);
    }
    // Static colours live on the keyboard; painting colours are used on click.
    if fixed && settled && c != l.colors[index] {
        let mut n = l.clone();
        n.colors[index] = c;
        commit(app, n);
    }
}
