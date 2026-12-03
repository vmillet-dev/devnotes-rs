//! Menus: a list that opens from its control, sub-menus to the side, arrows to move, Escape to
//! close the deepest — and the choice menu, which names its value and filters from nine entries.

use crate::theme::tokens::{font, gap, radius};
use egui::{
    Color32, CornerRadius, FontFamily, Id, Key, Modifiers, Popup, PopupCloseBehavior, RectAlign,
    Response, Role, Sense, Stroke, Ui, Vec2, WidgetInfo,
};

use engine::notes::view::fold;
use i18n::{Language, keys};

use super::{TextField, hovered, interact, one_line, text, tooltip, towards};
use crate::theme::icons::Icon;
use crate::theme::palette;

/// One entry; one with `children` opens them to its side.
pub struct MenuItem<'a> {
    pub label: &'a str,
    pub author_id: &'a str,
    pub children: &'a [MenuItem<'a>],
    /// Red at rest, like every destructive control.
    pub destructive: bool,
}

impl<'a> MenuItem<'a> {
    pub const fn new(label: &'a str, author_id: &'a str) -> Self {
        Self {
            label,
            author_id,
            children: &[],
            destructive: false,
        }
    }

    #[must_use]
    pub const fn children(mut self, children: &'a [MenuItem<'a>]) -> Self {
        self.children = children;
        self
    }

    #[must_use]
    pub const fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
}

/// The menu `anchor` opens when clicked: the `author_id` of the entry picked, the frame it is.
/// ⚠️ Closed by a click outside, or by the entry picked: a click on an entry that opens a
/// sub-menu would otherwise close the menu it opens from.
pub fn menu<'a>(anchor: &Response, items: &'a [MenuItem<'a>]) -> Option<&'a str> {
    Popup::menu(anchor)
        .frame(frame(&anchor.ctx))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| fitted(ui, anchor.rect.width(), |ui| entries(ui, items)))
        .and_then(|shown| shown.inner)
}

/// A dropdown is never wider than this; a filtered one keeps `FILTERED_WIDTH`.
const MAX_WIDTH: f32 = 360.0;
/// The menu whose entries are being drawn, for them to say what they need.
const MEASURING: &str = "menu-measuring";

/// One rule for the width of every dropdown: its widest entry, never narrower than what opened
/// it (`trigger`), never wider than `MAX_WIDTH`. Each entry says what it needs as it is drawn
/// (`needs`); the menu takes the widest on the next frame — egui draws a popup's first frame
/// unseen, to size it.
pub fn fitted<R>(ui: &mut Ui, trigger: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
    let key = ui.scope_id().with("fitted");
    let widest: f32 = ui.data(|data| data.get_temp(key)).unwrap_or(0.0);
    ui.set_width(widest.max(trigger).min(MAX_WIDTH));
    let measuring = Id::unique(MEASURING);
    let outer: Option<Id> = ui.data(|data| data.get_temp(measuring));
    ui.data_mut(|data| {
        data.insert_temp(measuring, key);
        data.insert_temp(key.with("next"), 0.0_f32);
    });
    let inner = content(ui);
    let next: f32 = ui
        .data(|data| data.get_temp(key.with("next")))
        .unwrap_or(0.0);
    ui.data_mut(|data| {
        data.insert_temp(key, next);
        if let Some(outer) = outer {
            data.insert_temp(measuring, outer);
        } else {
            data.remove::<Id>(measuring);
        }
    });
    if (next - widest).abs() > 0.5 {
        ui.ctx().request_repaint();
    }
    inner
}

/// What an entry of the menu being drawn needs, its insets included.
pub fn needs(ui: &Ui, width: f32) {
    let Some(key) = ui.data(|data| data.get_temp::<Id>(Id::unique(MEASURING))) else {
        return;
    };
    let next = key.with("next");
    ui.data_mut(|data| {
        let widest: f32 = data.get_temp(next).unwrap_or(0.0);
        data.insert_temp(next, widest.max(width));
    });
}

/// The surface a menu is drawn on: `bg-2`, 8 px, 4 px inside, the dropdown's shadow.
pub fn frame(ctx: &egui::Context) -> egui::Frame {
    let p = palette(ctx);
    egui::Frame::new()
        .fill(p.bg_2)
        .stroke(Stroke::new(1.0, p.line_soft))
        .corner_radius(CornerRadius::same(radius::MENU))
        .inner_margin(gap::margin(gap::TIGHT, gap::TIGHT))
        .shadow(p.shadow_dropdown)
}

fn entries<'a>(ui: &mut Ui, items: &'a [MenuItem<'a>]) -> Option<&'a str> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut picked = None;
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        let response = entry(
            ui,
            item.label,
            item.author_id,
            item.destructive,
            false,
            !item.children.is_empty(),
        );
        ids.push(response.id);
        if item.children.is_empty() {
            if response.clicked() {
                picked = Some(item.author_id);
                ui.close();
            }
            continue;
        }
        let chosen = sub_menu(ui, &response, |ui| entries(ui, item.children)).flatten();
        if chosen.is_some() {
            picked = chosen;
            ui.close();
        }
    }
    arrows(ui, &ids);
    picked
}

/// How a sub-menu stands from a pass to the next. Its own state, not egui's memory: egui keeps
/// one popup there, and the parent is that one.
#[derive(Clone, Copy, Default)]
struct SubMenu {
    open: bool,
    /// The last pass its entry was drawn in: the menu was closed since, if not the one before.
    pass: u64,
    rect: Option<egui::Rect>,
    layer: Option<egui::LayerId>,
    /// Opened with the keys: open while the focus is in it, wherever the pointer is.
    by_keys: bool,
    /// Closed under a pointer that has not moved since.
    dismissed: bool,
    focused: Option<Id>,
}

/// The menu to the side of `parent`, open while the pointer is on either or the focus is in it.
/// → opens it and walks in, ← closes it.
pub fn sub_menu<R>(
    ui: &mut Ui,
    parent: &Response,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = parent.id.with("children");
    let pass = ui.ctx().cumulative_pass_nr();
    let mut held: SubMenu = ui
        .data(|data| data.get_temp(id))
        .filter(|held: &SubMenu| held.pass + 1 >= pass)
        .unwrap_or_default();
    held.pass = pass;
    let entered = (parent.clicked() && !parent.contains_pointer())
        || (super::takes_keys(ui, parent)
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowRight)));
    let focused = ui.memory(egui::Memory::focused);
    let elsewhere = focused
        .and_then(|focused| ui.ctx().read_response(focused))
        .is_some_and(|response| Some(response.layer_id) != held.layer);
    held.by_keys = entered || (held.by_keys && !elsewhere);
    if entered || ui.input(|input| input.pointer.delta() != Vec2::ZERO) {
        held.dismissed = false;
    } else if focused != held.focused && elsewhere && focused != Some(parent.id) {
        held.dismissed = true;
    }
    held.focused = focused;
    if entered {
        // The first entry takes it, as of any menu that opens.
        ui.memory_mut(|memory| {
            memory.surrender_focus(parent.id);
            memory.move_focus(egui::FocusDirection::None);
        });
    }

    let mut open = held.by_keys || (!held.dismissed && pointed_at(ui, parent, &held));
    let shown = Popup::from_response(parent)
        .id(id)
        .align(RectAlign::RIGHT_START)
        .frame(frame(ui.ctx()))
        // A click outside closes the menu it belongs to, one on its entry keeps it.
        .close_behavior(PopupCloseBehavior::IgnoreClicks)
        .open_bool(&mut open)
        .show(|ui| {
            let inner = egui::ScrollArea::vertical()
                .max_height(SUB_MENU_HEIGHT)
                .show(ui, |ui| fitted(ui, 0.0, content))
                .inner;
            let back = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowLeft));
            (inner, back)
        });
    let inner = shown.map(|shown| {
        held.rect = Some(shown.response.rect);
        held.layer = Some(shown.response.layer_id);
        let (inner, back) = shown.inner;
        if back {
            open = false;
            ui.memory_mut(|memory| {
                memory.request_focus(parent.id);
                // egui walks the focus left as well, off the entry it was just given to.
                memory.move_focus(egui::FocusDirection::None);
            });
        }
        // Closed by a key or a click, not by the pointer leaving it.
        held.dismissed |= !open;
        inner
    });
    held.open = open;
    held.by_keys &= open;
    ui.data_mut(|data| data.insert_temp(id, held));
    inner
}

/// On the entry, in its sub-menu, or on the way from one to the other.
fn pointed_at(ui: &Ui, parent: &Response, held: &SubMenu) -> bool {
    if parent.contains_pointer() {
        return true;
    }
    let (Some(rect), true) = (held.rect, held.open) else {
        return false;
    };
    let Some(at) = ui.input(|input| input.pointer.hover_pos()) else {
        return false;
    };
    let towards = rect.center().x - parent.rect.center().x;
    let moving = ui.input(|input| input.pointer.velocity().x);
    rect.contains(at) || (towards * moving > 0.0 && parent.rect.union(rect).contains(at))
}

/// The first entry takes the focus when the menu opens; egui's own arrow navigation moves it
/// from there, entry to entry.
pub fn arrows(ui: &Ui, ids: &[Id]) {
    let Some(first) = ids.first().copied() else {
        return;
    };
    let inside = ui
        .memory(egui::Memory::focused)
        .is_some_and(|focused| ids.contains(&focused));
    if !inside && ui.memory(egui::Memory::focused).is_none() {
        ui.memory_mut(|memory| memory.request_focus(first));
    }
}

/// An entry: 5 × 8, 6 px, 12 px; `bg-3` under the pointer and when it is the value.
pub fn entry(
    ui: &mut Ui,
    label: &str,
    author_id: &str,
    destructive: bool,
    on: bool,
    opens: bool,
) -> Response {
    drawn(ui, None, label, author_id, (destructive, on, opens), 0.0)
}

/// An entry after its icon, drawn in `colour`, or in the entry's own ink without one.
pub fn icon_entry(
    ui: &mut Ui,
    (icon, colour): (Icon, Option<Color32>),
    label: &str,
    author_id: &str,
    (destructive, opens): (bool, bool),
) -> Response {
    let lead = Some((icon, colour));
    drawn(ui, lead, label, author_id, (destructive, false, opens), 0.0)
}

/// `tail` is the room kept at the right of the label for what the caller paints there.
fn drawn(
    ui: &mut Ui,
    lead: Option<(Icon, Option<Color32>)>,
    label: &str,
    author_id: &str,
    (destructive, on, opens): (bool, bool, bool),
    tail: f32,
) -> Response {
    let p = palette(ui.ctx());
    let probe = text(
        ui,
        label,
        font::LABEL,
        400.0,
        FontFamily::Proportional,
        p.text_1,
    );
    let lead_room = if lead.is_some() { 22.0 } else { 0.0 };
    let chevron_room = if opens { 20.0 } else { 0.0 };
    needs(ui, 16.0 + lead_room + probe.size().x + chevron_room);
    let corner = CornerRadius::same(radius::CONTROL);
    let response = interact(
        ui,
        Vec2::new(ui.available_width(), probe.size().y + 10.0),
        Sense::click(),
        author_id,
        || WidgetInfo::labeled(Role::MenuItem, true, label),
        corner,
    );
    let hover = hovered(ui, &response)
        .max(if response.has_focus() { 1.0 } else { 0.0 })
        .max(if on { 1.0 } else { 0.0 });
    let rest = if destructive { p.red } else { p.text_1 };
    let ink = if destructive {
        rest
    } else {
        towards(rest, p.text_0, hover)
    };
    if hover > 0.0 {
        ui.painter()
            .rect_filled(response.rect, corner, p.bg_3.gamma_multiply(hover));
    }
    let mut left = response.rect.left() + 8.0;
    if let Some((icon, colour)) = lead {
        let glyph = egui::Rect::from_center_size(
            egui::pos2(left + 7.0, response.rect.center().y),
            Vec2::splat(14.0),
        );
        crate::theme::icons::paint(ui, glyph, icon, colour.unwrap_or(ink));
        left += 22.0;
    }
    let room = response.rect.right() - 8.0 - chevron_room - tail - left;
    // The half pixel: a label as wide as its room is whole.
    let galley = one_line(ui, label, (font::LABEL, 400.0), ink, room + 0.5);
    let cut = galley.elided;
    let at = egui::pos2(left, response.rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, Color32::TRANSPARENT);
    if opens {
        let glyph = egui::Rect::from_center_size(
            egui::pos2(response.rect.right() - 12.0, response.rect.center().y),
            Vec2::splat(12.0),
        );
        crate::theme::icons::paint(ui, glyph, Icon::ChevronRight, p.text_2);
    }
    if cut {
        return tooltip(response, label);
    }
    response
}

/// The line between two groups of entries.
pub fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), Sense::hover());
    let colour = palette(ui.ctx()).line_soft;
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, colour));
}

/// The menus that name their value: `Value` shows the current choice on the control, `Label`
/// keeps the control's own label (an action menu that happens to remember).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    Value,
    Label,
}

/// From this many entries, a filter sits at the top and takes the focus.
pub const FILTER_FROM: usize = 9;
/// A filtered menu keeps its size whatever it holds: the entries scroll under the field.
const FILTERED_WIDTH: f32 = 240.0;
pub(super) const FILTERED_HEIGHT: f32 = 240.0;
/// A sub-menu scrolls past this: a library can hold hundreds of tags.
const SUB_MENU_HEIGHT: f32 = 320.0;

/// What a menu's filter holds, and what its keys asked of the entries under it.
pub(super) struct Filter {
    pub(super) query: String,
    pub(super) step: isize,
    pub(super) entered: bool,
    height: f32,
}

/// The field stays put and keeps the focus: the arrows walk the entries from it, Enter picks
/// the one walked to, Escape empties the field before it closes the menu.
pub(super) fn filter_field(
    ui: &mut Ui,
    query_id: Id,
    (label, author_id, placeholder): (&str, &str, &str),
) -> Filter {
    start_over_once_opened(ui, query_id);
    let mut query: String = ui.data(|data| data.get_temp(query_id)).unwrap_or_default();
    let emptied =
        !query.is_empty() && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
    if emptied {
        query.clear();
    }
    // Read before the field: it would lose the focus to Enter, and walk its caret.
    let (step, entered) = ui.input_mut(|input| {
        let down = input.consume_key(Modifiers::NONE, Key::ArrowDown);
        let up = input.consume_key(Modifiers::NONE, Key::ArrowUp);
        let enter = input.consume_key(Modifiers::NONE, Key::Enter);
        (isize::from(down) - isize::from(up), enter)
    });
    let field = TextField::new(&mut query, label, author_id)
        .hint(placeholder)
        .compact()
        .show(ui);
    if !field.has_focus() && ui.memory(|memory| memory.focused().is_none()) {
        field.request_focus();
    }
    ui.data_mut(|data| data.insert_temp(query_id, query.clone()));
    Filter {
        query,
        step,
        entered,
        height: field.rect.height(),
    }
}

/// What was typed and walked to is of one opening: not drawn at the pass before, it starts over.
fn start_over_once_opened(ui: &Ui, query_id: Id) {
    let now = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|data| {
        let drawn: Option<u64> = data.get_temp(query_id.with("drawn"));
        if drawn.is_none_or(|last| last + 1 < now) {
            data.remove::<String>(query_id);
            data.remove::<usize>(query_id.with("walked"));
        }
        data.insert_temp(query_id.with("drawn"), now);
    });
}

/// The entry the arrows stand on: the one they left, or the current one, or the first.
pub(super) fn walk(
    ui: &Ui,
    walked_id: Id,
    shown: &[usize],
    step: isize,
    current: Option<usize>,
) -> Option<usize> {
    let held: Option<usize> = ui.data(|data| data.get_temp(walked_id));
    let place = |entry: usize| shown.iter().position(|index| *index == entry);
    let start = held
        .and_then(place)
        .or_else(|| current.and_then(place))
        .unwrap_or(0);
    let last = shown.len().saturating_sub(1);
    let walked = shown
        .get(start.saturating_add_signed(step).min(last))
        .copied();
    ui.data_mut(|data| {
        if let Some(walked) = walked {
            data.insert_temp(walked_id, walked);
        }
    });
    walked
}

pub struct ChoiceMenu<'a, T> {
    label: &'a str,
    author_id: &'a str,
    options: &'a [(T, &'a str)],
    naming: Naming,
    hints: &'a [&'a str],
    language: Option<Language>,
}

impl<'a, T: PartialEq + Copy> ChoiceMenu<'a, T> {
    pub fn new(label: &'a str, author_id: &'a str, options: &'a [(T, &'a str)]) -> Self {
        Self {
            label,
            author_id,
            options,
            naming: Naming::Value,
            hints: &[],
            language: None,
        }
    }

    #[must_use]
    pub fn naming(mut self, naming: Naming) -> Self {
        self.naming = naming;
        self
    }

    /// What each entry is also called, in step with the options: shown at its right, and found
    /// by the filter. An empty one shows nothing.
    #[must_use]
    pub fn hints(mut self, hints: &'a [&'a str]) -> Self {
        self.hints = hints;
        self
    }

    /// The language of the filter's own words, for a menu that may reach `FILTER_FROM`.
    #[must_use]
    pub fn language(mut self, language: Language) -> Self {
        self.language = Some(language);
        self
    }

    fn hint(&self, index: usize) -> &'a str {
        self.hints.get(index).copied().unwrap_or_default()
    }

    /// The control and its menu; the response is changed when another value was picked.
    pub fn show(self, ui: &mut Ui, selected: &mut T) -> Response {
        let p = palette(ui.ctx());
        let current = self
            .options
            .iter()
            .find(|(value, _)| value == selected)
            .map(|(_, name)| *name);
        let shown = match self.naming {
            Naming::Value => current.unwrap_or(self.label),
            Naming::Label => self.label,
        };
        let probe = text(
            ui,
            shown,
            font::CONTROL,
            400.0,
            FontFamily::Proportional,
            p.text_1,
        );
        let corner = CornerRadius::same(radius::CONTROL);
        let label = self.label;
        let mut response = interact(
            ui,
            Vec2::new((probe.size().x + 30.0).min(190.0), probe.size().y + 8.0),
            Sense::click(),
            self.author_id,
            || {
                let mut info = WidgetInfo::labeled(Role::ComboBox, true, label);
                info.current_text_value = Some(shown.to_owned());
                info
            },
            corner,
        );
        let hover = hovered(ui, &response);
        ui.painter().rect(
            response.rect,
            corner,
            p.bg_2,
            Stroke::new(1.0, towards(p.line_soft, p.amber_dim, hover)),
            egui::StrokeKind::Inside,
        );
        let ink = towards(p.text_1, p.amber_text, hover);
        let room = response.rect.width() - 30.0;
        let galley = one_line(ui, shown, (font::CONTROL, 400.0), ink, room + 0.5);
        if galley.elided {
            response = tooltip(response, shown);
        }
        let at = egui::pos2(
            response.rect.left() + 8.0,
            response.rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(at, galley, Color32::TRANSPARENT);
        let glyph = egui::Rect::from_center_size(
            egui::pos2(response.rect.right() - 12.0, response.rect.center().y),
            Vec2::splat(11.0),
        );
        crate::theme::icons::paint(ui, glyph, Icon::ChevronDown, ink);

        let query_id = response.id.with("query");
        let filtering = self.options.len() >= FILTER_FROM;
        let trigger = response.rect.width();
        // A click in the filter is a click in the popup: only a pick closes a filtered menu.
        let close = if filtering {
            PopupCloseBehavior::CloseOnClickOutside
        } else {
            PopupCloseBehavior::CloseOnClick
        };
        let picked = Popup::menu(&response)
            .frame(frame(ui.ctx()))
            .close_behavior(close)
            .show(|ui| {
                if filtering {
                    self.filtered(ui, query_id, current)
                } else {
                    fitted(ui, trigger, |ui| self.plain(ui, current))
                }
            })
            .and_then(|shown| shown.inner);
        if let Some(value) = picked
            && value != *selected
        {
            *selected = value;
            response.mark_changed();
        }
        response
    }

    fn plain(&self, ui: &mut Ui, current: Option<&str>) -> Option<T> {
        let mut picked = None;
        let mut ids = Vec::new();
        for (index, (value, name)) in self.options.iter().enumerate() {
            let id = format!("{}-{index}", self.author_id);
            let entry = entry(ui, name, &id, false, Some(*name) == current, false);
            ids.push(entry.id);
            if entry.clicked() {
                picked = Some(*value);
            }
        }
        arrows(ui, &ids);
        picked
    }

    fn filtered(&self, ui: &mut Ui, query_id: Id, current: Option<&str>) -> Option<T> {
        ui.set_width(FILTERED_WIDTH);
        ui.spacing_mut().item_spacing.y = gap::TIGHT;
        let filter_id = format!("{}-filter", self.author_id);
        let placeholder = self.words(keys::choice_menu::FILTER_PLACEHOLDER);
        let filter = filter_field(ui, query_id, (self.label, &filter_id, &placeholder));
        let shown = self.matching(&filter.query);
        let step = filter.step;
        let on = current.and_then(|name| self.options.iter().position(|(_, one)| *one == name));
        let walked = walk(ui, query_id.with("walked"), &shown, step, on);
        if shown.is_empty() {
            let none = self.words(keys::choice_menu::NO_RESULTS);
            let ink = palette(ui.ctx()).text_2;
            ui.label(egui::RichText::new(none).size(font::LABEL).color(ink));
        }
        let picked = egui::ScrollArea::vertical()
            .max_height(FILTERED_HEIGHT - filter.height - 4.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.rows(ui, &shown, (walked, step != 0), current)
            })
            .inner;
        if picked.is_some() {
            ui.close();
            return picked;
        }
        if filter.entered {
            ui.close();
            return walked.map(|index| self.options[index].0);
        }
        None
    }

    /// The indices of the entries `query` finds, in the name or in the hint.
    fn matching(&self, query: &str) -> Vec<usize> {
        let wanted = fold(query.trim());
        (0..self.options.len())
            .filter(|index| {
                wanted.is_empty()
                    || fold(self.options[*index].1).contains(&wanted)
                    || fold(self.hint(*index)).contains(&wanted)
            })
            .collect()
    }

    fn rows(
        &self,
        ui: &mut Ui,
        shown: &[usize],
        (walked, moved): (Option<usize>, bool),
        current: Option<&str>,
    ) -> Option<T> {
        let mut picked = None;
        for index in shown {
            let (value, name) = self.options[*index];
            let id = format!("{}-{index}", self.author_id);
            let here = Some(*index) == walked;
            let hint = self.hint_of(ui, *index);
            let tail = hint.as_ref().map_or(0.0, |hint| hint.size().x + 8.0);
            let on = here || Some(name) == current;
            let row = drawn(ui, None, name, &id, (false, on, false), tail);
            if let Some(hint) = hint {
                let at = egui::pos2(
                    row.rect.right() - 8.0 - hint.size().x,
                    row.rect.center().y - hint.size().y / 2.0,
                );
                ui.painter().galley(at, hint, Color32::TRANSPARENT);
            }
            if here {
                walked_ring(ui, row.rect);
                if moved {
                    row.scroll_to_me(None);
                }
            }
            if row.clicked() {
                picked = Some(value);
            }
        }
        picked
    }

    fn words(&self, key: i18n::Key) -> String {
        self.language
            .map_or_else(String::new, |language| i18n::translate(language, key, &[]))
    }

    fn hint_of(&self, ui: &Ui, index: usize) -> Option<std::sync::Arc<egui::Galley>> {
        let hint = self.hint(index);
        let ink = palette(ui.ctx()).text_2;
        (!hint.is_empty()).then(|| text(ui, hint, font::META, 400.0, FontFamily::Proportional, ink))
    }
}

/// The entry walked to: the focus stays in the field, so its ring is drawn by hand.
pub(super) fn walked_ring(ui: &Ui, row: egui::Rect) {
    ui.painter().rect_stroke(
        row,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, palette(ui.ctx()).amber_edge),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;
    use crate::widgets::Button;

    const EXPORT: [MenuItem<'static>; 2] = [
        MenuItem::new("Markdown", "export-markdown"),
        MenuItem::new("JSON", "export-json"),
    ];
    const ITEMS: [MenuItem<'static>; 3] = [
        MenuItem::new("Renommer", "rename"),
        MenuItem::new("Exporter", "export").children(&EXPORT),
        MenuItem::new("Supprimer", "delete").destructive(),
    ];

    fn harness() -> egui_kittest::Harness<'static, Option<String>> {
        crate::testing::harness()
            .with_size(egui::vec2(600.0, 400.0))
            .build_ui_state(
                |ui, picked: &mut Option<String>| {
                    let anchor = Button::new("Actions", "actions").show(ui);
                    if let Some(chosen) = menu(&anchor, &ITEMS) {
                        *picked = Some(chosen.to_string());
                    }
                },
                None,
            )
    }

    fn open(harness: &mut egui_kittest::Harness<'static, Option<String>>) {
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("actions"))
            .click();
        harness.run();
    }

    /// A choice menu over `options`, its control showing `label`: the control's width, and its
    /// entries'.
    fn choice_width(options: &'static [(u8, &'static str)], label: &'static str) -> (f32, f32) {
        let mut harness = crate::testing::harness()
            .with_size(egui::vec2(900.0, 500.0))
            .build_ui_state(
                move |ui, chosen: &mut u8| {
                    ChoiceMenu::new(label, "choice", options)
                        .naming(Naming::Label)
                        .show(ui, chosen);
                },
                0,
            );
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("choice"))
            .click();
        harness.run();
        let control = harness
            .get_by(|node| node.author_id() == Some("choice"))
            .rect()
            .width();
        let entry = harness
            .get_by(|node| node.author_id() == Some("choice-0"))
            .rect()
            .width();
        (control, entry)
    }

    #[test]
    fn a_menu_is_as_wide_as_its_longest_entry_within_its_bounds() {
        const SHORT: [(u8, &str); 3] = [(0, "GET"), (1, "PUT"), (2, "HEAD")];
        const LONG: [(u8, &str); 2] = [(0, "Convertir en liste de tâches"), (1, "Note")];
        const ENDLESS: [(u8, &str); 1] = [(
            0,
            "Une entrée bien plus longue que tout ce qu'un menu déroulant devrait jamais montrer",
        )];

        let (_, short) = choice_width(&SHORT, "Verb");
        assert!(short < 100.0, "{short}");
        let (_, long) = choice_width(&LONG, "Kind");
        assert!(long > short && long < 260.0, "{long}");
        assert!(choice_width(&ENDLESS, "Kind").1 <= MAX_WIDTH);
        let (control, floored) = choice_width(&SHORT, "A control wider than its entries");
        assert!(floored >= control - 1.0, "{floored} under {control}");
    }

    #[test]
    fn the_arrows_walk_the_entries_and_enter_picks_one() {
        let mut harness = harness();
        open(&mut harness);
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();

        assert_eq!(harness.state().as_deref(), Some("delete"));
    }

    #[test]
    fn the_right_arrow_opens_a_sub_menu() {
        let mut harness = harness();
        open(&mut harness);

        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::ArrowRight);
        harness.run();

        assert!(
            harness
                .query_by(|node| node.author_id() == Some("export-json"))
                .is_some()
        );
    }

    fn point(harness: &mut egui_kittest::Harness<'static, Option<String>>, author_id: &str) {
        let centre = harness
            .get_by(|node| node.author_id() == Some(author_id))
            .rect()
            .center();
        harness.event(egui::Event::PointerMoved(centre));
        harness.run();
        harness.run();
    }

    fn sub_menu_shown(harness: &egui_kittest::Harness<'static, Option<String>>) -> bool {
        harness
            .query_by(|node| node.author_id() == Some("export-json"))
            .is_some()
    }

    #[test]
    fn a_sub_menu_is_open_while_the_pointer_is_on_its_entry_or_in_it() {
        let mut harness = harness();
        open(&mut harness);

        point(&mut harness, "export");
        assert!(sub_menu_shown(&harness));
        point(&mut harness, "export-json");
        assert!(sub_menu_shown(&harness));
        point(&mut harness, "rename");
        assert!(!sub_menu_shown(&harness), "it outlived the pointer");
    }

    #[test]
    fn a_sub_menu_closes_when_another_entry_takes_the_focus() {
        let mut harness = harness();
        open(&mut harness);

        point(&mut harness, "export");
        assert!(sub_menu_shown(&harness));
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::ArrowDown);
        harness.run();

        assert!(!sub_menu_shown(&harness));
    }

    #[test]
    fn the_left_arrow_gives_the_focus_back_to_the_entry() {
        let mut harness = harness();
        open(&mut harness);
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::ArrowRight);
        harness.run();
        harness.key_press(Key::ArrowLeft);
        harness.run();

        assert!(!sub_menu_shown(&harness));
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(harness.state().as_deref(), Some("delete"));
    }

    #[test]
    fn an_entry_of_a_sub_menu_is_picked_with_the_keys() {
        let mut harness = harness();
        open(&mut harness);
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::ArrowRight);
        harness.run();
        harness.run();
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();

        assert_eq!(harness.state().as_deref(), Some("export-json"));
    }

    #[test]
    fn escape_closes_the_menu() {
        let mut harness = harness();
        open(&mut harness);
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("rename"))
                .is_some()
        );

        harness.key_press(Key::Escape);
        harness.run();

        assert!(
            harness
                .query_by(|node| node.author_id() == Some("rename"))
                .is_none()
        );
    }

    #[test]
    fn nine_choices_bring_a_filter() {
        const NAMES: [&str; 9] = [
            "UTC", "Paris", "Londres", "Tokyo", "Lima", "Oslo", "Rome", "Dakar", "Sydney",
        ];
        let options: Vec<(usize, &str)> = NAMES.iter().copied().enumerate().collect();
        let mut harness = crate::testing::harness()
            .with_size(egui::vec2(600.0, 600.0))
            .build_ui_state(
                move |ui, selected: &mut usize| {
                    ChoiceMenu::new("Fuseau", "zone", &options).show(ui, selected);
                },
                0,
            );
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("zone"))
            .click();
        harness.run();

        harness
            .get_by(|node| node.author_id() == Some("zone-filter"))
            .type_text("lo");
        harness.run();
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("zone-2"))
                .is_some()
        );
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("zone-3"))
                .is_none()
        );

        harness
            .get_by(|node| node.author_id() == Some("zone-5"))
            .click();
        harness.run();
        assert_eq!(*harness.state(), 5);
    }

    const LANGUAGES: [(usize, &str); 12] = [
        (0, "JSON"),
        (1, "JS"),
        (2, "TS"),
        (3, "PY"),
        (4, "RS"),
        (5, "GO"),
        (6, "SQL"),
        (7, "XML"),
        (8, "CSS"),
        (9, "SH"),
        (10, "MD"),
        (11, "TXT"),
    ];
    const NAMES: [&str; 12] = [
        "",
        "JavaScript",
        "TypeScript",
        "Python",
        "Rust",
        "Go",
        "",
        "",
        "",
        "Shell",
        "Markdown",
        "",
    ];

    fn opened() -> egui_kittest::Harness<'static, usize> {
        let mut harness = crate::testing::harness()
            .with_size(egui::vec2(900.0, 900.0))
            .build_ui_state(
                |ui, selected: &mut usize| {
                    ChoiceMenu::new("Format", "format", &LANGUAGES)
                        .hints(&NAMES)
                        .show(ui, selected);
                },
                0,
            );
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("format"))
            .click();
        harness.run();
        harness.run();
        harness
    }

    #[test]
    fn a_filter_finds_an_entry_by_its_hint() {
        let mut harness = opened();
        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .type_text("rus");
        harness.run();
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("format-4"))
                .is_some()
        );
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("format-3"))
                .is_none()
        );
    }

    #[test]
    fn a_filtered_menu_keeps_its_size_and_scrolls() {
        let harness = opened();
        let filter = harness.get_by(|node| node.author_id() == Some("format-filter"));
        assert!(
            filter.rect().width() <= FILTERED_WIDTH,
            "{:?}",
            filter.rect()
        );
        let last = harness.get_by(|node| node.author_id() == Some("format-11"));
        let bottom = filter.rect().top() + FILTERED_HEIGHT;
        assert!(
            last.rect().bottom() > bottom,
            "the last entry lies under the fold"
        );
    }

    #[test]
    fn the_arrows_walk_from_the_filter_and_enter_picks() {
        let mut harness = opened();
        harness.key_press(Key::ArrowDown);
        harness.key_press(Key::ArrowDown);
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(*harness.state(), 2);
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("format-filter"))
                .is_none(),
            "the menu closed"
        );
    }

    #[test]
    fn a_click_in_the_filter_keeps_the_menu_open_and_a_click_on_an_entry_closes_it() {
        let shown = |harness: &egui_kittest::Harness<'static, usize>| {
            harness
                .query_by(|node| node.author_id() == Some("format-filter"))
                .is_some()
        };
        let mut harness = opened();
        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .click();
        harness.run();
        assert!(shown(&harness), "the click closed the menu");

        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .type_text("rus");
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("format-4"))
            .click();
        harness.run();
        assert_eq!(*harness.state(), 4);
        assert!(!shown(&harness));
    }

    /// Every text painted in the rows of a menu, with the right edge of what it covers.
    fn rights(harness: &egui_kittest::Harness<'static, usize>, words: &str) -> Vec<f32> {
        harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.job.text.starts_with(words) => {
                    Some(text.pos.x + text.galley.size().x)
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_long_name_is_cut_at_the_edge_of_the_menu_and_said_whole_on_hover() {
        let long = format!("Drawing {}", "of the whole architecture ".repeat(8));
        let names: Vec<String> = (0..12).map(|rank| format!("{long}{rank}")).collect();
        let mut harness = crate::testing::harness()
            .with_size(egui::vec2(900.0, 500.0))
            .build_ui_state(
                move |ui, selected: &mut usize| {
                    let options: Vec<(usize, &str)> =
                        names.iter().map(String::as_str).enumerate().collect();
                    ChoiceMenu::new("Insert", "drawings", &options).show(ui, selected);
                },
                0,
            );
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("drawings"))
            .click();
        harness.run();
        harness.run();

        let row = harness
            .get_by(|node| node.author_id() == Some("drawings-1"))
            .rect();
        let control = harness
            .get_by(|node| node.author_id() == Some("drawings"))
            .rect();
        let edge = row.right().max(control.right());
        for right in rights(&harness, "Drawing") {
            assert!(right <= edge, "a name ends at {right}, past {edge}");
        }
        let whole = |harness: &egui_kittest::Harness<'static, usize>| {
            harness.output().shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Text(text)
                    if text.galley.job.text.ends_with("architecture 1") && !text.galley.elided)
            })
        };
        assert!(!whole(&harness));
        harness.event(egui::Event::PointerMoved(row.center()));
        harness.run();
        assert!(whole(&harness), "no tooltip says the name whole");
    }

    #[test]
    fn escape_empties_the_filter_before_it_closes_the_menu() {
        let mut harness = opened();
        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .type_text("rus");
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("format-3"))
                .is_some(),
            "every entry is back"
        );
        harness.key_press(Key::Escape);
        harness.run();
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("format-filter"))
                .is_none()
        );
    }

    /// Opened again, it is the whole list, at what is selected.
    #[test]
    fn what_was_typed_and_walked_to_does_not_outlive_the_menu() {
        let mut harness = opened();
        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .type_text("rus");
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        harness.key_press(Key::ArrowDown);
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .type_text("s");
        harness.run();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: egui::pos2(700.0, 700.0),
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        harness.run();
        harness
            .get_by(|node| node.author_id() == Some("format"))
            .click();
        harness.run();
        harness.run();

        let filter = harness.get_by(|node| node.author_id() == Some("format-filter"));
        assert_eq!(filter.accesskit_node().value().unwrap_or_default(), "");
        harness.key_press(Key::Enter);
        harness.run();
        assert_eq!(*harness.state(), 0);
    }

    #[test]
    fn a_filter_that_finds_nothing_says_so_and_picks_nothing() {
        let mut harness = opened();
        harness
            .get_by(|node| node.author_id() == Some("format-filter"))
            .type_text("zzz");
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();

        assert_eq!(*harness.state(), 0);
    }
}
