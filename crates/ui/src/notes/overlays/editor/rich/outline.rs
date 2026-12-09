//! « Plan » beside a Note: its headings as a tree, the one the text is at lit as it scrolls. A
//! click goes to a heading; one dragged, or moved by `Alt`+`↑`/`↓` while it has the keys, takes
//! its section along in one step of the history (`richtext::outline`).

use crate::theme::tokens::{font, gap, radius};
use egui::{
    Align, Color32, CornerRadius, Key, Modifiers, Rect, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
};
use i18n::{Language, keys};
use richtext::outline::{self, Heading};
use richtext::{Position, Selection};

use super::{RichEditor, Step, laid_rect};
use crate::theme::palette;
use crate::widgets::rich::Laid;
use crate::widgets::{self, interact};

const ROW: f32 = 26.0;
/// One level of headings deeper.
const INDENT: f32 = 12.0;
/// What the panel takes beside the text, never more than a third of the room.
const WIDTH: f32 = 220.0;

#[derive(Default)]
pub(super) struct Outline {
    headings: Vec<Heading>,
    /// The editor's count of changes when the headings were read.
    read_at: Option<u64>,
    /// The row dragged and the row it would take the place of.
    dragging: Option<(usize, usize)>,
    /// A heading gone to: the text brings it to its top.
    jump: Option<usize>,
    /// The row that takes the keys at the next frame: the heading moved by the keys.
    focus: Option<usize>,
}

impl RichEditor {
    /// The section headed at `block` past `steps` neighbours, negative up, in one step of the
    /// history: the caret goes to its heading.
    fn move_section(&mut self, block: usize, steps: isize) -> Option<usize> {
        let mut moved = self.document.clone();
        let mut at = block;
        for _ in 0..steps.unsigned_abs() {
            match outline::move_section(&mut moved, at, steps < 0) {
                Some(now) => at = now,
                None => break,
            }
        }
        if at == block {
            return None;
        }
        self.record(Step::Other);
        self.document = moved;
        self.selection = Selection::caret(Position { path: vec![at], offset: 0 });
        Some(at)
    }

    pub(super) fn toggle_outline(&mut self) {
        self.outline = match self.outline {
            Some(_) => None,
            None => Some(Outline::default()),
        };
    }
}

/// The room of the text and, when it is open, the panel's at its right.
pub(super) fn split(body: Rect, open: bool) -> (Rect, Option<Rect>) {
    if !open {
        return (body, None);
    }
    let width = WIDTH.min(body.width() / 3.0);
    let mut text = body;
    text.max.x -= width;
    (text, Some(Rect::from_min_max(egui::pos2(text.right(), body.top()), body.max)))
}

/// Inside the text's scroll, once it is laid out: the heading gone to comes to its top.
pub(super) fn jump(ui: &Ui, view: &mut RichEditor, leaves: &[Laid]) {
    let Some(block) = view.outline.as_mut().and_then(|outline| outline.jump.take()) else {
        return;
    };
    if let Some(heading) = leaves.iter().find(|laid| laid.path == [block]) {
        ui.scroll_to_rect(laid_rect(heading).expand(gap::PANEL), Some(Align::TOP));
    }
}

/// The heading the text is at: the last whose line starts above the first quarter of `seen`, or
/// in sight once the text is scrolled to its end.
fn current(view: &RichEditor, headings: &[Heading], (seen, at_end): (Rect, bool)) -> Option<usize> {
    let line = if at_end { seen.bottom() } else { seen.top() + seen.height() / 4.0 };
    let tops: Vec<(usize, f32)> = view
        .laid
        .iter()
        .filter_map(|laid| match laid.path.as_slice() {
            [block] => Some((*block, laid.origin.y)),
            _ => None,
        })
        .collect();
    headings.iter().rposition(|heading| {
        let top = tops.binary_search_by_key(&heading.block, |(block, _)| *block);
        top.is_ok_and(|at| tops[at].1 <= line)
    })
}

/// The panel in `room`, beside the text whose visible part is `seen`, scrolled to its end or not.
pub(super) fn show(ui: &mut Ui, view: &mut RichEditor, room: Rect, seen: (Rect, bool), language: Language) {
    let Some(mut panel) = view.outline.take() else {
        return;
    };
    if panel.read_at != Some(view.changes) {
        panel.headings = outline::headings(&view.document);
        panel.read_at = Some(view.changes);
    }
    let p = palette(ui.ctx());
    ui.painter().vline(room.left(), room.y_range(), Stroke::new(1.0, p.line_soft));
    let inner = room.shrink2(egui::vec2(gap::INSET, gap::CONTROLS));
    let mut panel_ui = ui.new_child(UiBuilder::new().id_salt("rich-outline").max_rect(inner));
    let tr = |key| i18n::translate(language, key, &[]);
    panel_ui.label(
        egui::RichText::new(tr(keys::editor::rich::OUTLINE))
            .size(font::META)
            .color(p.text_2),
    );
    panel_ui.add_space(gap::SNUG);
    if panel.headings.is_empty() {
        let empty = egui::RichText::new(tr(keys::editor::rich::OUTLINE_EMPTY))
            .size(font::LABEL)
            .color(p.text_2);
        panel_ui.label(empty);
    } else {
        let lit = current(view, &panel.headings, seen);
        rows(&mut panel_ui, view, &mut panel, lit, language);
    }
    view.outline = Some(panel);
}

/// The rows of the headings, those in view alone; what a row did is done once they are drawn.
fn rows(ui: &mut Ui, view: &mut RichEditor, panel: &mut Outline, lit: Option<usize>, language: Language) {
    let untitled = i18n::translate(language, keys::editor::rich::OUTLINE_UNTITLED, &[]);
    let hint = i18n::translate(language, keys::editor::rich::OUTLINE_MOVE, &[]);
    let top = panel.headings.iter().map(|heading| heading.level).min().unwrap_or(1);
    let mut asked = None;
    let count = panel.headings.len();
    let landing = panel.dragging.and_then(|(from, to)| landing(&panel.headings, from, to));
    let height = ROW + ui.spacing().item_spacing.y;
    widgets::virtual_list(ui, "rich-outline-rows", height, count, |ui, at| {
        let heading = &panel.headings[at];
        let words = if heading.text.trim().is_empty() { untitled.as_str() } else { heading.text.as_str() };
        let depth = f32::from(heading.level.saturating_sub(top));
        let line = landing.and_then(|(row, above)| (row == at).then_some(above));
        let response = row(ui, (words, depth), lit == Some(at), line);
        let response = widgets::tooltip(response, &hint);
        if panel.focus == Some(at) {
            response.request_focus();
            panel.focus = None;
        }
        if let Some(did) = what_it_did(ui, panel, at, &response) {
            asked = Some((at, did));
        }
    });
    if let Some((from, to)) = panel.dragging
        && ui.input(|input| input.pointer.any_released())
    {
        panel.dragging = None;
        asked = Some((from, Did::Moved(outline::steps_to(&panel.headings, from, to))));
    }
    if let Some((at, did)) = asked {
        answer(view, panel, at, did);
    }
}

#[derive(Clone, Copy)]
enum Did {
    Went,
    Moved(isize),
    /// The text's undo or redo: the keys are on the heading moved, not the text, and the area's
    /// `Ctrl+Z` would bring back a note deleted.
    Undone {
        redo: bool,
    },
}

/// The row a dragged heading would land against, and whether above it: over the one it takes the
/// place of going up, under the section it goes past going down.
fn landing(headings: &[Heading], from: usize, to: usize) -> Option<(usize, bool)> {
    match outline::steps_to(headings, from, to) {
        0 => None,
        steps if steps < 0 => Some((to, true)),
        _ => Some((outline::last_of_section(headings, to), false)),
    }
}

fn what_it_did(ui: &Ui, panel: &mut Outline, at: usize, response: &egui::Response) -> Option<Did> {
    if response.drag_started() {
        panel.dragging = Some((at, at));
    }
    if let Some((from, _)) = panel.dragging
        && ui.rect_contains_pointer(response.rect)
    {
        panel.dragging = Some((from, at));
    }
    if response.clicked() {
        return Some(Did::Went);
    }
    if !widgets::takes_keys(ui, response) {
        return None;
    }
    if let Some(redo) = undo_keys(ui) {
        return Some(Did::Undone { redo });
    }
    let steps = ui.ctx().input_mut(|input| {
        let up = input.consume_key(Modifiers::ALT, Key::ArrowUp);
        let down = input.consume_key(Modifiers::ALT, Key::ArrowDown);
        isize::from(down) - isize::from(up)
    });
    (steps != 0).then_some(Did::Moved(steps))
}

/// The text's undo or redo, by its own table, taken from the frame.
fn undo_keys(ui: &Ui) -> Option<bool> {
    ui.ctx().input_mut(|input| {
        let found = input.events.iter().find_map(|event| match event {
            egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } => {
                match super::shortcuts::find(*key, *physical_key, *modifiers)? {
                    super::shortcuts::Command::Undo => Some((false, *modifiers, *key)),
                    super::shortcuts::Command::Redo => Some((true, *modifiers, *key)),
                    _ => None,
                }
            }
            _ => None,
        });
        let (redo, modifiers, key) = found?;
        input.consume_key(modifiers, key);
        Some(redo)
    })
}

fn answer(view: &mut RichEditor, panel: &mut Outline, at: usize, did: Did) {
    let block = panel.headings[at].block;
    match did {
        Did::Went => {
            view.move_head(Position { path: vec![block], offset: 0 }, false);
            view.reveal = false;
            view.refocus = true;
            panel.jump = Some(block);
        }
        Did::Moved(steps) => {
            let Some(now) = view.move_section(block, steps) else {
                return;
            };
            view.reveal = false;
            panel.headings = outline::headings(&view.document);
            panel.read_at = Some(view.changes);
            panel.focus = panel.headings.iter().position(|heading| heading.block == now);
            panel.jump = Some(now);
        }
        Did::Undone { redo } => view.undo(redo),
    }
}

/// A heading's row: lit where the text is, a line over or under it where a dragged one would land.
fn row(ui: &mut Ui, (words, depth): (&str, f32), lit: bool, line: Option<bool>) -> egui::Response {
    let p = palette(ui.ctx());
    let corner = CornerRadius::same(radius::CONTROL);
    let indent = depth * INDENT;
    let width = ui.available_width() - indent;
    let response = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(indent);
            interact(
                ui,
                egui::vec2(width, ROW),
                Sense::click_and_drag(),
                "rich-outline-heading",
                || WidgetInfo::selected(Role::Button, true, lit, words),
                corner,
            )
        })
        .inner;
    widgets::pointer(ui, &response);
    let rect = response.rect;
    let (fill, ink) = if lit {
        (p.amber_text.gamma_multiply(0.08), p.amber_text)
    } else if response.hovered() {
        (p.bg_3, p.text_0)
    } else {
        (Color32::TRANSPARENT, p.text_1)
    };
    ui.painter().rect_filled(rect, corner, fill);
    let left = rect.left() + gap::CONTROLS;
    let galley = widgets::one_line(ui, words, (font::LABEL, 400.0), ink, rect.right() - gap::CONTROLS - left);
    let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    if let Some(above) = line {
        // Inside the row: the list clips what is past its first and last.
        let y = if above { rect.top() + 1.0 } else { rect.bottom() - 1.0 };
        ui.painter().hline(rect.x_range(), y, Stroke::new(2.0, p.amber_edge));
    }
    response
}
