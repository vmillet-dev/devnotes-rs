//! An image of a Note picked, in the caret's place: a drawing or an attached image is resized by
//! its corners, by the sizes under it or by `Alt` and an arrow, and given words under them; the
//! keys of the text go past it or take it away. An image attached for the text arrives here.

use crate::theme::tokens::gap;
use egui::{CornerRadius, CursorIcon, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use i18n::{Language, keys};
use richtext::picture::{self, Beside};
use richtext::{Block, Document, Position, Selection, edit, tree};

use super::{RichEditor, Step};
use crate::theme::palette;
use crate::widgets::rich::LaidImage;
use crate::widgets::{self, Segmented, TextField};

const HANDLE: f32 = 8.0;

impl RichEditor {
    /// The caret goes to the text past the image: what is typed goes there.
    pub(super) fn pick(&mut self, image: Vec<usize>) {
        let past = |forward| match picture::beside(&self.document, &image, forward) {
            Some(Beside::Leaf(position)) => Some(position),
            _ => None,
        };
        let place = past(true).or_else(|| past(false)).unwrap_or_else(|| {
            let start = Position { path: image.clone(), offset: 0 };
            tree::clamp(&self.document, &start)
        });
        self.selection = Selection::caret(place);
        self.goal_x = None;
        self.picked = Some(image);
    }

    /// An image attached for the text, at the caret, picked: one step of the history.
    pub(super) fn put_attached(&mut self, id: &str) {
        let block = picture::attached(id);
        let Block::Image { src, .. } = &block else { return };
        let src = src.clone();
        let pasted = Document { blocks: vec![block] };
        self.change(Step::Other, |document, selection| edit::insert_document(document, selection, pasted));
        if let Some(image) = picture::find(&self.document, &src) {
            self.pick(image);
        }
        self.refocus = true;
    }

    fn set_width(&mut self, image: Vec<usize>, width: Option<u8>) {
        if picture::width(&self.document, &image) == width {
            return;
        }
        self.record(Step::Sizing);
        picture::set_width(&mut self.document, &image, width);
        self.reveal = false;
        self.picked = Some(image);
    }

    fn describe(&mut self, image: Vec<usize>, alt: &str) {
        if picture::alt(&self.document, &image) == Some(alt) {
            return;
        }
        self.record(Step::Describing);
        picture::set_alt(&mut self.document, &image, alt);
        self.reveal = false;
        self.picked = Some(image);
    }

    /// The width the image is drawn at, in percent of the text's.
    fn shown_width(&self, image: &[usize]) -> Option<u8> {
        let laid = self.images.iter().find(|laid| laid.path == image)?;
        let whole = laid.whole?;
        picture::width(&self.document, image)
            .or_else(|| Some(picture::width_near(laid.rect.width() / whole * 100.0)))
    }
}

/// `None` when the key is the text's; `true` when it was a shortcut.
pub(super) fn key_pressed(view: &mut RichEditor, key: Key, modifiers: Modifiers) -> Option<bool> {
    let image = view.picked.clone()?;
    let sideways = matches!(key, Key::ArrowLeft | Key::ArrowRight);
    if sideways && modifiers == Modifiers::ALT {
        if let Some(width) = view.shown_width(&image) {
            let beside = picture::width_beside(width, key == Key::ArrowRight);
            view.set_width(image, Some(beside));
        }
        return Some(true);
    }
    match key {
        Key::Backspace | Key::Delete => {
            view.record(Step::Other);
            view.selection = picture::remove(&mut view.document, &image);
        }
        Key::ArrowLeft | Key::ArrowUp => view.step_past(image, false, false),
        Key::ArrowRight | Key::ArrowDown => view.step_past(image, true, false),
        _ => return None,
    }
    Some(false)
}

/// Over the image picked: its outline, and once drawn the corners to drag and the sizes.
pub(super) fn controls(ui: &mut Ui, view: &mut RichEditor, images: &[LaidImage], language: Language) {
    let Some(laid) = images.iter().find(|laid| Some(&laid.path) == view.picked.as_ref()) else {
        return;
    };
    let p = palette(ui.ctx());
    ui.painter().rect_stroke(
        laid.rect,
        CornerRadius::ZERO,
        Stroke::new(1.5, p.amber_edge),
        StrokeKind::Outside,
    );
    let Some(whole) = laid.whole else { return };
    sizes(ui, view, laid, language);
    let label = i18n::translate(language, keys::drawing::EMBED_RESIZE, &[]);
    let corners = [
        ("rich-embed-resize", laid.rect.right_bottom(), CursorIcon::ResizeNwSe),
        ("rich-embed-resize-top", laid.rect.right_top(), CursorIcon::ResizeNeSw),
    ];
    for (author_id, at, cursor) in corners {
        let room = Rect::from_center_size(at, Vec2::splat(widgets::MIN_TARGET));
        let corner_ui = egui::UiBuilder::new().id_salt(author_id).max_rect(room);
        let response = widgets::interact(
            &mut ui.new_child(corner_ui),
            room.size(),
            Sense::drag(),
            author_id,
            || egui::WidgetInfo::labeled(egui::Role::Button, true, &label),
            CornerRadius::ZERO,
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        ui.painter().rect(
            Rect::from_center_size(at, Vec2::splat(HANDLE)),
            CornerRadius::ZERO,
            p.amber_edge,
            Stroke::new(1.0, p.bg_1),
            StrokeKind::Inside,
        );
        if response.drag_started() {
            // A drag is one step of the history, whatever was resized before.
            view.last = None;
            view.refocus = true;
        }
        if response.dragged()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let percent = (pointer.x - laid.rect.left()) / whole * 100.0;
            view.set_width(laid.path.clone(), Some(picture::width_near(percent)));
        }
    }
}

/// Its own size and the quarters of the text's width, then what it says in words.
fn sizes(ui: &mut Ui, view: &mut RichEditor, laid: &LaidImage, language: Language) {
    let own = i18n::translate(language, keys::drawing::EMBED_OWN_SIZE, &[]);
    let stops = picture::STOPS.map(|stop| (Some(stop), format!("{stop} %")));
    let mut options: Vec<(Option<u8>, &str)> = vec![(None, own.as_str())];
    options.extend(stops.iter().map(|(stop, name)| (*stop, name.as_str())));
    let sizes = Segmented::new(&options, "rich-embed-size")
        .keyed(|size| size.map_or_else(|| "own".to_owned(), |stop| stop.to_string()));
    let size = Vec2::new(sizes.width(ui), widgets::MIN_TARGET + 2.0);
    // Under the image, and never out of sight.
    let seen = ui.clip_rect().shrink(gap::CONTROLS);
    let under = laid.rect.bottom() + gap::CONTROLS;
    let rows = 2.0 * size.y + gap::SNUG;
    let top = under.min(seen.bottom() - rows).max(seen.top());
    let at = egui::pos2(laid.rect.left(), top);
    // They float over the text under the image: on a menu's surface, it does not show through.
    let surface = widgets::menu_frame(ui.ctx()).paint(Rect::from_min_size(at, Vec2::new(size.x, rows)));
    ui.painter().add(surface);
    let mut room = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("rich-embed-size")
            .max_rect(Rect::from_min_size(at, size)),
    );
    let mut width = picture::width(&view.document, &laid.path);
    if sizes.show(&mut room, &mut width).changed() {
        view.last = None;
        view.set_width(laid.path.clone(), width);
        view.refocus = true;
    }
    let below = Rect::from_min_size(egui::pos2(at.x, top + size.y + gap::SNUG), size);
    description(ui, view, &laid.path, below, language);
}

/// What a card, a search and a screen reader read of the image.
fn description(ui: &mut Ui, view: &mut RichEditor, image: &[usize], room: Rect, language: Language) {
    let name = i18n::translate(language, keys::editor::rich::IMAGE_ALT, &[]);
    let hint = i18n::translate(language, keys::editor::rich::IMAGE_ALT_HINT, &[]);
    let mut alt = picture::alt(&view.document, image).unwrap_or_default().to_owned();
    let mut field = ui.new_child(egui::UiBuilder::new().id_salt("rich-embed-alt").max_rect(room));
    let typed = TextField::new(&mut alt, &name, "rich-embed-alt")
        .compact()
        .hint(&hint)
        .show(&mut field);
    if typed.changed() {
        view.describe(image.to_vec(), &alt);
    }
}
