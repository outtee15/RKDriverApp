//! Key Settings: what each key does on the four Fn layers.
use crate::app::{App, Ask, adv_badge};
use crate::{board, defaults, keys, pages, theme};
use eframe::egui::{self, *};
use rk_protocol::{Os, State, kv, slot};

#[derive(Default)]
pub struct View {
    pub layer: u8,
    key: Option<u8>,
    function: Option<u16>,
    category: usize,
}

fn assign(app: &mut App, key: u8, layer: u8, function: u16) {
    app.keys.key = None;
    app.keys.function = None;
    app.change(move |k, s| k.write_values(s, &[kv(key, slot::FN0 + layer, function)]));
}

pub fn show(app: &mut App, ui: &mut Ui, s: &State) {
    pages::profiles(app, ui, s);
    let full = ui.available_height();
    pages::tools(ui, (full * 0.36).max(250.0), |ui| {
        let (mut category, chosen) = (app.keys.category, app.keys.function);
        let hit = pages::palette(ui, &mut category, keys::PALETTE.len(), false, chosen);
        app.keys.category = category;
        if let Some(f) = hit {
            match app.keys.key {
                Some(k) => assign(app, k, app.keys.layer, f),
                None => app.keys.function = (app.keys.function != Some(f)).then_some(f),
            }
        }
    });
    CentralPanel::default().frame(Frame::new().inner_margin(Margin::symmetric(14, 10))).show(ui, |ui| {
        ui.horizontal(|ui| {
            os_toggle(app, ui, s);
            ui.add_space(20.0);
            for l in 0..4 {
                if theme::radio(ui, app.keys.layer == l, format!("FN{l}")).on_hover_text(layer_tip(l)).clicked() {
                    app.keys.layer = l;
                }
                ui.add_space(8.0);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if theme::filled(ui, "One click restore default", theme::RED, vec2(190.0, 32.0)).clicked() {
                    app.ask = Some(Ask::RestoreKeys);
                }
            });
        });
        ui.add_space(8.0);
        let hint_height = 26.0;
        let avail = ui.available_size() - vec2(0.0, hint_height);
        let width = board::fit_width(&app.layout, avail);
        let layer = app.keys.layer;
        let selected = app.keys.key;
        ui.vertical_centered(|ui| {
            ui.add_space(((avail.y - board::height_for(&app.layout, width)) / 2.0).max(0.0));
            let r = board::show(ui, &app.layout, &s.keys, width, false, |k| {
                let f = k.layer(layer);
                let factory = defaults::factory(s.pid, k, layer);
                let through = f == keys::TRANSPARENT && layer > 0;
                board::Cap {
                    text: if through { keys::name(k.layer(0)) } else { keys::name(f) },
                    faded: through,
                    selected: selected == Some(k.code),
                    fill: (f != factory).then_some(theme::BLUE),
                    badge: if layer == 0 { adv_badge(k.adv_type()) } else { None },
                    tip: Some(format!(
                        "{}\nFactory: {}{}",
                        keys::describe(f),
                        keys::describe(factory),
                        if f != factory { "\nRight-click to restore" } else { "" }
                    )),
                    ..Default::default()
                }
            });
            if let Some((key, _)) = r.clicked {
                match app.keys.function {
                    Some(f) => assign(app, key, layer, f),
                    None => app.keys.key = (selected != Some(key)).then_some(key),
                }
            }
            if let Some(k) = r.secondary.and_then(|c| s.key(c)) {
                assign(app, k.code, layer, defaults::factory(s.pid, k, layer));
            }
            ui.add_space(4.0);
            ui.label(match (app.keys.key, app.keys.function) {
                (Some(k), _) => format!("Now pick what {} should do", keys::name(k as u16)),
                (_, Some(f)) => format!("Now click the key that should do “{}”", keys::describe(f)),
                _ => {
                    "Click a key, then a function below. Right-click a key to restore it. Changed keys are blue.".into()
                }
            });
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            app.keys.key = None;
            app.keys.function = None;
        }
    });
}

fn layer_tip(l: u8) -> String {
    match l {
        0 => "Normal typing".into(),
        n => format!("While FN{n} is held"),
    }
}

fn os_toggle(app: &mut App, ui: &mut Ui, s: &State) {
    let Some(os) = s.os else { return };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (o, title, r) in [
            (Os::Windows, "Windows", CornerRadius { nw: 6, sw: 6, ..CornerRadius::ZERO }),
            (Os::Mac, "Mac", CornerRadius { ne: 6, se: 6, ..CornerRadius::ZERO }),
        ] {
            let on = os == o;
            let (fill, color) = if on { (theme::primary(), Color32::WHITE) } else { (theme::surface(), theme::body()) };
            let b = Button::new(RichText::new(title).color(color)).fill(fill).corner_radius(r).selected(on);
            if ui.add(b.min_size(vec2(86.0, 32.0))).on_hover_text(format!("{title} key layout")).clicked() && !on {
                app.change(move |k, s| k.set_os(s, o));
            }
        }
    });
}
