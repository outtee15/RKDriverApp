pub mod advanced;
pub mod keys;
pub mod lighting;
pub mod macros;
pub mod performance;
pub mod settings;
pub mod snap;

use crate::app::App;
use crate::keys::{PALETTE, describe, palette_name};
use crate::theme;
use eframe::egui::{self, *};
use rk_protocol::State;

/// Left list, keyboard area and tool area, as on the web driver.
pub fn side_list(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    Panel::left("list")
        .exact_size(width)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(theme::list()))
        .show(ui, add);
}

pub fn profiles(app: &mut App, ui: &mut Ui, s: &State) {
    side_list(ui, 250.0, |ui| ui.add_enabled_ui(!app.perf.calibrating, |ui| app.profile_list(ui, s)).inner);
}

pub fn tools(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui)) {
    Panel::bottom("tools")
        .exact_size(height)
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().inner_margin(Margin { left: 14, right: 14, top: 0, bottom: 14 }))
        .show(ui, add);
}

/// Function picker: categories on the left, their keys on the right.
pub fn palette(ui: &mut Ui, category: &mut usize, categories: usize, dark: bool, chosen: Option<u16>) -> Option<u16> {
    let mut hit = None;
    *category = (*category).min(categories - 1);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(vec2(128.0, ui.available_height()), egui::Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, c) in PALETTE[..categories].iter().enumerate() {
                if theme::tab(ui, c.title, *category == i, dark).clicked() {
                    *category = i;
                }
            }
        });
        let fill = if dark { Color32::TRANSPARENT } else { theme::surface() };
        Frame::new().fill(fill).corner_radius(4).inner_margin(12).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ScrollArea::vertical().id_salt(("palette", *category)).auto_shrink(false).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(7.0, 7.0);
                    for code in PALETTE[*category].codes {
                        if palette_key(ui, *code, chosen == Some(*code)) {
                            hit = Some(*code);
                        }
                    }
                });
            });
        });
    });
    hit
}

fn palette_key(ui: &mut Ui, code: u16, selected: bool) -> bool {
    let text = palette_name(code);
    let wide = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(14.0), theme::body()).size().x + 14.0;
    let (rect, r) = ui.allocate_exact_size(vec2(wide.max(46.0), 40.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, describe(code)));
    let (fill, color) = match () {
        _ if selected => (theme::primary(), Color32::WHITE),
        _ if r.hovered() || r.has_focus() => (theme::active(), theme::link()),
        _ => (theme::list(), theme::body()),
    };
    ui.painter().rect_filled(rect, 4, fill);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.0), color);
    let clicked = r.clicked();
    r.on_hover_text(describe(code));
    clicked
}
