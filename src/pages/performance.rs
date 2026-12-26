//! Performance: actuation, rapid trigger, dead zones, polling rate, calibration.
use crate::app::{App, Ask, adv_badge, base_name};
use crate::link::Command;
use crate::{board, pages, theme};
use eframe::egui::*;
use rk_protocol::{Global, KeyValue, REPORT_RATES, State, TouchMode, UNSET, kv, slot};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct View {
    pub tab: usize,
    pub selected: BTreeSet<u8>,
    pub travel_test: bool,
    pub calibrating: bool,
    /// Deepest travel seen per matrix position during calibration, micrometres.
    depth: BTreeMap<u8, u16>,
    /// Slider positions not yet confirmed by the keyboard.
    editing: BTreeMap<u8, f64>,
}

impl View {
    pub fn forget(&mut self) {
        self.editing.clear();
    }
}

const TABS: [&str; 4] = ["Normal Mode", "RT Mode", "Advanced Settings", "Keyboard Calibration"];
const GLOBAL: u8 = 200;
const DEFAULT_RT: u16 = 300;

pub fn rate_name(i: u8) -> String {
    let r = REPORT_RATES.get(i as usize).copied().unwrap_or("?");
    if r.ends_with('K') { format!("{r}Hz") } else { format!("{r} Hz") }
}

fn mm(v: u16) -> f64 {
    v as f64 / 1000.0
}

fn um(v: f64) -> u16 {
    (v * 1000.0).round().clamp(0.0, 60000.0) as u16
}

/// Values that give the selected keys one new setting.
fn edits(s: &State, selected: &BTreeSet<u8>, tab: usize, field: u8, value: u16) -> Vec<KeyValue> {
    let mut out = vec![];
    for k in selected.iter().filter_map(|c| s.key(*c)) {
        match tab {
            0 => out.push(kv(k.code, slot::MODE, k.mode_value(TouchMode::Single))),
            1 => {
                out.push(kv(k.code, slot::MODE, k.mode_value(TouchMode::Rapid)));
                // A key that never used rapid trigger has no distances yet.
                for f in [slot::RT_PRESS, slot::RT_RELEASE] {
                    if f != field && matches!(k.get(f), 0 | UNSET) {
                        out.push(kv(k.code, f, DEFAULT_RT));
                    }
                }
            }
            _ => {}
        }
        out.push(kv(k.code, field, value));
    }
    out.sort_by_key(|v| v.slot);
    out
}

/// Slider and number box for one distance. Returns the value once settled.
fn distance(
    ui: &mut Ui,
    view: &mut BTreeMap<u8, f64>,
    field: u8,
    current: u16,
    range: (f64, f64),
    step: f64,
    label: &str,
) -> Option<u16> {
    let mut v =
        view.get(&field).copied().unwrap_or(mm(if current == UNSET { 0 } else { current })).clamp(range.0, range.1);
    let before = v;
    let mut done = false;
    ui.horizontal(|ui| {
        let r = theme::slider(
            ui,
            &mut v,
            range.0..=range.1,
            step,
            (ui.available_width() - 210.0).clamp(120.0, 320.0),
            label,
        );
        done |= r.drag_stopped() || (r.changed() && !r.dragged());
        done |= theme::stepper(ui, &mut v, range.0..=range.1, step, label);
        ui.label("mm");
    });
    if v != before || done {
        view.insert(field, v);
    }
    done.then(|| um(v))
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(theme::heading(text));
}

fn note(ui: &mut Ui, color: Option<Color32>, text: &str) {
    ui.horizontal_top(|ui| {
        if let Some(c) = color {
            let (r, _) = ui.allocate_exact_size(vec2(12.0, 18.0), Sense::hover());
            ui.painter().rect_filled(r.shrink2(vec2(3.0, 3.0)), 1, c);
        }
        ui.add(Label::new(theme::small(text)).wrap());
    });
}

pub fn show(app: &mut App, ui: &mut Ui, s: &State) {
    if app.perf.calibrating
        && let Some(l) = &app.live
    {
        for k in &s.keys {
            let t = l.travel[k.row as usize][k.col as usize];
            let d = app.perf.depth.entry(k.code).or_default();
            *d = t.max(*d);
        }
    }
    pages::profiles(app, ui, s);
    pages::tools(ui, 312.0, |ui| {
        Panel::right("test").exact_size(226.0).resizable(false).show_separator_line(false).frame(Frame::NONE).show(
            ui,
            |ui| {
                travel_card(app, ui, s);
            },
        );
        CentralPanel::default().frame(Frame::new().outer_margin(Margin { right: 12, ..Margin::ZERO })).show(ui, |ui| {
            theme::card(theme::surface()).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    for (i, t) in TABS.iter().enumerate() {
                        let on = app.perf.tab == i;
                        let (fill, color) =
                            if on { (theme::primary(), Color32::WHITE) } else { (theme::list(), theme::body()) };
                        let b =
                            Button::new(RichText::new(*t).color(color)).fill(fill).stroke(Stroke::NONE).selected(on);
                        if ui.add_enabled(!app.perf.calibrating || on, b.min_size(vec2(0.0, 32.0))).clicked() {
                            app.perf.tab = i;
                            app.perf.editing.clear();
                        }
                    }
                });
                ui.add_space(6.0);
                ScrollArea::vertical().id_salt(("perf", app.perf.tab)).auto_shrink(false).show(ui, |ui| {
                    match app.perf.tab {
                        0 => normal(app, ui, s),
                        1 => rapid(app, ui, s),
                        2 => advanced(app, ui, s),
                        _ => calibration(app, ui, s),
                    }
                });
            });
        });
    });
    CentralPanel::default().frame(Frame::new().inner_margin(Margin::symmetric(14, 10))).show(ui, |ui| {
        Panel::right("pick").exact_size(158.0).resizable(false).show_separator_line(false).frame(Frame::NONE).show(
            ui,
            |ui| {
                ui.add_enabled_ui(!app.perf.calibrating, |ui| select_card(app, ui, s));
            },
        );
        CentralPanel::default()
            .frame(Frame::new().outer_margin(Margin { right: 12, ..Margin::ZERO }))
            .show(ui, |ui| keyboard(app, ui, s));
    });
}

fn keyboard(app: &mut App, ui: &mut Ui, s: &State) {
    let avail = ui.available_size() - vec2(0.0, 24.0);
    let width = board::fit_width(&app.layout, avail);
    let max = s.range.max;
    let view = &app.perf;
    let live = app.live.as_ref();
    let mut reply = board::Reply::default();
    ui.vertical_centered(|ui| {
        ui.add_space(((avail.y - board::height_for(&app.layout, width)) / 2.0).max(0.0));
        reply = board::show(ui, &app.layout, &s.keys, width, !view.calibrating, |k| {
            let (mode, f) = (k.touch_mode(), |v: u16| format!("{:.2}", mm(v)));
            if view.calibrating {
                let d = view.depth.get(&k.code).copied().unwrap_or(0);
                let axis = Some(k.get(slot::AXIS)).filter(|a| (1000..6000).contains(a)).unwrap_or(max);
                let fill = if d + 10 >= axis { Some(theme::GREEN_VALUE) } else { (d > 200).then_some(theme::ORANGE) };
                return board::Cap {
                    text: base_name(k),
                    fill,
                    bottom_right: (d > 0).then(|| f(d)),
                    ..Default::default()
                };
            }
            let travel = live.map_or(0, |l| l.travel[k.row as usize][k.col as usize]);
            let own = mode != TouchMode::Global;
            let rt = mode == TouchMode::Rapid;
            board::Cap {
                text: base_name(k),
                selected: view.selected.contains(&k.code),
                fill: (travel > 100).then_some(theme::BLUE),
                badge: if own { None } else { adv_badge(k.adv_type()) },
                top_left: own.then(|| f(k.get(slot::ACTUATION))),
                bottom_left: rt.then(|| f(k.get(slot::RT_PRESS))),
                bottom_right: rt.then(|| f(k.get(slot::RT_RELEASE))),
                tip: Some(tip(s, k)),
                ..Default::default()
            }
        });
        ui.add_space(3.0);
        ui.label(if view.calibrating {
            "Press every key all the way down. Finished keys turn green."
        } else {
            "Click keys or drag a box around them to select."
        });
    });
    if app.perf.calibrating {
        return;
    }
    if let Some((c, _)) = reply.clicked {
        if !app.perf.selected.remove(&c) {
            app.perf.selected.insert(c);
        }
        app.perf.editing.clear();
    }
    if let Some(b) = reply.boxed.filter(|b| !b.is_empty()) {
        app.perf.selected.extend(b);
        app.perf.editing.clear();
    }
}

fn tip(s: &State, k: &rk_protocol::Key) -> String {
    let f = |v: u16| if v == UNSET { "–".to_string() } else { format!("{:.2} mm", mm(v)) };
    let head = match k.touch_mode() {
        TouchMode::Global => format!("Global Trigger\nActuation {}", f(s.global.actuation)),
        TouchMode::Single => format!("Single Key Trigger\nActuation {}", f(k.get(slot::ACTUATION))),
        TouchMode::Rapid => format!(
            "Rapid Trigger\nActuation {}\nPress {}\nRelease {}",
            f(k.get(slot::ACTUATION)),
            f(k.get(slot::RT_PRESS)),
            f(k.get(slot::RT_RELEASE))
        ),
    };
    format!("{head}\nDeadzone top {} / bottom {}", f(k.get(slot::DEAD_PRESS)), f(k.get(slot::DEAD_RELEASE)))
}

fn select_card(app: &mut App, ui: &mut Ui, s: &State) {
    theme::card(theme::surface()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.with_layout(Layout::top_down(Align::Center), |ui| select_buttons(app, ui, s));
    });
}

fn select_buttons(app: &mut App, ui: &mut Ui, s: &State) {
    let tight = ui.ctx().content_rect().height() < 800.0;
    ui.spacing_mut().item_spacing.y = if tight { 5.0 } else { 8.0 };
    let size = vec2(ui.available_width(), if tight { 30.0 } else { 34.0 });
    let sel = &mut app.perf.selected;
    let has = |c: u8| s.key(c).is_some();
    let mut changed = false;
    for (name, codes) in [
        ("Select All", s.keys.iter().map(|k| k.code).collect::<Vec<u8>>()),
        ("WASD", vec![26, 4, 22, 7]),
        ("Number Keys", (30..=39).collect()),
        ("Letter Keys", (4..=29).collect()),
    ] {
        if theme::plain(ui, name, size).clicked() {
            if name == "Select All" {
                sel.clear();
            }
            sel.extend(codes.into_iter().filter(|c| has(*c)));
            changed = true;
        }
    }
    if theme::plain(ui, "Deselect", size).clicked() {
        sel.clear();
        changed = true;
    }
    let reset = ui.add_enabled_ui(!sel.is_empty(), |ui| theme::filled(ui, "Reset Travel", theme::RED, size)).inner;
    let reset = reset.on_hover_text("Selected keys use the global trigger again");
    let selected = sel.clone();
    if changed {
        app.perf.editing.clear();
    }
    if reset.clicked() {
        app.change(move |k, s| {
            let v: Vec<_> = selected
                .iter()
                .filter_map(|c| s.key(*c))
                .map(|k| kv(k.code, slot::MODE, k.mode_value(TouchMode::Global)))
                .collect();
            k.write_values(s, &v)
        });
    }
    ui.label(theme::small(format!("{} selected", app.perf.selected.len())));
}

fn limits(s: &State) -> ((f64, f64), f64) {
    ((mm(s.range.min).max(0.01), mm(s.range.max)), mm(s.range.step).max(0.01))
}

/// Value shown for a selection: that of its first key.
fn shown(app: &App, s: &State, field: u8, fallback: u16) -> u16 {
    let first = app.perf.selected.iter().next().and_then(|c| s.key(*c));
    first.map(|k| k.get(field)).filter(|v| *v != UNSET).unwrap_or(fallback)
}

fn key_setting(
    app: &mut App,
    ui: &mut Ui,
    s: &State,
    field: u8,
    fallback: u16,
    range: (f64, f64),
    step: f64,
    label: &str,
) {
    let on = !app.perf.selected.is_empty();
    let current = shown(app, s, field, fallback);
    let hit = ui.add_enabled_ui(on, |ui| distance(ui, &mut app.perf.editing, field, current, range, step, label)).inner;
    if let Some(v) = hit {
        let values = edits(s, &app.perf.selected, app.perf.tab, field, v);
        app.change(move |k, s| k.write_values(s, &values));
    }
}

fn need_selection(app: &App, ui: &mut Ui) {
    if app.perf.selected.is_empty() {
        ui.label(theme::small("Select one or more keys above to change these.").color(theme::ACCENT));
    }
}

fn normal(app: &mut App, ui: &mut Ui, s: &State) {
    let (range, step) = limits(s);
    title(ui, "Global Trigger");
    note(ui, None, "Actuation point of every key that has no trigger of its own. It is not printed on the keys.");
    if let Some(v) = distance(ui, &mut app.perf.editing, GLOBAL, s.global.actuation, range, step, "Global actuation") {
        let g = Global { actuation: v, ..s.global };
        app.change(move |k, s| k.write_global(s, g));
    }
    ui.add_space(8.0);
    title(ui, "Single Key Trigger (Selected Key)");
    note(
        ui,
        Some(theme::GREEN_VALUE),
        "Actuation point of the selected keys, shown in green at the top left of a key.",
    );
    key_setting(app, ui, s, slot::ACTUATION, 2000, range, step, "Single key actuation");
    need_selection(app, ui);
}

fn rapid(app: &mut App, ui: &mut Ui, s: &State) {
    let (range, step) = limits(s);
    ui.columns(2, |c| {
        let ui = &mut c[0];
        title(ui, "Rapid Trigger");
        note(ui, None, "Keys fire and reset by movement instead of at one fixed depth.");
        let on =
            app.perf.selected.iter().next().and_then(|c| s.key(*c)).is_some_and(|k| k.touch_mode() == TouchMode::Rapid);
        let mut want = on;
        let enabled = !app.perf.selected.is_empty();
        ui.add_enabled_ui(enabled, |ui| theme::switch(ui, &mut want, "Rapid trigger for the selected keys"));
        if want != on {
            let values: Vec<_> = if want {
                let v = shown(app, s, slot::RT_PRESS, DEFAULT_RT);
                edits(s, &app.perf.selected, 1, slot::RT_PRESS, if v == 0 { DEFAULT_RT } else { v })
            } else {
                let sel = app.perf.selected.iter().filter_map(|c| s.key(*c));
                sel.map(|k| kv(k.code, slot::MODE, k.mode_value(TouchMode::Single))).collect()
            };
            app.change(move |k, s| k.write_values(s, &values));
        }
        ui.add_space(6.0);
        title(ui, "Initial Actuation Point");
        note(ui, Some(theme::GREEN_VALUE), "Depth of the first press, green at the top left of a key.");
        key_setting(app, ui, s, slot::ACTUATION, 2000, range, step, "Initial actuation");
        need_selection(app, ui);
        let ui = &mut c[1];
        title(ui, "Dynamic Trigger Travel (Press)");
        note(ui, Some(theme::BLUE_VALUE), "Downward movement that fires the key again, blue at the bottom left.");
        key_setting(app, ui, s, slot::RT_PRESS, DEFAULT_RT, range, step, "Rapid trigger press travel");
        ui.add_space(6.0);
        title(ui, "Dynamic Reset Travel (Release)");
        note(ui, Some(theme::ORANGE_VALUE), "Upward movement that releases the key, orange at the bottom right.");
        key_setting(app, ui, s, slot::RT_RELEASE, DEFAULT_RT, range, step, "Rapid trigger release travel");
    });
}

fn snap_tap(app: &mut App, ui: &mut Ui, s: &State) {
    ui.horizontal(|ui| {
        title(ui, "WASD Snap Tap");
        let mut on = app.snap_for(s);
        if theme::switch(ui, &mut on, "Snap tap for this keyboard").changed() {
            app.set_snap_for(ui.ctx(), s, on);
        }
        if app.prefs.snap_tap {
            ui.label(theme::small("Already on for every keyboard, on the WASD Snap Tap page."));
        }
    });
    note(
        ui,
        None,
        "Of A and D, or W and S, the key pressed last counts. Remembered for this keyboard: it turns on by itself \
         whenever the keyboard is plugged in and RK Driver is open. Some games forbid it.",
    );
    ui.add_space(8.0);
}

fn advanced(app: &mut App, ui: &mut Ui, s: &State) {
    snap_tap(app, ui, s);
    title(ui, "Deadzone Settings (Selected Key)");
    note(
        ui,
        None,
        "Movement ignored at the very top and bottom of the stroke. About 0.2 mm avoids accidental and missed presses.",
    );
    ui.columns(2, |c| {
        c[0].label("Top Press");
        key_setting(app, &mut c[0], s, slot::DEAD_PRESS, 200, (0.0, 1.0), 0.01, "Press dead zone");
        c[1].label("Top Release");
        key_setting(app, &mut c[1], s, slot::DEAD_RELEASE, 200, (0.0, 1.0), 0.01, "Release dead zone");
    });
    need_selection(app, ui);
    ui.add_space(10.0);
    title(ui, "Polling Rate");
    let Some(rate) = s.rate else {
        ui.label("This keyboard does not report its polling rate.");
        return;
    };
    ComboBox::from_id_salt("rate").width(180.0).selected_text(rate_name(rate)).show_ui(ui, |ui| {
        for i in 0..REPORT_RATES.len() as u8 {
            if ui.selectable_label(i == rate, rate_name(i)).clicked() && i != rate {
                app.ask = Some(Ask::PollingRate(i));
            }
        }
    });
}

fn calibration(app: &mut App, ui: &mut Ui, s: &State) {
    title(ui, "Calibration Instructions");
    note(
        ui,
        None,
        "Press each key with normal force, all the way down, then let go. Rushing a key can make its calibration inaccurate.",
    );
    ui.add_space(4.0);
    let on = app.perf.calibrating;
    ui.horizontal(|ui| {
        let text = if on { "Save Calibration" } else { "Start Calibration" };
        if theme::filled(ui, text, theme::BLUE, vec2(170.0, 36.0)).clicked() {
            app.perf.calibrating = !on;
            app.perf.depth.clear();
            app.link.send(Command::Calibrate(!on));
        }
        let done = app.perf.depth.values().filter(|d| **d > 200).count();
        if on {
            ui.label(format!("{done} of {} keys pressed", s.keys.len()));
        }
    });
    ui.add_space(6.0);
    chart(app, ui, s);
}

/// Deepest travel per key, in keyboard order.
fn chart(app: &App, ui: &mut Ui, s: &State) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
    let p = ui.painter();
    let plot = rect.with_min_x(rect.left() + 34.0).shrink2(vec2(0.0, 8.0));
    let top = 4.5;
    for i in 0..5 {
        let v = 0.5 + i as f32;
        let y = plot.bottom() - plot.height() * v / top;
        p.hline(plot.x_range(), y, Stroke::new(1.0, theme::list()));
        p.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{v:.1}"),
            FontId::proportional(11.0),
            theme::body(),
        );
    }
    let w = plot.width() / s.keys.len().max(1) as f32;
    for (i, k) in s.keys.iter().enumerate() {
        let d = app.perf.depth.get(&k.code).copied().unwrap_or(0) as f32 / 1000.0;
        let x = plot.left() + w * i as f32;
        let bar = Rect::from_min_max(
            pos2(x + 1.0, plot.bottom() - plot.height() * (d / top).min(1.0)),
            pos2(x + w - 1.0, plot.bottom()),
        );
        p.rect_filled(bar, 1, theme::primary());
    }
}

fn travel_card(app: &mut App, ui: &mut Ui, s: &State) {
    theme::card(theme::surface()).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        ui.horizontal(|ui| {
            title(ui, "Travel Test");
            ui.add_space(8.0);
            ui.add_enabled_ui(!app.perf.calibrating, |ui| theme::switch(ui, &mut app.perf.travel_test, "Travel test"));
        });
        let max = s.range.max.max(1000);
        let deepest = app.live.as_ref().map_or(0, |l| l.travel.iter().flatten().copied().max().unwrap_or(0));
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), ui.available_height() - 28.0), Sense::hover());
        let p = ui.painter();
        let track = Rect::from_min_size(rect.min + vec2(44.0, 10.0), vec2(46.0, rect.height() - 20.0));
        p.rect_filled(track, 6, theme::list());
        let t = (deepest as f32 / max as f32).min(1.0);
        if t > 0.0 {
            p.rect_filled(track.with_max_y(track.top() + track.height() * t), 6, theme::primary());
        }
        let ruler = track.right() + 14.0;
        let steps = (max as f32 / 100.0).round() as i32;
        for i in 0..=steps {
            let y = track.top() + track.height() * (i as f32 * 100.0 / max as f32).min(1.0);
            let (len, labelled) = if i % 10 == 0 {
                (16.0, true)
            } else if i % 5 == 0 {
                (11.0, false)
            } else {
                (6.0, false)
            };
            p.hline(ruler..=ruler + len, y, Stroke::new(1.0, theme::icon()));
            if labelled {
                p.text(
                    pos2(ruler + 22.0, y),
                    Align2::LEFT_CENTER,
                    format!("{:.1}", i as f32 / 10.0),
                    FontId::proportional(12.0),
                    theme::body(),
                );
            }
        }
        ui.vertical_centered(|ui| ui.label(format!("Real-time Travel: {:.2} mm", mm(deepest))));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rk_protocol::{Keyboard, sim::SimKeyboard};

    #[test]
    fn edits_switch_mode_and_fill_missing_rapid_values() {
        let mut kb = Keyboard::new(SimKeyboard::default());
        let mut s = kb.read_state(5638).unwrap();
        for f in [slot::RT_PRESS, slot::RT_RELEASE] {
            s.key_mut(4).unwrap().raw[f as usize] = 0;
        }
        let sel = BTreeSet::from([4, 5]);
        let v = edits(&s, &sel, 1, slot::RT_PRESS, 150);
        kb.write_values(&mut s, &v).unwrap();
        for c in [4, 5] {
            let k = s.key(c).unwrap();
            assert_eq!((k.touch_mode(), k.get(slot::RT_PRESS)), (TouchMode::Rapid, 150));
            assert_ne!(k.get(slot::RT_RELEASE), 0);
        }
        // Dead zones leave the trigger mode alone.
        let v = edits(&s, &sel, 2, slot::DEAD_PRESS, 100);
        assert!(v.iter().all(|v| v.slot == slot::DEAD_PRESS));
        let v = edits(&s, &sel, 0, slot::ACTUATION, 1200);
        kb.write_values(&mut s, &v).unwrap();
        assert_eq!(s.key(4).unwrap().touch_mode(), TouchMode::Single);
    }
}
