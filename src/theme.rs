//! Colours, fonts and small widgets shared by all pages, matched to the web driver.
use eframe::egui::ecolor::Hsva;
use eframe::egui::{self, *};
use std::cell::Cell;
use std::sync::Arc;

thread_local! {
    static NIGHT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the dark palette is in use on this thread.
pub fn night() -> bool {
    NIGHT.get()
}

/// Picks the palette for the coming frame.
pub fn follow(ctx: &Context) {
    NIGHT.set(ctx.theme() == Theme::Dark);
}

pub fn pick(light: Color32, dark: Color32) -> Color32 {
    if night() { dark } else { light }
}

macro_rules! palette {
    ($($name:ident: $light:expr, $dark:expr;)*) => {
        $(pub fn $name() -> Color32 {
            let ([r, g, b], [nr, ng, nb]): ([u8; 3], [u8; 3]) = ($light, $dark);
            pick(Color32::from_rgb(r, g, b), Color32::from_rgb(nr, ng, nb))
        })*
    };
}

// The light colours are the web driver's; it has no dark ones.
palette! {
    header: [253, 253, 253], [30, 30, 39];
    page: [239, 240, 247], [21, 21, 28];
    surface: [255, 255, 255], [34, 34, 44];
    list: [231, 234, 243], [46, 47, 60];
    list_head: [247, 247, 253], [38, 38, 49];
    panel: [248, 248, 254], [30, 30, 39];
    lavender: [239, 239, 251], [47, 47, 62];
    active: [200, 198, 255], [66, 62, 122];
    hover: [226, 225, 250], [60, 59, 82];
    edge: [214, 214, 232], [68, 68, 88];
    primary: [71, 67, 167], [108, 102, 218];
    link: [71, 67, 167], [178, 174, 255];
    body: [92, 92, 105], [204, 204, 216];
    ink: [7, 7, 42], [242, 242, 250];
    slate: [37, 37, 61], [80, 80, 112];
    groove: [220, 220, 224], [72, 72, 88];
    icon: [180, 181, 200], [124, 125, 150];
    popup: [106, 106, 119], [58, 58, 74];
}

pub const ORANGE: Color32 = Color32::from_rgb(255, 120, 73);
pub const ACCENT: Color32 = Color32::from_rgb(252, 93, 65);
pub const RED: Color32 = Color32::from_rgb(207, 58, 102);
pub const BLUE: Color32 = Color32::from_rgb(26, 127, 224);
pub const CYAN: Color32 = Color32::from_rgb(19, 253, 213);
pub const GREEN_VALUE: Color32 = Color32::from_rgb(0, 158, 0);
pub const BLUE_VALUE: Color32 = Color32::from_rgb(0, 125, 224);
pub const ORANGE_VALUE: Color32 = Color32::from_rgb(255, 115, 0);

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let dir =
        std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or("C:\\Windows".into()).join("Fonts");
    let mut chain = fonts.families[&FontFamily::Proportional].clone();
    let mut heavy = chain.clone();
    // Windows' own fonts, read at run time; the built-in ones remain as fallback.
    for (file, name, first_in) in [
        ("seguisym.ttf", "symbols", [true, true]),
        ("segoeui.ttf", "text", [true, false]),
        ("seguisb.ttf", "heavy", [false, true]),
    ] {
        let Ok(bytes) = std::fs::read(dir.join(file)) else { continue };
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        for (list, wanted) in [&mut chain, &mut heavy].into_iter().zip(first_in) {
            if wanted {
                list.insert(0, name.into());
            }
        }
    }
    fonts.families.insert(FontFamily::Proportional, chain);
    fonts.families.insert(bold(), heavy);
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Light);
    for theme in [Theme::Light, Theme::Dark] {
        NIGHT.set(theme == Theme::Dark);
        ctx.style_mut_of(theme, style);
    }
    follow(ctx);
}

fn style(s: &mut Style) {
    s.visuals = if night() { Visuals::dark() } else { Visuals::light() };
    s.text_styles = [
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Body, FontId::proportional(15.0)),
        (TextStyle::Button, FontId::proportional(15.0)),
        (TextStyle::Heading, FontId::new(17.0, bold())),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();
    s.spacing.item_spacing = vec2(8.0, 6.0);
    s.spacing.button_padding = vec2(12.0, 5.0);
    s.spacing.interact_size.y = 28.0;
    s.interaction.selectable_labels = false;
    s.interaction.tooltip_delay = 0.35;
    let v = &mut s.visuals;
    v.override_text_color = Some(body());
    v.panel_fill = page();
    v.window_fill = surface();
    v.extreme_bg_color = lavender();
    v.selection.bg_fill = primary();
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = link();
    v.window_stroke = Stroke::NONE;
    v.popup_shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(40) };
    v.window_shadow = v.popup_shadow;
    let edge = Stroke::new(1.0, edge());
    for (w, fill) in [
        (&mut v.widgets.inactive, lavender()),
        (&mut v.widgets.hovered, hover()),
        (&mut v.widgets.active, active()),
        (&mut v.widgets.open, hover()),
    ] {
        w.weak_bg_fill = fill;
        w.bg_fill = fill;
        w.bg_stroke = edge;
        w.fg_stroke = Stroke::new(1.0, body());
        w.corner_radius = CornerRadius::same(4);
        w.expansion = 0.0;
    }
}

pub fn heading(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(16.0, bold()))
}

pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.5)
}

fn contrast(fill: Color32) -> Color32 {
    let l = 0.3 * fill.r() as f32 + 0.59 * fill.g() as f32 + 0.11 * fill.b() as f32;
    if l > 165.0 { Color32::from_rgb(7, 7, 42) } else { Color32::WHITE }
}

pub fn filled(ui: &mut Ui, text: &str, fill: Color32, size: Vec2) -> Response {
    let r =
        ui.add(Button::new(RichText::new(text).color(contrast(fill))).fill(fill).stroke(Stroke::NONE).min_size(size));
    focus_ring(ui, &r);
    r
}

pub fn plain(ui: &mut Ui, text: &str, size: Vec2) -> Response {
    let r = ui.add(Button::new(text).min_size(size));
    focus_ring(ui, &r);
    r
}

fn focus_ring(ui: &Ui, r: &Response) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), 5, Stroke::new(1.5, primary()), StrokeKind::Outside);
    }
}

/// Entry of the lists on the left: profiles, macros and lights.
pub fn list_item(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, text));
    let p = ui.painter();
    let row = rect.shrink2(vec2(0.0, 1.0));
    let color = if selected { link() } else { body() };
    if selected {
        p.rect_filled(row, CornerRadius { ne: 8, se: 8, ..CornerRadius::ZERO }, active());
        p.rect_filled(row.with_max_x(row.left() + 8.0), 0, primary());
    } else if r.hovered() || r.has_focus() {
        p.rect_filled(row, CornerRadius { ne: 8, se: 8, ..CornerRadius::ZERO }, hover());
    }
    let c = pos2(rect.left() + 56.0, rect.center().y);
    p.circle_stroke(c, 7.5, Stroke::new(1.5, primary()));
    p.circle_filled(c, 3.0, primary());
    let galley = p.layout(text.into(), FontId::proportional(16.0), color, rect.width() - 84.0);
    p.galley(pos2(rect.left() + 78.0, rect.center().y - galley.size().y / 2.0), galley, color);
    r
}

/// Title strip above a left-hand list.
pub fn list_title(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, list_head());
    ui.painter().text(
        rect.left_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        text,
        FontId::new(17.0, bold()),
        body(),
    );
    ui.add_space(-2.0);
}

/// Vertical tab, as beside the function palette.
pub fn tab(ui: &mut Ui, text: &str, selected: bool, dark: bool) -> Response {
    let galley = ui.painter().layout(text.into(), FontId::proportional(15.0), body(), ui.available_width() - 12.0);
    let size = vec2(ui.available_width(), galley.size().y + 12.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, text));
    let (fill, color) = match (selected, dark) {
        (true, true) => (slate(), Color32::WHITE),
        (true, false) => (surface(), body()),
        (false, true) => (list(), body()),
        (false, false) if r.hovered() => (pick(Color32::from_white_alpha(120), Color32::from_white_alpha(14)), body()),
        _ => (Color32::TRANSPARENT, body()),
    };
    ui.painter().rect_filled(rect, 4, fill);
    if r.has_focus() {
        ui.painter().rect_stroke(rect, 4, Stroke::new(1.5, primary()), StrokeKind::Inside);
    }
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, color);
    r
}

pub fn radio(ui: &mut Ui, on: bool, text: impl Into<String>) -> Response {
    let text = text.into();
    let galley = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(15.0), body());
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 26.0, 28.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, &text));
    let p = ui.painter();
    let c = pos2(rect.left() + 10.0, rect.center().y);
    if on {
        p.circle_filled(c, 7.5, primary());
        p.circle_filled(c, 3.0, Color32::WHITE);
    } else {
        p.circle(c, 7.0, surface(), Stroke::new(1.2, if r.hovered() { primary() } else { icon() }));
    }
    focus_ring(ui, &r);
    p.galley(pos2(rect.left() + 23.0, rect.center().y - galley.size().y / 2.0), galley, body());
    r
}

pub fn radio_value<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, text: impl Into<String>) {
    if radio(ui, *current == value, text).clicked() {
        *current = value;
    }
}

pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(48.0, 24.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, label));
    let t = ui.ctx().animate_bool_responsive(r.id, *on);
    let p = ui.painter();
    p.rect_filled(rect, 12, groove().lerp_to_gamma(primary(), t));
    p.circle_filled(
        pos2(egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t), rect.center().y),
        9.5,
        Color32::WHITE,
    );
    focus_ring(ui, &r);
    r
}

/// Bar slider with the web driver's look: filled bar, block handle, grey rail.
pub fn slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    width: f32,
    label: &str,
) -> Response {
    colored_slider(ui, value, range, step, width, label, primary())
}

pub fn colored_slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    width: f32,
    label: &str,
    color: Color32,
) -> Response {
    let (lo, hi) = (*range.start(), *range.end());
    let (rect, mut r) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click_and_drag());
    let rail = rect.shrink2(vec2(6.0, 0.0));
    let mut new = *value;
    if let Some(at) = r.interact_pointer_pos() {
        new = remap_clamp(at.x as f64, rail.left() as f64..=rail.right() as f64, lo..=hi);
        if r.clicked() || r.drag_started() {
            r.request_focus();
        }
    }
    if r.has_focus() {
        ui.memory_mut(|m| {
            let arrows = EventFilter { horizontal_arrows: true, ..Default::default() };
            m.set_focus_lock_filter(r.id, arrows);
        });
        let (left, right) = ui.input(|i| (i.num_presses(Key::ArrowLeft), i.num_presses(Key::ArrowRight)));
        new += (right as f64 - left as f64) * step;
    }
    new = (lo + ((new - lo) / step).round() * step).clamp(lo, hi);
    // A value between two steps is only replaced when the user moves the handle.
    if (new - *value).abs() > step * 0.51 || (r.interact_pointer_pos().is_some() && (new - *value).abs() > 1e-9) {
        *value = new;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value, label));
    let p = ui.painter();
    let fade = if ui.is_enabled() { 1.0 } else { 0.45 };
    let x = remap_clamp(*value, lo..=hi, rail.left() as f64..=rail.right() as f64) as f32;
    let bar = Rect::from_center_size(rail.center(), vec2(rail.width(), 8.0));
    p.rect_filled(bar, 2, groove());
    p.rect_filled(bar.with_max_x(x), 2, color.gamma_multiply(fade));
    let handle = Rect::from_center_size(pos2(x, rail.center().y), vec2(13.0, 22.0));
    let edge = if r.hovered() || r.dragged() || r.has_focus() { active() } else { edge() };
    p.rect_filled(handle, 2, edge);
    p.rect_filled(handle.shrink(2.0), 1, color.gamma_multiply(fade));
    r
}

/// `[ - | 2.00 | + ]`
pub fn stepper(ui: &mut Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64, label: &str) -> bool {
    let before = *value;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let decimals = if step < 0.1 {
            2
        } else if step < 1.0 {
            1
        } else {
            0
        };
        let snap = |v: f64| ((v / step).round() * step).clamp(*range.start(), *range.end());
        let minus = ui.add(Button::new("−").min_size(vec2(32.0, 30.0)).corner_radius(CornerRadius {
            nw: 4,
            sw: 4,
            ..CornerRadius::ZERO
        }));
        minus.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Decrease {label}")));
        if minus.clicked() {
            *value = snap(*value - step);
        }
        let mut typed = *value;
        let field = ui.add_sized(
            vec2(68.0, 30.0),
            DragValue::new(&mut typed)
                .range(range.clone())
                .speed(step)
                .fixed_decimals(decimals)
                .update_while_editing(false),
        );
        if field.changed() {
            *value = snap(typed);
        }
        let plus = ui.add(Button::new("+").min_size(vec2(32.0, 30.0)).corner_radius(CornerRadius {
            ne: 4,
            se: 4,
            ..CornerRadius::ZERO
        }));
        plus.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Increase {label}")));
        if plus.clicked() {
            *value = snap(*value + step);
        }
    });
    (*value - before).abs() > 1e-9
}

pub fn card(fill: Color32) -> Frame {
    Frame::new().fill(fill).corner_radius(8).inner_margin(Margin::same(12))
}

/// Small legend box used for keys in lists and editors.
pub fn key_chip(
    ui: &mut Ui,
    text: &str,
    size: f32,
    fill: Color32,
    stroke: Stroke,
    label: &str,
    selected: bool,
) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    let p = ui.painter();
    p.rect(rect, 6, fill, stroke, StrokeKind::Inside);
    if r.has_focus() {
        p.rect_stroke(rect.expand(1.0), 6, Stroke::new(1.5, primary()), StrokeKind::Outside);
    }
    fit_text(p, rect.shrink(3.0), text, 13.0, body());
    r
}

/// Centres text in a box, wrapping and shrinking it until it fits.
pub fn fit_text(p: &Painter, rect: Rect, text: &str, mut size: f32, color: Color32) {
    if text.is_empty() {
        return;
    }
    loop {
        let mut job = text::LayoutJob::simple(text.into(), FontId::proportional(size), color, rect.width());
        job.halign = Align::Center;
        job.wrap.break_anywhere = false;
        let g = p.layout_job(job);
        let fits = g.size().x <= rect.width() + 0.5 && g.size().y <= rect.height() + 1.0;
        if fits || size <= 6.5 {
            p.galley(pos2(rect.center().x, rect.center().y - g.size().y / 2.0), g, color);
            return;
        }
        size -= 0.5;
    }
}

/// Upright hue bar beside a saturation/brightness square. Returns the drag state.
pub fn color_field(ui: &mut Ui, c: &mut [u8; 3], id: &str) -> Response {
    // Hue is lost on greys, so it is remembered between frames.
    let key = ui.scope_id().with(id);
    let kept = ui.data(|d| d.get_temp::<(Hsva, [u8; 3])>(key));
    let mut h = kept.filter(|k| k.1 == *c).map_or_else(|| Hsva::from_srgb(*c), |k| k.0);
    let r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (bar, hue) = ui.allocate_exact_size(vec2(16.0, 104.0), Sense::click_and_drag());
        let (field, sv) = ui.allocate_exact_size(vec2(178.0, 104.0), Sense::click_and_drag());
        hue.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "Hue"));
        sv.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "Saturation and brightness"));
        if let Some(at) = hue.interact_pointer_pos() {
            h.h = remap_clamp(at.y, bar.y_range(), 0.0..=0.999);
        }
        if let Some(at) = sv.interact_pointer_pos() {
            h.s = remap_clamp(at.x, field.x_range(), 0.0..=1.0);
            h.v = remap_clamp(at.y, field.y_range(), 1.0..=0.0);
        }
        if hue.interact_pointer_pos().is_some() || sv.interact_pointer_pos().is_some() {
            *c = h.to_srgb();
        }
        let mut mesh = Mesh::default();
        let mut quad = |r: Rect, corners: [Color32; 4]| {
            let i = mesh.vertices.len() as u32;
            for (p, c) in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().zip(corners) {
                mesh.colored_vertex(p, c);
            }
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        };
        let pure = |x: f32| Color32::from(Hsva::new(x, 1.0, 1.0, 1.0));
        for i in 0..24 {
            let (a, b) = (i as f32 / 24.0, (i + 1) as f32 / 24.0);
            let y = |t: f32| bar.top() + bar.height() * t;
            quad(Rect::from_x_y_ranges(bar.x_range(), y(a)..=y(b)), [pure(a), pure(a), pure(b), pure(b)]);
        }
        const N: usize = 16;
        for i in 0..N {
            for j in 0..N {
                let (x0, x1) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
                let (y0, y1) = (j as f32 / N as f32, (j + 1) as f32 / N as f32);
                let at = |x: f32, y: f32| Color32::from(Hsva::new(h.h, x, 1.0 - y, 1.0));
                let cell = Rect::from_min_max(field.lerp_inside(vec2(x0, y0)), field.lerp_inside(vec2(x1, y1)));
                quad(cell, [at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)]);
            }
        }
        let p = ui.painter();
        p.add(mesh);
        let y = bar.top() + bar.height() * h.h;
        p.rect(
            Rect::from_center_size(pos2(bar.center().x, y), vec2(20.0, 6.0)),
            2,
            pure(h.h),
            Stroke::new(1.5, Color32::WHITE),
            StrokeKind::Outside,
        );
        let dot = field.lerp_inside(vec2(h.s, 1.0 - h.v));
        p.circle(dot, 5.0, Color32::from(h), Stroke::new(2.0, Color32::WHITE));
        p.circle_stroke(dot, 6.5, Stroke::new(1.0, Color32::from_black_alpha(120)));
        hue | sv
    });
    ui.data_mut(|d| d.insert_temp(key, (h, *c)));
    r.inner
}
