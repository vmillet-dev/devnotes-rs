//! One result of a tool: its name, the value itself and its copy button.

use crate::theme::tokens::{font, gap, radius};
use egui::{CornerRadius, Response, Role, Stroke, Ui, Vec2, WidgetInfo};
use i18n::Language;

use super::CopyValue;
use super::result_row::{value_galley, value_label};
use crate::theme::palette;
use crate::widgets::address;

/// Held to a height: a long value scrolls in its own block, not the page past the others.
const MAX_HEIGHT: f32 = 10.0 * 12.0 * 1.55;

#[derive(Clone, Copy)]
pub struct OutputRow<'a> {
    name: &'a str,
    value: &'a str,
}

impl<'a> OutputRow<'a> {
    pub fn new(name: &'a str, value: &'a str) -> Self {
        Self { name, value }
    }

    pub fn show(self, ui: &mut Ui, language: Language) -> Response {
        let p = palette(ui.ctx());
        let shown = egui::Frame::new()
            .fill(p.bg_1)
            .stroke(Stroke::new(1.0, p.line_soft))
            .corner_radius(CornerRadius::same(radius::CARD))
            .inner_margin(gap::margin(gap::BLOCKS, gap::GROUPS))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap::SNUG;
                ui.set_width(ui.available_width());
                super::paragraph(ui, self.name, (font::BODY, 600.0), p.text_0);
                self.line(ui, language);
            });
        let response = shown.response;
        response.widget_info(|| WidgetInfo::labeled(Role::Row, true, self.name));
        address(ui, &response, "output-row");
        response
    }

    fn line(self, ui: &mut Ui, language: Language) {
        let width = ui.available_width();
        let copy = CopyValue::new(self.value, self.name, language);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap::INSET;
            let room = width - 96.0;
            let galley = value_galley(ui, self.value, room);
            let height = galley.size().y.min(MAX_HEIGHT);
            ui.allocate_ui(Vec2::new(room, height), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.name)
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.set_width(room);
                        value_label(ui, galley);
                    });
            });
            copy.show(ui);
        });
    }
}
