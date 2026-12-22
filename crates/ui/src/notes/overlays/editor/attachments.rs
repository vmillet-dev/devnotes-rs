//! The note's files (the reference's `attachment-strip`): each with its name and size, what can
//! be done with it, and under them the one image shown. The first click on a cross arms it, and
//! the first on the name of a file that may run asks.

use crate::theme::tokens::{font, gap, radius};
use egui::{CornerRadius, Rect, RichText, Sense, Stroke, Ui, Vec2};
use engine::attachments::model::Attachment;
use i18n::{Language, keys};

use crate::action::Actions;
use crate::notes::Editing;
use crate::state::AppState;
use crate::state::attachments::{Asked, is_shown};
use crate::theme::icons::Icon;
use crate::theme::palette;
use crate::widgets::{self, Button, IconButton, Kind};

const BYTES_PER_KB: u32 = 1024;
/// The file size the core accepts, in the hint's words.
const MAX_MEGABYTES: u32 = 10;
const NAME_WIDTH: f32 = 220.0;
/// Height-bounded: a full-size screenshot would push the editor off screen.
const PREVIEW_HEIGHT: f32 = 220.0;

/// What a first click asked about a file, by its id, and a second one answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Asking {
    Removal(String),
    Opening(String),
}

fn ask(actions: &mut Actions, asked: Asked) {
    actions.push(super::editor(Editing::Attachment(asked)));
}

/// `titled`: the band says what it is; the details column names it above instead.
pub(super) fn show(
    ui: &mut Ui,
    state: &AppState,
    (asking, titled): (&mut Option<Asking>, bool),
    actions: &mut Actions,
) {
    let language = state.language;
    let p = palette(ui.ctx());
    let attachments = &state.attachments;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap::SNUG);
        if titled {
            let title = i18n::translate(language, keys::attachments::TITLE, &[]);
            ui.label(RichText::new(title).size(font::META).color(p.text_2));
        }
        for attachment in attachments.list() {
            item(ui, state, attachment, asking, actions);
        }
        if attachments.list().is_empty() {
            let hint =
                i18n::translate(language, keys::attachments::DROP_HINT, &[("limit", MAX_MEGABYTES.into())]);
            let response = ui.label(RichText::new(hint).size(font::META).color(p.text_2));
            widgets::address(ui, &response, "attachment-empty");
        }
        let key = if attachments.is_busy() { keys::attachments::ADDING } else { keys::attachments::ADD };
        let words = i18n::translate(language, key, &[]);
        let add = Button::new(&words, "attachment-add").enabled(!attachments.is_busy());
        if add.kind(Kind::Outline).show(ui).clicked() {
            ask(actions, Asked::Pick);
        }
    });
    opening(ui, state, asking, actions);
    preview(ui, state, actions);
}

/// The question under the strip: the system runs a program without one, the copy being its own.
fn opening(ui: &mut Ui, state: &AppState, asking: &mut Option<Asking>, actions: &mut Actions) {
    let Some(Asking::Opening(id)) = asking.clone() else {
        return;
    };
    let Some(attachment) = state.attachments.list().iter().find(|file| file.id == id) else {
        return;
    };
    let tr = |key| i18n::translate(state.language, key, &[("name", attachment.file_name.as_str().into())]);
    ui.add_space(gap::SNUG);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap::SNUG);
        let words = RichText::new(tr(keys::attachments::MAY_RUN)).size(font::META);
        let said = ui.label(words.color(palette(ui.ctx()).text_1));
        widgets::address(ui, &said, "attachment-may-run");
        let (open, cancel) = (tr(keys::attachments::OPEN_ANYWAY), tr(keys::attachments::KEEP_CLOSED));
        let open = Button::new(&open, "attachment-open-anyway").kind(Kind::Destructive);
        if open.show(ui).clicked() {
            *asking = None;
            ask(actions, Asked::Open(id));
        }
        if Button::new(&cancel, "attachment-keep-closed").show(ui).clicked() {
            *asking = None;
        }
    });
}

fn item(
    ui: &mut Ui,
    state: &AppState,
    attachment: &Attachment,
    asking: &mut Option<Asking>,
    actions: &mut Actions,
) {
    let language = state.language;
    let p = palette(ui.ctx());
    let name = attachment.file_name.as_str();
    let tr = |key| i18n::translate(language, key, &[("name", name.into())]);
    let id = &attachment.id;
    let shown = state.attachments.preview_id() == Some(id.as_str());
    let edge = if shown { p.amber_edge } else { p.line };
    let buttons = if is_shown(attachment) { 3.0 } else { 2.0 };
    let around = 2.0 * gap::SNUG + buttons * (gap::TIGHT + widgets::MIN_TARGET);
    let width = name_width(ui, state, attachment) + around;
    widgets::kept_together(ui, width, |ui| {
        let frame = egui::Frame::new()
            .fill(p.bg_2)
            .stroke(Stroke::new(1.0, edge))
            .corner_radius(CornerRadius::same(radius::PANEL))
            .inner_margin(gap::margin(gap::SNUG, gap::HAIRLINE));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap::TIGHT;
                if name_button(ui, state, attachment).clicked() {
                    if attachment.may_run() {
                        *asking = Some(Asking::Opening(id.clone()));
                    } else {
                        ask(actions, Asked::Open(id.clone()));
                    }
                }
                if is_shown(attachment) {
                    let words = tr(keys::attachments::OPEN_PREVIEW);
                    if IconButton::new(Icon::Eye, &words, "attachment-preview")
                        .pressed(shown)
                        .show(ui)
                        .clicked()
                    {
                        ask(actions, Asked::TogglePreview(id.clone()));
                    }
                }
                let words = tr(keys::attachments::SAVE);
                if IconButton::new(Icon::ArrowDown, &words, "attachment-save").show(ui).clicked() {
                    ask(actions, Asked::Save(id.clone()));
                }
                let removal = Some(Asking::Removal(id.clone()));
                let armed = *asking == removal;
                let words = tr(keys::attachments::REMOVE);
                if IconButton::new(Icon::X, &words, "attachment-remove")
                    .pressed(armed)
                    .show(ui)
                    .clicked()
                {
                    if armed {
                        *asking = None;
                        ask(actions, Asked::Remove(id.clone()));
                    } else {
                        *asking = removal;
                    }
                }
            });
        });
    });
}

/// Rounded up: « 0 KB » for a file is wrong.
fn name_and_size(language: Language, attachment: &Attachment) -> String {
    let size = attachment.byte_size.div_ceil(BYTES_PER_KB).max(1);
    let size = i18n::translate(language, keys::attachments::SIZE, &[("size", size.into())]);
    format!("{} · {size}", attachment.file_name)
}

fn name_width(ui: &Ui, state: &AppState, attachment: &Attachment) -> f32 {
    let words = name_and_size(state.language, attachment);
    let (family, ink) = (egui::FontFamily::Proportional, palette(ui.ctx()).text_1);
    let galley = widgets::text(ui, &words, font::META, 400.0, family, ink);
    galley.size().x.min(NAME_WIDTH)
}

/// Open with the default application.
fn name_button(ui: &mut Ui, state: &AppState, attachment: &Attachment) -> egui::Response {
    let language = state.language;
    let p = palette(ui.ctx());
    let words = name_and_size(language, attachment);
    ui.scope(|ui| {
        ui.set_max_width(NAME_WIDTH);
        let response = ui.add(
            egui::Label::new(RichText::new(words).size(font::META).color(p.text_1))
                .truncate()
                .sense(Sense::click()),
        );
        let label = i18n::translate(
            language,
            keys::attachments::OPEN,
            &[("name", attachment.file_name.as_str().into())],
        );
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(label));
        widgets::address(ui, &response, "attachment-open");
        response
    })
    .inner
}

fn preview(ui: &mut Ui, state: &AppState, actions: &mut Actions) {
    let attachments = &state.attachments;
    let Some(id) = attachments.preview_id() else {
        return;
    };
    let Some(attachment) = attachments.list().iter().find(|file| file.id == id) else {
        return;
    };
    let language = state.language;
    ui.add_space(gap::SNUG);
    if let Some(texture) = attachments.preview_image() {
        let size = fitted(texture.size_vec2(), ui.available_width(), PREVIEW_HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        paint(ui, rect, texture.id());
        let label = zoom_label(language, &attachment.file_name);
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(label));
        widgets::address(ui, &response, "attachment-zoom");
        if response.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
            ask(actions, Asked::Zoom(true));
        }
    }
    let close = i18n::translate(language, keys::attachments::CLOSE_PREVIEW, &[]);
    if Button::new(&close, "attachment-preview-close")
        .kind(Kind::Quiet)
        .show(ui)
        .clicked()
    {
        ask(actions, Asked::TogglePreview(id.to_owned()));
    }
}

fn zoom_label(language: Language, name: &str) -> String {
    i18n::translate(language, keys::attachments::ZOOM, &[("name", name.into())])
}

pub(in crate::notes::overlays) fn paint(ui: &Ui, rect: Rect, texture: egui::TextureId) {
    egui::Image::new((texture, rect.size())).corner_radius(6).paint_at(ui, rect);
}

/// As big as it is, or as fits: never enlarged.
pub(in crate::notes::overlays) fn fitted(size: Vec2, width: f32, height: f32) -> Vec2 {
    size * (width / size.x).min(height / size.y).min(1.0)
}

#[cfg(test)]
mod tests;
