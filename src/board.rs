//! The on-screen keyboard.
use crate::layout::Layout;
use crate::{keys, theme};
use eframe::egui::*;
use rk_protocol::Key;

/// How one key is drawn.
#[derive(Default)]
pub struct Cap {
    pub text: String,
    pub text_color: Option<Color32>,
    pub fill: Option<Color32>,
    /// Light shining around the cap.
    pub glow: Option<Color32>,
    pub badge: Option<(&'static str, Color32)>,
    pub top_left: Option<String>,
    pub bottom_left: Option<String>,
    pub bottom_right: Option<String>,
    pub faded: bool,
    pub selected: bool,
    pub tip: Option<String>,
}

#[derive(Default)]
pub struct Reply {
    pub clicked: Option<(u8, Rect)>,
    pub secondary: Option<u8>,
    /// Keys touched by a selection rectangle, once it is released.
    pub boxed: Option<Vec<u8>>,
}

const CASE: f32 = 14.0;
const PLATE: f32 = 4.0;

pub fn height_for(layout: &Layout, width: f32) -> f32 {
    let unit = (width - 2.0 * (CASE + PLATE)) / layout.width;
    layout.height * unit * 0.98 + 2.0 * (CASE + PLATE)
}

/// Widest board that fits the space, up to the web driver's size.
pub fn fit_width(layout: &Layout, avail: Vec2) -> f32 {
    let mut w = avail.x.min(layout.width * 54.4 + 2.0 * (CASE + PLATE));
    while w > 200.0 && height_for(layout, w) > avail.y {
        w -= 4.0;
    }
    w
}

fn cap_colors(code: u8) -> (Color32, Color32, Color32) {
    let light = Color32::from_rgb(250, 247, 244);
    match code {
        40 | 41 | 44 | 79..=82 | 88 => (Color32::from_rgb(53, 59, 73), Color32::from_rgb(31, 35, 45), Color32::WHITE),
        62..=65 | 42 | 43 | 57 | 70..=78 | 83 | 101 | 1 | 224..=231 => {
            (Color32::from_rgb(117, 122, 160), Color32::from_rgb(76, 80, 115), Color32::WHITE)
        }
        _ => (light, Color32::from_rgb(184, 181, 178), Color32::BLACK),
    }
}

pub fn show(
    ui: &mut Ui,
    layout: &Layout,
    list: &[Key],
    width: f32,
    drag_select: bool,
    cap: impl Fn(&Key) -> Cap,
) -> Reply {
    let mut reply = Reply::default();
    let size = vec2(width, height_for(layout, width));
    let sense = if drag_select { Sense::drag() } else { Sense::hover() };
    let (rect, bg) = ui.allocate_exact_size(size, sense);
    let p = ui.painter().clone();
    p.rect(
        rect,
        8,
        theme::pick(Color32::from_rgb(222, 222, 222), Color32::from_rgb(66, 66, 76)),
        Stroke::new(2.0, theme::pick(Color32::from_rgb(150, 150, 152), Color32::from_rgb(96, 96, 110))),
        StrokeKind::Inside,
    );
    p.rect_filled(rect.shrink(CASE), 4, theme::pick(Color32::from_rgb(72, 72, 78), Color32::from_rgb(36, 36, 42)));
    let origin = rect.min + Vec2::splat(CASE + PLATE);
    let unit = vec2((width - 2.0 * (CASE + PLATE)) / layout.width, 0.0);
    let unit = vec2(unit.x, unit.x * 0.98);
    let scale = unit.x / 54.4;

    let drag_id = bg.id.with("from");
    let mut selection = None;
    if bg.drag_started()
        && let Some(at) = ui.input(|i| i.pointer.press_origin())
    {
        ui.data_mut(|d| d.insert_temp(drag_id, at));
    }
    if let (Some(from), Some(to)) = (ui.data(|d| d.get_temp::<Pos2>(drag_id)), ui.input(|i| i.pointer.latest_pos())) {
        selection = Some(Rect::from_two_pos(from, to));
    }

    let mut inside = vec![];
    for placed in &layout.keys {
        let Some(key) = list.get(placed.index) else { continue };
        let r =
            Rect::from_min_size(origin + vec2(placed.x, placed.y) * unit, vec2(placed.w, placed.h) * unit).shrink(1.0);
        let c = cap(key);
        let resp = ui.interact(r, bg.id.with(placed.index), Sense::click());
        let label = format!("Key {}", keys::describe(key.code as u16));
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, c.selected, &label));
        if resp.clicked() {
            reply.clicked = Some((key.code, r));
        }
        if resp.secondary_clicked() {
            reply.secondary = Some(key.code);
        }
        let boxed = selection.is_some_and(|s| s.intersects(r));
        if boxed {
            inside.push(key.code);
        }

        let (mut top, mut base, mut ink) = cap_colors(key.code);
        if let Some(f) = c.fill {
            (top, ink) = (f, Color32::WHITE);
        }
        if c.selected || boxed {
            (top, ink) = (theme::primary(), Color32::WHITE);
            base = Color32::from_rgb(45, 42, 120);
        } else if resp.hovered() {
            top = top.lerp_to_gamma(theme::primary(), 0.75);
            ink = Color32::WHITE;
        }
        if let Some(t) = c.text_color {
            ink = t;
        }
        if c.faded {
            ink = ink.gamma_multiply(0.45);
        }
        if let Some(g) = c.glow {
            p.rect_filled(r.expand(1.0), 5, g);
            p.rect_filled(r.shrink(2.0), 5, base);
        } else {
            p.rect_filled(r, 5, base);
        }
        let face = Rect::from_min_max(r.min + vec2(5.0, 3.0) * scale.max(0.6), r.max - vec2(5.0, 9.0) * scale.max(0.6));
        p.rect_filled(face, 4, top);
        if resp.has_focus() {
            p.rect_stroke(r, 5, Stroke::new(2.0, theme::ORANGE), StrokeKind::Inside);
        }
        theme::fit_text(&p, face.shrink(1.5), &c.text, (12.5 * scale).max(9.0), ink);

        let tiny = FontId::proportional((10.0 * scale).max(8.0));
        let corner = |t: &Option<String>, at: Pos2, a: Align2, color: Color32| {
            if let Some(t) = t {
                let g = p.layout_no_wrap(t.clone(), tiny.clone(), color);
                let b = a.anchor_size(at, g.size());
                p.rect_filled(b.expand2(vec2(1.5, -1.0)), 2, Color32::from_white_alpha(225));
                p.galley(b.min, g, color);
            }
        };
        corner(&c.top_left, r.min + vec2(2.0, 0.0), Align2::LEFT_TOP, theme::GREEN_VALUE);
        corner(&c.bottom_left, r.left_bottom() + vec2(1.5, 0.0), Align2::LEFT_BOTTOM, theme::BLUE_VALUE);
        corner(&c.bottom_right, r.max - vec2(1.5, 0.0), Align2::RIGHT_BOTTOM, theme::ORANGE_VALUE);
        if let Some((t, color)) = c.badge {
            let g = p.layout_no_wrap(t.into(), tiny.clone(), Color32::WHITE);
            let b = Rect::from_min_size(r.min + vec2(2.0, 1.0), g.size() + vec2(5.0, 1.0));
            p.rect_filled(b, 4, color);
            p.galley(b.min + vec2(2.5, 0.5), g, Color32::WHITE);
        }
        if let Some(t) = c.tip {
            resp.on_hover_text(t);
        }
    }

    if let Some(s) = selection {
        p.rect(s, 0, theme::primary().gamma_multiply(0.12), Stroke::new(1.0, theme::ink()), StrokeKind::Middle);
        if !ui.input(|i| i.pointer.any_down()) {
            ui.data_mut(|d| d.remove_temp::<Pos2>(drag_id));
            reply.boxed = Some(inside);
        }
    }
    reply
}
