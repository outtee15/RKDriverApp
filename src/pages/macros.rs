//! Macro Manager: record, edit, import and export key sequences.
use crate::app::{App, Ask};
use crate::keys;
use crate::macros::{Action, DEFAULT_DELAY, DELAY, MAX_DELAY, Macro, PRESS, RELEASE};
use crate::{pages, theme};
use eframe::egui::{self, *};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Default)]
enum Timing {
    #[default]
    Record,
    Default,
    Fixed,
}

pub struct View {
    current: usize,
    /// Working copy; written to the library on Save or when leaving it.
    draft: Option<Macro>,
    selected: Option<usize>,
    before: bool,
    insert_delay: bool,
    insert_key: u16,
    insert_ms: u32,
    category: usize,
    timing: Timing,
    fixed_ms: u32,
    pub recording: bool,
    last: Option<(usize, Instant)>,
    held: Vec<u16>,
    text: Option<String>,
    rename: Option<String>,
}

impl Default for View {
    fn default() -> Self {
        View {
            current: 0,
            draft: None,
            selected: None,
            before: true,
            insert_delay: false,
            insert_key: 4,
            insert_ms: DEFAULT_DELAY,
            category: 0,
            timing: Timing::Record,
            fixed_ms: DEFAULT_DELAY,
            recording: false,
            last: None,
            held: vec![],
            text: None,
            rename: None,
        }
    }
}

/// HID key and Shift state that type a character on a US layout.
fn typed(c: char) -> Option<(u16, bool)> {
    const PLAIN: &str = "1234567890\n\u{1b}\u{8}\t -=[]\\\\;'`,./";
    const SHIFTED: &str = "!@#$%^&*()\0\0\0\0\0_+{}|\0:\"~<>?";
    match c {
        'a'..='z' => Some((c as u16 - 'a' as u16 + 4, false)),
        'A'..='Z' => Some((c as u16 - 'A' as u16 + 4, true)),
        _ => {
            let at = |s: &str| s.chars().position(|x| x == c && c != '\0').map(|i| i as u16 + 30);
            at(PLAIN).map(|k| (k, false)).or_else(|| at(SHIFTED).map(|k| (k, true)))
        }
    }
}

/// Key strokes that type a text, and the characters that have no key.
fn spell(text: &str, delay: u32) -> (Vec<Action>, String) {
    let mut out = vec![];
    let mut missing = String::new();
    let mut shift = false;
    let step = |key, action| Action { action, delay, key, index: 0 };
    for c in text.chars().filter(|c| *c != '\r') {
        let Some((key, upper)) = typed(c) else {
            missing.push(c);
            continue;
        };
        if upper != shift {
            out.push(step(225, if upper { PRESS } else { RELEASE }));
            shift = upper;
        }
        out.push(step(key, PRESS));
        out.push(step(key, RELEASE));
    }
    if shift {
        out.push(step(225, RELEASE));
    }
    (out, missing)
}

impl View {
    /// Adds a recorded stroke and times the one before it. Key repeats are dropped.
    fn stroke(&mut self, key: u16, release: bool, at: Instant) {
        if release {
            let Some(i) = self.held.iter().position(|k| *k == key) else { return };
            self.held.remove(i);
        } else if self.held.contains(&key) {
            return;
        } else {
            self.held.push(key);
        }
        let Some(m) = &mut self.draft else { return };
        if let Some((i, t)) = self.last
            && self.timing == Timing::Record
            && let Some(a) = m.actions.get_mut(i)
        {
            a.delay = at.saturating_duration_since(t).as_millis().min(MAX_DELAY as u128) as u32;
        }
        let delay = if self.timing == Timing::Fixed { self.fixed_ms } else { DEFAULT_DELAY };
        m.actions.push(Action { action: if release { RELEASE } else { PRESS }, delay, key, index: m.actions.len() });
        self.last = Some((m.actions.len() - 1, at));
    }

    fn stop(&mut self) {
        self.recording = false;
        self.last = None;
        // Never leave a key pressed at the end of a macro.
        for key in std::mem::take(&mut self.held).into_iter().rev() {
            if let Some(m) = &mut self.draft {
                m.actions.push(Action { action: RELEASE, delay: DEFAULT_DELAY, key, index: m.actions.len() });
            }
        }
    }

    fn insert(&mut self, new: Vec<Action>) {
        let Some(m) = &mut self.draft else { return };
        let at = match self.selected {
            Some(i) if self.before => i,
            Some(i) => i + 1,
            None => m.actions.len(),
        }
        .min(m.actions.len());
        let n = new.len();
        m.actions.splice(at..at, new);
        m.renumber();
        self.selected = self.selected.map(|_| if self.before { at + n } else { at + n - 1 }.min(m.actions.len() - 1));
    }
}

fn dirty(app: &App) -> bool {
    app.macros.draft.as_ref().is_some_and(|d| app.library.list.get(app.macros.current) != Some(d))
}

/// Writes the working copy to the library.
pub fn store(app: &mut App, ctx: &Context) {
    if dirty(app)
        && let Some(d) = app.macros.draft.clone()
        && let Some(m) = app.library.list.get_mut(app.macros.current)
    {
        *m = d;
        app.save_library(ctx);
    }
}

/// Keeps unsaved edits when the window closes.
pub fn store_quietly(app: &mut App) {
    app.macros.stop();
    if dirty(app)
        && let Some(d) = app.macros.draft.take()
        && let Some(m) = app.library.list.get_mut(app.macros.current)
    {
        *m = d;
        let _ = app.library.save();
    }
}

fn select(app: &mut App, ctx: &Context, i: usize) {
    app.macros.stop();
    store(app, ctx);
    app.macros.current = i;
    app.macros.draft = None;
    app.macros.selected = None;
    app.macros.rename = None;
}

fn add(app: &mut App, ctx: &Context, mut m: Macro) {
    let base = m.name.trim().to_string();
    let base = if base.is_empty() { "Macro".to_string() } else { base };
    m.name = base.clone();
    let mut n = 2;
    while app.library.list.iter().any(|x| x.name == m.name) {
        m.name = format!("{base} {n}");
        n += 1;
    }
    app.library.list.push(m);
    select(app, ctx, app.library.list.len() - 1);
    app.save_library(ctx);
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if app.macros.recording {
        while let Some(s) = app.recorder.as_ref().and_then(|r| r.poll()) {
            app.macros.stroke(s.key, s.release, s.at);
        }
    }
    app.macros.current = app.macros.current.min(app.library.list.len() - 1);
    if app.macros.draft.is_none() {
        app.macros.draft = Some(app.library.list[app.macros.current].clone());
    }
    pages::side_list(ui, 270.0, |ui| list(app, ui, &ctx));
    CentralPanel::default().frame(Frame::new().inner_margin(16)).show(ui, |ui| {
        settings(app, ui);
        ui.add_space(12.0);
        theme::card(theme::surface()).inner_margin(16).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            record(app, ui, &ctx);
        });
    });
    text_window(app, &ctx);
}

fn list(app: &mut App, ui: &mut Ui, ctx: &Context) {
    theme::list_title(ui, "Macro List");
    let mut picked = None;
    let mut menu = None;
    let height = ui.available_height() - 60.0;
    ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, m) in app.library.list.iter().enumerate() {
            let on = i == app.macros.current;
            if on && let Some(name) = &mut app.macros.rename {
                let r =
                    ui.add_sized(vec2(ui.available_width() - 12.0, 36.0), TextEdit::singleline(name).char_limit(40));
                r.request_focus();
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    menu = Some((i, "Cancel"));
                } else if ui.input(|i| i.key_pressed(Key::Enter)) || r.clicked_elsewhere() {
                    menu = Some((i, "Renamed"));
                }
                continue;
            }
            let row = ui.scope(|ui| theme::list_item(ui, &m.name, on)).inner;
            if row.clicked() && !on {
                picked = Some(i);
            }
            let at = Rect::from_center_size(row.rect.right_center() - vec2(24.0, 0.0), vec2(30.0, 28.0));
            let dots = ui.put(at, Button::new("…").frame(false));
            dots.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Options for {}", m.name)));
            Popup::menu(&dots).show(|ui| {
                for c in ["Rename", "Duplicate", "Export", "Delete"] {
                    if ui.button(c).clicked() {
                        menu = Some((i, c));
                        ui.close();
                    }
                }
            });
        }
    });
    if let Some(i) = picked {
        select(app, ctx, i);
    }
    if let Some((i, what)) = menu {
        if i != app.macros.current {
            select(app, ctx, i);
            app.macros.draft = Some(app.library.list[i].clone());
        }
        let current = app.macros.draft.clone().unwrap_or_else(|| app.library.list[i].clone());
        match what {
            "Rename" => app.macros.rename = Some(current.name),
            "Renamed" => {
                let name = app.macros.rename.take().unwrap_or_default().trim().to_string();
                if let Some(d) = app.macros.draft.as_mut().filter(|_| !name.is_empty()) {
                    d.name = name;
                }
                store(app, ctx);
            }
            "Cancel" => app.macros.rename = None,
            "Duplicate" => add(app, ctx, current),
            "Export" => export(app, ctx, &current),
            _ => app.ask = Some(Ask::RemoveMacro(i)),
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        if theme::filled(ui, "Add", theme::BLUE, vec2(112.0, 38.0)).clicked() {
            add(app, ctx, Macro::new("New Macro"));
        }
        if theme::filled(ui, "Import", theme::CYAN, vec2(112.0, 38.0)).clicked() {
            import(app, ctx);
        }
    });
}

fn export(app: &mut App, ctx: &Context, m: &Macro) {
    let safe: String =
        m.name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let file = rfd::FileDialog::new().add_filter("RK macro", &["rk"]).set_file_name(format!("{safe}.rk")).save_file();
    let Some(path) = file else { return };
    let text = serde_json::to_string(m).expect("macro is plain data");
    match std::fs::write(&path, text) {
        Ok(()) => app.inform(ctx, format!("Saved {}", path.display())),
        Err(e) => app.error(ctx, format!("Could not save the file: {e}")),
    }
}

fn import(app: &mut App, ctx: &Context) {
    let Some(path) = rfd::FileDialog::new().add_filter("RK macro", &["rk", "json"]).pick_file() else { return };
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Macro::from_json(&t)) {
        Ok(m) => add(app, ctx, m),
        Err(e) => app.error(ctx, format!("Could not import {}: {e}", path.display())),
    }
}

fn settings(app: &mut App, ui: &mut Ui) {
    let v = &mut app.macros;
    theme::card(theme::surface()).inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(theme::heading("Macro Settings"));
        ui.add_space(4.0);
        ui.add_enabled_ui(!v.recording, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Insert Event");
                let text = |b: bool| if b { "Insert event before this" } else { "Insert event after this" };
                ComboBox::from_id_salt("where").width(210.0).selected_text(text(v.before)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut v.before, true, text(true));
                    ui.selectable_value(&mut v.before, false, text(false));
                });
                ui.add_space(8.0);
                theme::radio_value(ui, &mut v.insert_delay, false, "Keyboard");
                theme::radio_value(ui, &mut v.insert_delay, true, "Delay");
                if v.insert_delay {
                    ui.add(DragValue::new(&mut v.insert_ms).range(1..=MAX_DELAY).suffix(" ms"));
                } else {
                    let b = ui.add(Button::new(keys::palette_name(v.insert_key)).min_size(vec2(110.0, 30.0)));
                    b.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Key to insert"));
                    Popup::menu(&b).close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(640.0).show(|ui| {
                        ui.set_max_height(250.0);
                        if let Some(k) = pages::palette(ui, &mut v.category, 5, true, Some(v.insert_key)) {
                            v.insert_key = k;
                            ui.close();
                        }
                    });
                }
                if theme::filled(ui, "Insert", theme::CYAN, vec2(84.0, 30.0)).clicked() {
                    let new = if v.insert_delay {
                        vec![Action { action: DELAY, delay: v.insert_ms, key: 0, index: 0 }]
                    } else {
                        let step = |action| Action { action, delay: DEFAULT_DELAY, key: v.insert_key, index: 0 };
                        vec![step(PRESS), step(RELEASE)]
                    };
                    v.insert(new);
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                theme::radio_value(ui, &mut v.timing, Timing::Record, "Record Delay");
                theme::radio_value(ui, &mut v.timing, Timing::Default, format!("Default Delay ({DEFAULT_DELAY} ms)"));
                theme::radio_value(ui, &mut v.timing, Timing::Fixed, "Fix Delay");
                ui.add_enabled(
                    v.timing == Timing::Fixed,
                    DragValue::new(&mut v.fixed_ms).range(1..=MAX_DELAY).suffix(" ms"),
                );
            });
        });
        ui.add_space(8.0);
        let (text, fill) = if v.recording { ("Stop Record", theme::RED) } else { ("Start Record", theme::BLUE) };
        ui.horizontal(|ui| {
            if theme::filled(ui, text, fill, vec2(140.0, 36.0)).clicked() {
                if v.recording {
                    v.stop();
                } else {
                    (v.recording, v.last) = (true, None);
                    v.held.clear();
                    v.selected = None;
                }
            }
            if v.recording {
                ui.label("Recording. Type on any keyboard, then click Stop Record.");
            }
        });
    });
}

fn record(app: &mut App, ui: &mut Ui, ctx: &Context) {
    let changed = dirty(app);
    let v = &mut app.macros;
    let mut save = false;
    ui.horizontal(|ui| {
        ui.label(theme::heading("Macro Record"));
        let Some(m) = &mut v.draft else { return };
        ui.label(theme::small(format!("{} events{}", m.actions.len(), if changed { ", not saved" } else { "" })));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled_ui(!v.recording, |ui| {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let size = vec2(76.0, 32.0);
                    save =
                        ui.add_enabled_ui(changed, |ui| theme::filled(ui, "Save", theme::CYAN, size)).inner.clicked();
                    let sel = v.selected.filter(|i| *i < m.actions.len());
                    if ui
                        .add_enabled_ui(sel.is_some(), |ui| theme::filled(ui, "Remove", theme::RED, size))
                        .inner
                        .clicked()
                        && let Some(i) = sel
                    {
                        m.actions.remove(i);
                        m.renumber();
                        v.selected = (!m.actions.is_empty()).then(|| i.min(m.actions.len() - 1));
                    }
                    if ui.add_enabled_ui(!m.actions.is_empty(), |ui| theme::plain(ui, "Clear", size)).inner.clicked() {
                        m.actions.clear();
                        v.selected = None;
                    }
                    if theme::filled(ui, "Text", theme::BLUE, size).clicked() {
                        v.text = Some(String::new());
                    }
                    for (label, title, step) in [("↓", "Move event later", 1isize), ("↑", "Move event earlier", -1)]
                    {
                        let to = sel.and_then(|i| i.checked_add_signed(step)).filter(|t| *t < m.actions.len());
                        let r = ui.add_enabled(to.is_some(), Button::new(label).min_size(vec2(34.0, 32.0)));
                        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
                        if r.on_hover_text(title).clicked()
                            && let (Some(i), Some(t)) = (sel, to)
                        {
                            m.actions.swap(i, t);
                            m.renumber();
                            v.selected = Some(t);
                        }
                    }
                });
            });
        });
    });
    ui.add_space(6.0);
    let Some(m) = &mut v.draft else { return };
    if m.actions.is_empty() {
        ui.label("No events yet. Record keys, insert events one by one, or turn a text into key presses.");
    }
    ScrollArea::vertical().auto_shrink(false).stick_to_bottom(v.recording).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (i, a) in m.actions.iter_mut().enumerate() {
                let on = v.selected == Some(i);
                let (mark, name) = match a.action {
                    DELAY => ("⏱", "Wait".to_string()),
                    PRESS => ("↓", keys::name(a.key)),
                    _ => ("↑", keys::name(a.key)),
                };
                Frame::new()
                    .fill(if on { theme::active() } else { theme::list() })
                    .corner_radius(5)
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        let color = if a.action == PRESS { theme::link() } else { theme::body() };
                        let label = RichText::new(format!("{mark} {name}")).color(color);
                        if ui.add(Button::new(label).frame(false)).clicked() {
                            v.selected = if on { None } else { Some(i) };
                        }
                        ui.add_enabled(!v.recording, DragValue::new(&mut a.delay).range(0..=MAX_DELAY).suffix(" ms"));
                    });
            }
        });
    });
    if save {
        store(app, ctx);
        app.inform(ctx, "Macro saved. Assign it to a key under Advanced Keys.");
    }
}

fn text_window(app: &mut App, ctx: &Context) {
    let Some(mut text) = app.macros.text.take() else { return };
    let (mut ok, mut cancel) = (false, false);
    let r = Modal::new(Id::unique("text"))
        .frame(Frame::new().fill(theme::surface()).corner_radius(8).inner_margin(20))
        .show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(theme::heading("Type a text as a macro"));
            ui.label(theme::small("Each character becomes a key press on a US keyboard layout."));
            ui.add(TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY).char_limit(200))
                .request_focus();
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ok = ui
                    .add_enabled_ui(!text.is_empty(), |ui| theme::filled(ui, "Insert", theme::BLUE, vec2(84.0, 32.0)))
                    .inner
                    .clicked();
                cancel = theme::plain(ui, "Cancel", vec2(84.0, 32.0)).clicked();
            });
        });
    if ok {
        let delay = if app.macros.timing == Timing::Fixed { app.macros.fixed_ms } else { DEFAULT_DELAY };
        let (steps, missing) = spell(&text, delay);
        if !steps.is_empty() {
            app.macros.insert(steps);
        }
        if !missing.is_empty() {
            app.error(ctx, format!("These characters have no key and were left out: {missing}"));
        }
    } else if !cancel && !r.should_close() {
        app.macros.text = Some(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn text_becomes_key_strokes() {
        for (c, k) in [
            ('a', (4, false)),
            ('Z', (29, true)),
            ('1', (30, false)),
            ('!', (30, true)),
            ('\n', (40, false)),
            (' ', (44, false)),
            ('_', (45, true)),
            ('\\', (49, false)),
            ('|', (49, true)),
            (';', (51, false)),
            ('"', (52, true)),
            ('~', (53, true)),
            ('?', (56, true)),
            ('/', (56, false)),
        ] {
            assert_eq!(typed(c), Some(k), "{c:?}");
        }
        let (a, missing) = spell("aBé", 10);
        let got: Vec<_> = a.iter().map(|a| (a.key, a.action)).collect();
        assert_eq!(got, [(4, 0), (4, 1), (225, 0), (5, 0), (5, 1), (225, 1)]);
        assert_eq!(missing, "é");
    }

    #[test]
    fn recording_times_strokes_and_releases_held_keys() {
        let mut v = View { draft: Some(Macro::new("t")), recording: true, ..Default::default() };
        let t = Instant::now();
        let ms = Duration::from_millis;
        v.stroke(4, false, t);
        v.stroke(4, false, t + ms(40));
        v.stroke(5, false, t + ms(100));
        v.stroke(4, true, t + ms(150));
        v.stroke(99, true, t + ms(160));
        v.stop();
        let got: Vec<_> = v.draft.unwrap().actions.iter().map(|a| (a.key, a.action, a.delay)).collect();
        assert_eq!(got, [(4, 0, 100), (5, 0, 50), (4, 1, 30), (5, 1, 30)]);
    }

    #[test]
    fn events_go_where_asked() {
        let mut v = View { draft: Some(Macro::new("t")), ..Default::default() };
        let a = |k| vec![Action { action: PRESS, delay: 1, key: k, index: 0 }];
        v.insert(a(1));
        v.insert(a(2));
        v.selected = Some(1);
        v.insert(a(3));
        assert_eq!(v.selected, Some(2), "the same event stays selected");
        v.before = false;
        v.insert(a(4));
        let keys: Vec<_> = v.draft.unwrap().actions.iter().map(|a| a.key).collect();
        assert_eq!(keys, [1, 3, 2, 4]);
    }
}
