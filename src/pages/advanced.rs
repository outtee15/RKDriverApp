//! Advanced Keys: DKS, MT, TGL, MPT, END, SOCD and macros on single keys.
use crate::app::{App, adv_badge, adv_summary, base_name, factory_name};
use crate::keys::{self, describe};
use crate::{board, pages, theme};
use eframe::egui::{self, *};
use rk_protocol::{Adv, DKS_DOTS, State, adv_type};

const MAX_KEYS: usize = 40;
const DELAYS: std::ops::RangeInclusive<f64> = 10.0..=1000.0;

pub struct Editor {
    pub key: u8,
    pub adv: Adv,
    slot: usize,
    category: usize,
}

#[derive(Default)]
pub struct View {
    pub editor: Option<Editor>,
    /// Key whose type is being chosen, and where to show the choices.
    choosing: Option<(u8, Rect)>,
    strokes: Vec<(u16, bool)>,
}

const TYPES: [(u8, &str); 7] = [
    (adv_type::DKS, "One key with up to four functions, fired at four points of the stroke."),
    (adv_type::MT, "One function when held, another when tapped."),
    (adv_type::TGL, "A tap keeps the key repeating, holding it works as normal."),
    (adv_type::MPT, "Three different keys at three depths."),
    (adv_type::END, "Sends another key when this one is released."),
    (adv_type::SOCD, "Ties two keys together so that only one of them counts at a time."),
    (adv_type::MACRO, "Plays a recorded series of keys."),
];

fn fresh(kind: u8, key: u8, s: &State) -> Adv {
    let own = s.key(key).map_or(0, |k| k.layer(0));
    let clamp = |v: u16| v.clamp(s.range.min, s.range.max);
    match kind {
        adv_type::DKS => Adv::Dks { keys: [own, 0, 0, 0], marks: [0; 4], travel: [clamp(1400), clamp(3000)] },
        adv_type::MT => Adv::Mt { hold: 0, tap: own, delay_ms: 200 },
        adv_type::TGL => Adv::Tgl { key: own, delay_ms: 200 },
        adv_type::MPT => Adv::Mpt { keys: [own, 0, 0], travel: [clamp(500), clamp(1000), clamp(1500)] },
        adv_type::END => Adv::End { key: 0 },
        adv_type::SOCD => Adv::Socd { keys: [key, 0], out: [own, 0], bind_output: false, mode: 0 },
        _ => Adv::Macro { index: 0, mode: 0, repeat: 1, delay_ms: 30 },
    }
}

/// What still has to be filled in before saving.
fn problem(a: &Adv, s: &State, library: &crate::macros::Library) -> Option<String> {
    let empty = |k: u16| k == 0;
    match a {
        Adv::Dks { keys, marks, travel } => {
            if travel[0] >= travel[1] {
                Some("The second trigger position has to be deeper than the first.".into())
            } else if !keys.iter().zip(marks).any(|(k, m)| !empty(*k) && *m != 0) {
                Some("Pick a key and mark at least one point where it fires.".into())
            } else {
                None
            }
        }
        Adv::Mpt { keys, travel } => {
            if keys.iter().all(|k| empty(*k)) {
                Some("Pick at least one key.".into())
            } else if travel[0] >= travel[1] || travel[1] >= travel[2] {
                Some("Each depth has to be deeper than the one above it.".into())
            } else {
                None
            }
        }
        Adv::Mt { hold, tap, .. } => {
            (empty(*hold) || empty(*tap)).then(|| "Pick a key for both holding and tapping.".into())
        }
        Adv::Tgl { key, .. } | Adv::End { key } => empty(*key).then(|| "Pick a key.".into()),
        Adv::Socd { keys, out, .. } => {
            if s.key(keys[1]).is_none() || keys[0] == keys[1] {
                Some("Pick the second key.".into())
            } else {
                out.iter().any(|k| empty(*k)).then(|| "Pick both key values.".into())
            }
        }
        Adv::Macro { index, .. } => match library.list.get(*index as usize) {
            None => Some("Choose a macro.".into()),
            Some(m) if m.steps().is_empty() => {
                Some("This macro is empty. Record it in the Macro Manager first.".into())
            }
            Some(m) if m.steps().len() > rk_protocol::keyboard::MACRO_MAX_STEPS => {
                Some(format!("This macro has more than {} key events.", rk_protocol::keyboard::MACRO_MAX_STEPS))
            }
            _ => None,
        },
        Adv::Other(_) => Some("This type can only be removed here.".into()),
    }
}

/// Every advanced key once; the two halves of a SOCD pair count as one.
fn configured(s: &State) -> Vec<(u8, Adv)> {
    let mut out: Vec<(u8, Adv)> = vec![];
    for k in &s.keys {
        let Some(a) = s.adv(k.code) else { continue };
        if let Adv::Socd { keys, .. } = &a
            && out.iter().any(|(_, b)| matches!(b, Adv::Socd { keys: other, .. } if other.contains(&keys[0]) && other.contains(&keys[1])))
        {
            continue;
        }
        out.push((k.code, a));
    }
    out
}

pub fn show(app: &mut App, ui: &mut Ui, s: &State) {
    while let Some(k) = app.recorder.as_ref().and_then(|r| r.poll()) {
        let entry = (k.key, k.release);
        if app.adv.strokes.last() != Some(&entry) {
            app.adv.strokes.push(entry);
        }
        let extra = app.adv.strokes.len().saturating_sub(18);
        app.adv.strokes.drain(..extra);
    }
    pages::profiles(app, ui, s);
    let list = configured(s);
    let height = (ui.available_height() * 0.34).max(230.0);
    pages::tools(ui, height, |ui| {
        Panel::right("keytest").exact_size(300.0).resizable(false).show_separator_line(false).frame(Frame::NONE).show(
            ui,
            |ui| {
                key_test(app, ui);
            },
        );
        CentralPanel::default().frame(Frame::new().outer_margin(Margin { right: 8, ..Margin::ZERO })).show(ui, |ui| {
            theme::card(theme::surface()).corner_radius(0).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                table(app, ui, s, &list);
            });
        });
    });
    CentralPanel::default().frame(Frame::new().inner_margin(Margin::symmetric(14, 10))).show(ui, |ui| {
        let avail = ui.available_size() - vec2(0.0, 24.0);
        let width = board::fit_width(&app.layout, avail);
        ui.vertical_centered(|ui| {
            ui.add_space(((avail.y - board::height_for(&app.layout, width)) / 2.0).max(0.0));
            let marked = app.adv.choosing.map(|c| c.0);
            let r = board::show(ui, &app.layout, &s.keys, width, false, |k| board::Cap {
                text: base_name(k),
                badge: adv_badge(k.adv_type()),
                selected: marked == Some(k.code),
                tip: s.adv(k.code).map(|a| adv_summary(s, &a)),
                ..Default::default()
            });
            ui.label("Click a key to give it an advanced function. Right-click removes it.");
            let mut opened = false;
            if let Some((code, rect)) = r.clicked {
                match s.adv(code) {
                    Some(a) => edit(app, code, a),
                    None if list.len() >= MAX_KEYS => {
                        app.error(ui.ctx(), format!("At most {MAX_KEYS} advanced keys fit in one profile."));
                    }
                    None => {
                        app.adv.choosing = Some((code, rect));
                        opened = true;
                    }
                }
            }
            if let Some(c) = r.secondary.filter(|c| s.adv(*c).is_some()) {
                app.change(move |k, s| k.clear_adv(s, c));
            }
            choose(app, ui, s, opened);
        });
    });
    drawer(app, ui.ctx(), s);
}

fn edit(app: &mut App, key: u8, adv: Adv) {
    app.adv.choosing = None;
    let slot = usize::from(matches!(adv, Adv::Socd { .. }));
    app.adv.editor = Some(Editor { key, adv, slot, category: 0 });
}

fn choose(app: &mut App, ui: &mut Ui, s: &State, opened: bool) {
    let Some((key, at)) = app.adv.choosing else { return };
    let mut picked = None;
    let area = Area::new(Id::unique("choose"))
        .order(Order::Foreground)
        .fixed_pos(at.center_bottom() + vec2(-205.0, 6.0))
        .constrain_to(ui.ctx().content_rect().shrink(8.0));
    let r = area.show(ui.ctx(), |ui| {
        Frame::new().fill(theme::popup()).corner_radius(6).inner_margin(8).show(ui, |ui| {
            ui.set_width(410.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (kind, about) in TYPES {
                let (name, color) = adv_badge(kind).unwrap();
                let (rect, r) = ui.allocate_exact_size(vec2(410.0, 48.0), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{name}: {about}")));
                let p = ui.painter();
                if r.hovered() || r.has_focus() {
                    p.rect_filled(rect, 4, Color32::from_rgb(140, 142, 162));
                }
                let chip = Rect::from_center_size(rect.left_center() + vec2(36.0, 0.0), vec2(56.0, 24.0));
                p.rect_filled(chip, 5, color);
                p.text(chip.center(), Align2::CENTER_CENTER, name, FontId::new(12.5, theme::bold()), Color32::WHITE);
                p.vline(
                    rect.left() + 74.0,
                    rect.shrink(8.0).y_range(),
                    Stroke::new(1.0, Color32::from_white_alpha(90)),
                );
                let g = p.layout(about.into(), FontId::proportional(14.0), Color32::WHITE, 320.0);
                p.galley_with_override_text_color(
                    pos2(rect.left() + 84.0, rect.center().y - g.size().y / 2.0),
                    g,
                    Color32::WHITE,
                );
                if r.clicked() {
                    picked = Some(kind);
                }
            }
        });
    });
    if let Some(kind) = picked {
        edit(app, key, fresh(kind, key, s));
    } else if !opened && (r.response.clicked_elsewhere() || ui.input(|i| i.key_pressed(Key::Escape))) {
        app.adv.choosing = None;
    }
}

fn table(app: &mut App, ui: &mut Ui, s: &State, list: &[(u8, Adv)]) {
    if list.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.18);
            let (r, _) = ui.allocate_exact_size(vec2(60.0, 52.0), Sense::hover());
            let st = Stroke::new(4.0, theme::active());
            ui.painter().circle_stroke(r.center() - vec2(4.0, 4.0), 17.0, st);
            ui.painter().line_segment([r.center() + vec2(8.0, 8.0), r.center() + vec2(21.0, 21.0)], st);
            ui.label(theme::heading("Advanced key not set yet"));
            ui.label("Click a key above and choose a type. The settings open here; press Save when you are done.");
        });
        return;
    }
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for (code, a) in list {
            ui.horizontal(|ui| {
                let (name, color) = adv_badge(a.type_code()).unwrap_or(("ADV", Color32::GRAY));
                let (r, _) = ui.allocate_exact_size(vec2(58.0, 26.0), Sense::hover());
                ui.painter().rect_filled(r, 5, color);
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::new(12.5, theme::bold()),
                    Color32::WHITE,
                );
                let key = s.key(*code).map(factory_name).unwrap_or_default();
                let label = format!("Edit {name} on {key}");
                if theme::key_chip(ui, &key, 34.0, theme::list(), Stroke::new(1.5, color), &label, false).clicked() {
                    edit(app, *code, a.clone());
                }
                let mut text = adv_summary(s, a);
                if let Adv::Macro { index, .. } = a
                    && let Some(m) = app.library.list.get(*index as usize)
                {
                    text = format!("{text}: {}", m.name);
                }
                ui.label(text);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Remove").clicked() {
                        let c = *code;
                        app.change(move |k, s| k.clear_adv(s, c));
                    }
                    if !matches!(a, Adv::Other(_)) && ui.button("Edit").clicked() {
                        edit(app, *code, a.clone());
                    }
                });
            });
            ui.separator();
        }
    });
}

fn key_test(app: &mut App, ui: &mut Ui) {
    theme::card(theme::surface()).corner_radius(0).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::heading("Key test"));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if !app.adv.strokes.is_empty() && ui.button("Clear").clicked() {
                    app.adv.strokes.clear();
                }
            });
        });
        Frame::new().fill(theme::list_head()).corner_radius(6).inner_margin(10).show(ui, |ui| {
            ui.set_min_size(vec2(ui.available_width(), 74.0));
            if app.adv.strokes.is_empty() {
                ui.label(theme::small("Press keys on the keyboard to see what Windows receives."));
            }
            ui.horizontal_wrapped(|ui| {
                for (k, up) in &app.adv.strokes {
                    let arrow = if *up { "↑" } else { "↓" };
                    ui.label(RichText::new(format!("{arrow} {}", keys::name(*k))).color(if *up {
                        theme::icon()
                    } else {
                        theme::link()
                    }));
                }
            });
        });
    });
}

fn drawer(app: &mut App, ctx: &Context, s: &State) {
    let Some(mut e) = app.adv.editor.take() else { return };
    let screen = ctx.content_rect();
    let height = (screen.height() * 0.42).max(340.0);
    let id = Id::unique("editor");
    let area = Modal::default_area(id).anchor(Align2::LEFT_BOTTOM, Vec2::ZERO);
    let modal = Modal::new(id)
        .area(area)
        .backdrop_color(Color32::from_black_alpha(90))
        .frame(Frame::new().fill(theme::panel()).inner_margin(16));
    let (mut save, mut close) = (false, false);
    let trouble = problem(&e.adv, s, &app.library);
    let r = modal.show(ctx, |ui| {
        let size = vec2(screen.width() - 32.0, height - 32.0);
        ui.set_min_size(size);
        ui.set_max_size(size);
        ui.horizontal(|ui| {
            let (name, color) = adv_badge(e.adv.type_code()).unwrap();
            let key = s.key(e.key).map(factory_name).unwrap_or_default();
            ui.label(RichText::new(name).font(FontId::new(18.0, theme::bold())).color(color));
            ui.label(theme::heading(format!("on key {key}")));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                save = ui
                    .add_enabled_ui(trouble.is_none(), |ui| theme::filled(ui, "Save", theme::slate(), vec2(76.0, 32.0)))
                    .inner
                    .clicked();
                close = theme::plain(ui, "Cancel", vec2(76.0, 32.0)).clicked();
                if let Some(t) = &trouble {
                    ui.label(RichText::new(t).color(theme::ACCENT));
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            let left = if matches!(e.adv, Adv::Dks { .. }) { 520.0 } else { 410.0 };
            ui.allocate_ui_with_layout(vec2(left, ui.available_height()), egui::Layout::top_down(Align::Min), |ui| {
                ScrollArea::vertical().id_salt("fields").auto_shrink(false).show(ui, |ui| fields(app, ui, s, &mut e));
            });
            ui.add_space(12.0);
            if !matches!(e.adv, Adv::Macro { .. }) {
                // A SOCD partner is a key on the keyboard, not a media function.
                let categories = if matches!(e.adv, Adv::Socd { .. }) { 4 } else { 6 };
                if let Some(f) = pages::palette(ui, &mut e.category, categories, true, None)
                    && let Err(m) = put(&mut e, s, f)
                {
                    app.error(ctx, m);
                }
            }
        });
    });
    if save {
        let (key, adv) = (e.key, e.adv);
        if let Adv::Macro { index, mode, delay_ms, .. } = adv {
            let steps = app.library.list[index as usize].steps();
            app.change(move |k, s| {
                if s.adv(key).is_some_and(|a| a.type_code() != adv_type::MACRO) {
                    k.clear_adv(s, key)?;
                }
                k.write_macro(s, key, &steps, index, mode, delay_ms)
            });
        } else {
            app.change(move |k, s| {
                // Frees the partner when a SOCD pair changes.
                if matches!(s.adv(key), Some(Adv::Socd { .. })) {
                    k.clear_adv(s, key)?;
                }
                if let Adv::Socd { keys, .. } = &adv
                    && s.adv(keys[1]).is_some()
                {
                    k.clear_adv(s, keys[1])?;
                }
                k.write_adv(s, key, &adv)
            });
        }
    } else if !close && !r.should_close() {
        app.adv.editor = Some(e);
    }
}

/// Puts a function from the palette into the active slot and moves on.
fn put(e: &mut Editor, s: &State, f: u16) -> Result<(), String> {
    let slot = e.slot;
    match &mut e.adv {
        Adv::Dks { keys, .. } => keys[slot.min(3)] = f,
        Adv::Mpt { keys, .. } => {
            keys[slot.min(2)] = f;
            e.slot = (slot + 1) % 3;
        }
        Adv::Mt { hold, tap, .. } => {
            *(if slot == 0 { hold } else { tap }) = f;
        }
        Adv::Tgl { key, .. } | Adv::End { key } => *key = f,
        Adv::Socd { keys, out, bind_output, .. } => match slot {
            0 | 1 => {
                let k = u8::try_from(f).ok().and_then(|c| s.key(c)).ok_or("This key is not on your keyboard.")?;
                if k.code == keys[0] {
                    return Err("Choose a different key than the first one.".into());
                }
                keys[1] = k.code;
                if !*bind_output || out[1] == 0 {
                    out[1] = k.layer(0);
                }
            }
            n => out[(n - 2).min(1)] = f,
        },
        Adv::Macro { .. } | Adv::Other(_) => {}
    }
    Ok(())
}

fn chip(ui: &mut Ui, slot: &mut usize, n: usize, code: u16, edge: Option<Color32>, what: &str) {
    let active = *slot == n;
    let text = if code == 0 { String::new() } else { keys::name(code) };
    let fill = if active {
        theme::pick(Color32::from_rgb(186, 186, 196), Color32::from_rgb(94, 94, 116))
    } else {
        theme::list()
    };
    let stroke = edge.map_or(Stroke::NONE, |c| Stroke::new(1.5, c));
    let label = format!("{what}: {}", if code == 0 { "empty".into() } else { describe(code) });
    if theme::key_chip(ui, &text, 44.0, fill, stroke, &label, active).clicked() {
        *slot = n;
    }
}

fn travel(ui: &mut Ui, v: &mut u16, s: &State, label: &str) {
    let mut x = *v as f64 / 1000.0;
    let (lo, hi) = (s.range.min as f64 / 1000.0, s.range.max as f64 / 1000.0);
    let step = (s.range.step as f64 / 1000.0).max(0.01);
    let width = (ui.available_width() - 210.0).clamp(80.0, 200.0);
    let a = theme::slider(ui, &mut x, lo..=hi, step, width, label).changed();
    if theme::stepper(ui, &mut x, lo..=hi, step, label) || a {
        *v = (x * 1000.0).round() as u16;
    }
    ui.label("mm");
}

fn delay<T: Copy + TryFrom<u32> + Into<u32>>(
    ui: &mut Ui,
    v: &mut T,
    range: std::ops::RangeInclusive<f64>,
    label: &str,
) {
    ui.label(label);
    ui.horizontal(|ui| {
        let mut x: f64 = (*v).into() as f64;
        let a = theme::slider(ui, &mut x, range.clone(), 10.0, 200.0, label).changed();
        if (theme::stepper(ui, &mut x, range, 10.0, label) || a)
            && let Ok(n) = T::try_from(x as u32)
        {
            *v = n;
        }
        ui.label("ms");
    });
}

fn fields(app: &App, ui: &mut Ui, s: &State, e: &mut Editor) {
    let slot = &mut e.slot;
    match &mut e.adv {
        Adv::Dks { keys, marks, travel: depth } => {
            const X0: f32 = 86.0;
            const DX: f32 = 62.0;
            let (head, _) = ui.allocate_exact_size(vec2(480.0, 26.0), Sense::hover());
            for (i, (arrow, d)) in
                [("↓", depth[0]), ("↓", depth[1]), ("↑", depth[1]), ("↑", depth[0])].iter().enumerate()
            {
                let at = pos2(head.left() + X0 + DX * 2.0 * i as f32, head.center().y);
                let text = format!("{arrow} {:.2} mm", *d as f64 / 1000.0);
                ui.painter().text(at, Align2::CENTER_CENTER, text, FontId::proportional(13.0), theme::body());
            }
            for row in 0..4 {
                ui.horizontal(|ui| {
                    chip(ui, slot, row, keys[row], None, &format!("Function {}", row + 1));
                    let (r, _) = ui.allocate_exact_size(vec2(420.0, 44.0), Sense::hover());
                    let x0 = head.left() + X0;
                    let y = r.center().y;
                    let on = |i: usize| marks[row] & DKS_DOTS[i] != 0;
                    for i in 0..6 {
                        let color = if on(i) && on(i + 1) { theme::primary() } else { theme::groove() };
                        ui.painter().hline(x0 + DX * i as f32..=x0 + DX * (i + 1) as f32, y, Stroke::new(3.0, color));
                    }
                    let mut flip = None;
                    for i in 0..7 {
                        let c = pos2(x0 + DX * i as f32, y);
                        let hit = Rect::from_center_size(c, Vec2::splat(26.0));
                        let resp = ui.interact(hit, ui.scope_id().with(("dot", row, i)), Sense::click());
                        let what =
                            ["press", "going down", "bottom", "held", "leaving bottom", "going up", "release"][i];
                        resp.widget_info(|| {
                            WidgetInfo::selected(Role::CheckBox, true, on(i), format!("Function {} at {what}", row + 1))
                        });
                        let color = if on(i) {
                            theme::primary()
                        } else if resp.hovered() || resp.has_focus() {
                            theme::active()
                        } else {
                            theme::groove()
                        };
                        if i % 2 == 0 {
                            ui.painter().circle_filled(c, 9.0, color);
                        } else {
                            ui.painter().rect_filled(Rect::from_center_size(c, Vec2::splat(13.0)), 2, color);
                        }
                        if resp.clicked() {
                            flip = Some(DKS_DOTS[i]);
                        }
                    }
                    if let Some(bits) = flip {
                        marks[row] = if marks[row] & bits != 0 { marks[row] & !bits } else { marks[row] | bits };
                    }
                });
            }
            for (i, name) in ["First trigger position", "Second trigger position"].iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(160.0, 24.0), Label::new(*name));
                    travel(ui, &mut depth[i], s, name);
                });
            }
        }
        Adv::Mpt { keys, travel: depth } => {
            for i in 0..3 {
                ui.horizontal(|ui| {
                    chip(ui, slot, i, keys[i], None, &format!("Key {}", i + 1));
                    travel(ui, &mut depth[i], s, &format!("Depth {}", i + 1));
                });
            }
        }
        Adv::Mt { hold, tap, delay_ms } => {
            ui.horizontal(|ui| {
                for (i, (name, code)) in [("Press and hold", *hold), ("Single click", *tap)].into_iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(130.0);
                        chip(ui, slot, i, code, None, name);
                        ui.label(name);
                    });
                }
            });
            delay(ui, delay_ms, DELAYS, "Long press trigger delay (unit: ms)");
        }
        Adv::Tgl { key, delay_ms } => {
            chip(ui, slot, 0, *key, None, "Repeated key");
            delay(ui, delay_ms, DELAYS, "Long press trigger delay (unit: ms)");
        }
        Adv::End { key } => {
            chip(ui, slot, 0, *key, None, "Key sent on release");
            ui.label("Sent when the key is released");
        }
        Adv::Socd { keys, out, bind_output, mode } => {
            for (v, text) in
                [(false, "Bind position (two keys of the keyboard)"), (true, "Bind key value (what the two keys send)")]
            {
                if theme::radio(ui, *bind_output == v, text).clicked() && *bind_output != v {
                    *bind_output = v;
                    *slot = if v { 2 } else { 1 };
                    for i in 0..2 {
                        out[i] = s.key(keys[i]).map_or(0, |k| k.layer(0));
                    }
                }
            }
            ui.add_space(4.0);
            let own = |c: u8| if c == 0 { 0 } else { c as u16 };
            let (red, blue) = (Color32::from_rgb(214, 60, 70), Color32::from_rgb(40, 130, 230));
            ui.horizontal(|ui| {
                ui.add_sized(vec2(76.0, 20.0), Label::new("Keys"));
                let mut fixed = usize::MAX;
                chip(ui, &mut fixed, 0, own(keys[0]), Some(red), "First key");
                ui.label("⇄");
                chip(ui, slot, 1, own(keys[1]), Some(blue), "Second key");
            });
            if *bind_output {
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(76.0, 20.0), Label::new("They send"));
                    chip(ui, slot, 2, out[0], Some(red), "First value");
                    ui.label("⇄");
                    chip(ui, slot, 3, out[1], Some(blue), "Second value");
                });
            }
            const HOW: [&str; 4] = [
                "Later key overrides the earlier one",
                "Red key has priority",
                "Blue key has priority",
                "Neutral (both pressed: neither counts)",
            ];
            ComboBox::from_id_salt("socd").width(290.0).selected_text(HOW[(*mode as usize).min(3)]).show_ui(ui, |ui| {
                for (i, h) in HOW.iter().enumerate() {
                    ui.selectable_value(mode, i as u8, *h);
                }
            });
        }
        Adv::Macro { index, mode, delay_ms, repeat } => {
            ui.label(theme::heading("Macro"));
            let list = &app.library.list;
            let text = list.get(*index as usize).map_or("Choose…".into(), |m| m.name.clone());
            ComboBox::from_id_salt("macro").width(290.0).selected_text(text).show_ui(ui, |ui| {
                for (i, m) in list.iter().enumerate() {
                    ui.selectable_value(index, i as u16, format!("{} ({} events)", m.name, m.steps().len()));
                }
            });
            for (i, h) in [
                "Click to play once",
                "Click to repeat, click again to stop",
                "Repeat while held, stop at once on release",
                "Repeat while held, finish the current round on release",
            ]
            .iter()
            .enumerate()
            {
                theme::radio_value(ui, mode, i as u8, *h);
            }
            *repeat = if *mode == 0 { 1 } else { 65530 };
            if *mode != 0 {
                delay(ui, delay_ms, 0.0..=5000.0, "Pause between rounds");
            }
            ui.add(Label::new(theme::small(
                "The keyboard gets a copy of the macro when you save. The web driver puts every macro in the same place on \
                 the keyboard, so a second macro may replace the first. After editing a macro, save it here again.",
            )).wrap());
        }
        Adv::Other(_) => {
            ui.label("This function was set by another program. It can be removed, but not edited here.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macros::Library;
    use rk_protocol::{Keyboard, sim::SimKeyboard};

    #[test]
    fn a_pair_is_filled_checked_and_listed_once() {
        let mut kb = Keyboard::new(SimKeyboard::default());
        let mut s = kb.read_state(5638).unwrap();
        let lib = Library::load(None).0;
        let mut e = Editor { key: 4, adv: fresh(adv_type::SOCD, 4, &s), slot: 1, category: 0 };
        assert!(problem(&e.adv, &s, &lib).is_some());
        assert!(put(&mut e, &s, 4).is_err(), "same key twice");
        assert!(put(&mut e, &s, 111).is_err(), "F20 is not on the board");
        put(&mut e, &s, 7).unwrap();
        assert_eq!(problem(&e.adv, &s, &lib), None);
        kb.write_adv(&mut s, 4, &e.adv).unwrap();
        assert_eq!(configured(&s).len(), 1);
        assert_eq!(s.adv(7), s.adv(4));
    }

    #[test]
    fn unfinished_settings_cannot_be_saved() {
        let s = Keyboard::new(SimKeyboard::default()).read_state(5638).unwrap();
        let lib = Library::load(None).0;
        for (kind, _) in TYPES {
            let a = fresh(kind, 4, &s);
            let ok = matches!(kind, adv_type::TGL | adv_type::MPT);
            assert_eq!(problem(&a, &s, &lib).is_none(), ok, "{a:?}");
        }
        let deep = Adv::Mpt { keys: [4, 5, 6], travel: [1000, 1000, 1500] };
        assert!(problem(&deep, &s, &lib).is_some());
    }
}
