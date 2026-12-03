//! The band under the header: one menu a group — kinds, priorities, tags, formats — then the way
//! out of them, on one line at every width. Shown while wanted, and forced open while a value is
//! ticked: a filter nobody can see is a filter nobody can undo. The counts are the space's, from
//! the core: ticking one value zeroes no other.

use crate::theme::tokens::{font, gap, radius};
use egui::{
    Color32, CornerRadius, FontFamily, Galley, Id, Key, Margin, Modifiers, Popup,
    PopupCloseBehavior, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};
use engine::notes::kind::NoteKind;
use engine::notes::priority::Priority;
use engine::notes::view::{FacetCount, NotesView};
use i18n::{Key as Words, Language, keys};

use crate::action::{Action, Actions};
use crate::notes::ui::BARS_WIDTH;
use crate::state::AppState;
use crate::state::notes_query::{Facet, Facets};
use crate::theme::icons::{self, Icon};
use crate::theme::{palette, spacing};
use crate::widgets::{self, hovered, interact, towards};

/// A group's control, the band's one line.
const TRIGGER_HEIGHT: f32 = 26.0;
/// A value of a menu.
const VALUE_HEIGHT: f32 = 28.0;
/// A menu is never narrower: the counts line up at its right whatever the words.
const MENU_WIDTH: f32 = 200.0;
/// The tags scroll past this; « Manage » stays under them.
const TAGS_HEIGHT: f32 = 240.0;
/// Between a value's words and its count.
const COUNT_GAP: f32 = gap::SNUG;

pub(super) fn show(ui: &mut Ui, state: &AppState, actions: &mut Actions) {
    let Some(view) = state.notes_query.view() else {
        return;
    };
    let facets = state.notes_query.facets();
    let language = state.language;
    band(ui, |ui| {
        let everything = total(&view.kind_counts);
        kinds(ui, (view, facets, everything), language, actions);
        priorities(ui, (view, facets, everything), language, actions);
        tags(ui, (view, facets, everything), language, actions);
        formats(ui, (view, facets, everything), language, actions);
        if state.notes_query.has_user_filters() {
            divider(ui);
            clear(ui, language, actions);
        }
    });
}

fn press(actions: &mut Actions, facet: Facet) {
    actions.push(Action::Notes(crate::notes::Action::Facet(facet)));
}

/// One line, a hairline under it.
fn band(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    #[expect(clippy::cast_possible_truncation, reason = "a few points")]
    let (side, above) = (spacing(ui.ctx()).canvas.round() as i8, gap::INSET as i8);
    let p = palette(ui.ctx());
    let shown = egui::Frame::new()
        .inner_margin(Margin::symmetric(side, above))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap::SNUG;
                draw(ui);
            });
        });
    let rect = shown.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.line_soft));
}

/// The rule between the groups and the way out of them.
fn divider(ui: &mut Ui) {
    let line = palette(ui.ctx()).line;
    let (rect, _) = ui.allocate_exact_size(vec2(gap::BLOCKS, TRIGGER_HEIGHT), Sense::hover());
    let half = gap::CONTROLS;
    ui.painter().vline(
        rect.center().x,
        (rect.center().y - half)..=(rect.center().y + half),
        Stroke::new(1.0, line),
    );
}

/// In words while they fit, the cross alone past that: the band never takes a second line.
fn clear(ui: &mut Ui, language: Language, actions: &mut Actions) {
    let label = i18n::translate(language, keys::notes::CLEAR_FILTERS, &[]);
    let words = widgets::Button::new(&label, "clear-filters")
        .icon(Icon::X)
        .kind(widgets::Kind::Quiet);
    let clicked = if ui.available_width() >= quiet_width(ui, &label) {
        words.show(ui).clicked()
    } else {
        widgets::IconButton::new(Icon::X, &label, "clear-filters")
            .show(ui)
            .clicked()
    };
    if clicked {
        press(actions, Facet::Clear);
    }
}

/// What the quiet button with its cross takes: its words, the icon and their insets.
fn quiet_width(ui: &Ui, label: &str) -> f32 {
    let words = widgets::text(
        ui,
        label,
        font::LABEL,
        400.0,
        FontFamily::Proportional,
        Color32::WHITE,
    );
    words.size().x + 16.0 + gap::SNUG + 2.0 * gap::SNUG
}

/// A group's control and the menu it opens, which stays open on a tick: several values of a
/// group are ticked together.
fn group(
    ui: &mut Ui,
    (name, author_id): (&str, &str),
    ticked: usize,
    language: Language,
    body: impl FnOnce(&mut Ui, &mut Vec<Id>),
) {
    let control = trigger(ui, (name, author_id), ticked, language);
    Popup::menu(&control)
        .frame(widgets::menu_frame(ui.ctx()))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            // An overlay: Escape closes it and goes no further, where the canvas would let every
            // value go. The control gets the focus back.
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
                ui.close();
                ui.memory_mut(|memory| memory.request_focus(control.id));
                return;
            }
            widgets::fitted_menu(ui, MENU_WIDTH, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut entries = Vec::new();
                body(ui, &mut entries);
                // Opened from the keys, the control still has the focus: the first value takes
                // it, as it does when the pointer opens the menu.
                let keyed = widgets::takes_keys(ui, &control);
                if let (true, Some(first)) = (keyed, entries.first()) {
                    ui.memory_mut(|memory| memory.request_focus(*first));
                }
                widgets::menu_arrows(ui, &entries);
                walk(ui, &entries);
            });
        });
}

/// ↑ and ↓ walk the values and go no further: under the menu, the canvas moves its cards on them.
fn walk(ui: &Ui, entries: &[Id]) {
    let step = ui.input_mut(|input| {
        if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
            Some(1)
        } else if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
            Some(-1)
        } else {
            None
        }
    });
    let (Some(step), Some(last)) = (step, entries.len().checked_sub(1)) else {
        return;
    };
    let focused = ui.memory(egui::Memory::focused);
    let at = focused.and_then(|id| entries.iter().position(|entry| *entry == id));
    let next = at.map_or(0, |at| at.saturating_add_signed(step).min(last));
    ui.memory_mut(|memory| {
        memory.request_focus(entries[next]);
        // egui would walk it once more, by geometry, onto whatever lies under the menu.
        memory.move_focus(egui::FocusDirection::None);
    });
}

/// A pill: the group's name, how many of its values are ticked, a chevron. Amber while it
/// filters, `bg-3` while its menu is open.
fn trigger(
    ui: &mut Ui,
    (name, author_id): (&str, &str),
    ticked: usize,
    language: Language,
) -> Response {
    let p = palette(ui.ctx());
    let family = FontFamily::Proportional;
    let named = widgets::text(ui, name, font::CONTROL, 400.0, family.clone(), p.text_1)
        .size()
        .x;
    let figure = (ticked > 0).then(|| ticked.to_string());
    let counted = figure
        .as_deref()
        .map_or(0.0, |figure| COUNT_GAP + count_size(ui, figure).x);
    let chevron = 10.0;
    let size = vec2(
        gap::INSET + named + counted + gap::SNUG + chevron + gap::CONTROLS,
        TRIGGER_HEIGHT,
    );
    let spoken = if ticked == 0 {
        name.to_owned()
    } else {
        let count = u32::try_from(ticked).unwrap_or(u32::MAX);
        i18n::translate(
            language,
            keys::notes::FACET_TICKED,
            &[("group", name.into()), ("count", count.into())],
        )
    };
    let corner = CornerRadius::same(u8::MAX);
    let response = interact(
        ui,
        size,
        Sense::click(),
        author_id,
        || WidgetInfo::labeled(Role::Button, true, &spoken),
        corner,
    );
    let open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let on = ticked > 0;
    let hover = hovered(ui, &response);
    let fill = if open {
        p.bg_3
    } else {
        towards(p.bg_2, p.bg_3, hover)
    };
    let edge = if on { p.amber_dim } else { p.line_soft };
    let ink = if on {
        p.amber_text
    } else {
        towards(p.text_1, p.text_0, hover.max(if open { 1.0 } else { 0.0 }))
    };
    let rect = response.rect;
    ui.painter().rect(
        rect,
        corner,
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let words = widgets::text(ui, name, font::CONTROL, 400.0, family, ink);
    let left = rect.left() + gap::INSET;
    ui.painter().galley(
        pos2(left, rect.center().y - words.size().y / 2.0),
        words,
        ink,
    );
    if let Some(figure) = &figure {
        paint_count(
            ui,
            figure,
            (left + named + COUNT_GAP, rect.center().y),
            (on, true),
        );
    }
    let glyph = Rect::from_center_size(
        pos2(
            rect.right() - gap::CONTROLS - chevron / 2.0,
            rect.center().y,
        ),
        Vec2::splat(chevron),
    );
    icons::paint(ui, glyph, Icon::ChevronDown, ink);
    response
}

/// What a value carries before its words: the marks the cards carry, a kind's tile, a priority's
/// bars, a format's badge. `Room` keeps their place empty: « All » lines up with its values.
enum Lead {
    None,
    Room(f32),
    Kind(NoteKind),
    Priority(Priority),
    Badge(String, Color32),
}

/// A kind's tile in a line of the menu.
const TILE: f32 = 16.0;

/// A line of a group's menu: its box, then its words, its count at the right. Empty and not
/// ticked, it stays in its place but cannot be ticked.
struct Value<'a> {
    words: &'a str,
    author_id: &'a str,
    count: u32,
    lead: Lead,
    on: bool,
    /// « All »: one choice among the others, not one more of them.
    every: bool,
}

impl Value<'_> {
    /// Answers whether it was clicked; its id joins `entries`, which the arrows walk.
    fn show(self, ui: &mut Ui, entries: &mut Vec<Id>) -> bool {
        let p = palette(ui.ctx());
        let enabled = self.on || self.every || self.count > 0;
        let (on, label) = (self.on, self.words);
        let role = if self.every {
            Role::MenuItemRadio
        } else {
            Role::MenuItemCheckBox
        };
        let corner = CornerRadius::same(radius::CONTROL);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = interact(
            ui,
            vec2(ui.available_width(), VALUE_HEIGHT),
            sense,
            self.author_id,
            || WidgetInfo::selected(role, enabled, on, label),
            corner,
        );
        if enabled {
            entries.push(response.id);
        }
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        let rect = response.rect;
        let lit = if enabled {
            let focused = widgets::takes_keys(ui, &response);
            hovered(ui, &response).max(if focused { 1.0 } else { 0.0 })
        } else {
            0.0
        };
        if lit > 0.0 {
            ui.painter()
                .rect_filled(rect, corner, p.bg_3.gamma_multiply(lit));
        }
        let fade = |colour: Color32| {
            if enabled {
                colour
            } else {
                colour.gamma_multiply(0.5)
            }
        };
        let mut left = rect.left() + gap::CONTROLS;
        tick_box(ui, (left, rect.center().y), on, fade);
        left += BOX + gap::CONTROLS;
        paint_lead(ui, &self.lead, left, rect.center().y);
        left += lead_width(ui, &self.lead);
        let ink = fade(if on {
            p.amber_text
        } else {
            towards(p.text_1, p.text_0, lit)
        });
        let words = widgets::text(
            ui,
            self.words,
            font::META,
            400.0,
            FontFamily::Monospace,
            ink,
        );
        let named = words.size().x;
        let figure = self.count.to_string();
        let counted = count_size(ui, &figure).x;
        let at = (rect.right() - gap::CONTROLS - counted, rect.center().y);
        // A tag longer than the widest menu stops short of its count, named whole in its tooltip.
        let room = Rect::from_x_y_ranges(left..=at.0 - gap::SNUG, rect.y_range());
        ui.painter()
            .with_clip_rect(room.intersect(ui.clip_rect()))
            .galley(
                pos2(left, rect.center().y - words.size().y / 2.0),
                words,
                ink,
            );
        paint_count(ui, &figure, at, (on, enabled));
        widgets::menu_needs(
            ui,
            left - rect.left() + named + gap::GROUPS + counted + gap::CONTROLS,
        );
        let clicked = response.clicked();
        if named > room.width() {
            widgets::tooltip(response, label);
        }
        clicked
    }
}

/// The side of a value's box.
const BOX: f32 = 13.0;

/// Amber and checked when the value is on, an outline otherwise.
fn tick_box(ui: &Ui, (left, middle): (f32, f32), on: bool, fade: impl Fn(Color32) -> Color32) {
    let p = palette(ui.ctx());
    let rect = Rect::from_min_size(pos2(left, middle - BOX / 2.0), Vec2::splat(BOX));
    let corner = CornerRadius::same(radius::MARK);
    if on {
        ui.painter().rect_filled(rect, corner, fade(p.amber_fill));
        icons::paint(ui, rect.shrink(2.0), Icon::Check, fade(p.amber_ink));
    } else {
        ui.painter().rect_stroke(
            rect,
            corner,
            Stroke::new(1.5, fade(p.line)),
            StrokeKind::Inside,
        );
    }
}

fn count_galley(ui: &Ui, figure: &str, ink: Color32) -> std::sync::Arc<Galley> {
    widgets::text(
        ui,
        figure,
        font::CAPTION,
        400.0,
        FontFamily::Proportional,
        ink,
    )
}

fn count_size(ui: &Ui, figure: &str) -> Vec2 {
    count_galley(ui, figure, Color32::WHITE).size() + vec2(2.0 * gap::TIGHT, gap::LINE)
}

/// The count on a fill of its own: a tag ending in a digit does not run into it.
fn paint_count(ui: &Ui, figure: &str, (left, middle): (f32, f32), (on, enabled): (bool, bool)) {
    let p = palette(ui.ctx());
    let (fill, ink) = if on {
        (p.amber_fill.gamma_multiply(0.15), p.amber_text)
    } else {
        (p.bg_3, p.text_2)
    };
    let (fill, ink) = if enabled {
        (fill, ink)
    } else {
        (fill.gamma_multiply(0.5), ink.gamma_multiply(0.5))
    };
    let size = count_size(ui, figure);
    let rect = Rect::from_min_size(pos2(left, middle - size.y / 2.0), size);
    ui.painter()
        .rect_filled(rect, CornerRadius::same(u8::MAX), fill);
    let galley = count_galley(ui, figure, ink);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, ink);
}

fn lead_width(ui: &Ui, lead: &Lead) -> f32 {
    match lead {
        Lead::None => 0.0,
        Lead::Room(width) => width + gap::SNUG,
        Lead::Kind(_) => TILE + gap::SNUG,
        Lead::Priority(_) => BARS_WIDTH + gap::SNUG,
        Lead::Badge(words, _) => badge_size(ui, words).x + gap::SNUG,
    }
}

fn badge_size(ui: &Ui, words: &str) -> Vec2 {
    let galley = widgets::text(
        ui,
        words,
        font::BADGE,
        700.0,
        FontFamily::Monospace,
        Color32::WHITE,
    );
    galley.size() + vec2(12.0, 4.0)
}

fn paint_lead(ui: &Ui, lead: &Lead, left: f32, middle: f32) {
    let p = palette(ui.ctx());
    match lead {
        Lead::None | Lead::Room(_) => {}
        Lead::Kind(kind) => {
            let rect = Rect::from_min_size(pos2(left, middle - TILE / 2.0), Vec2::splat(TILE));
            crate::notes::ui::kind_tile(ui, rect, *kind);
        }
        Lead::Priority(priority) => {
            crate::notes::ui::paint_bars(ui, (left, middle + 5.0), *priority);
        }
        Lead::Badge(words, hue) => {
            let size = badge_size(ui, words);
            let rect = Rect::from_min_size(pos2(left, middle - size.y / 2.0), size);
            ui.painter().rect(
                rect,
                CornerRadius::same(radius::TAG),
                p.bg_3,
                Stroke::new(1.0, hue.gamma_multiply(0.4)),
                StrokeKind::Inside,
            );
            let galley = widgets::text(ui, words, font::BADGE, 700.0, FontFamily::Monospace, *hue);
            ui.painter().galley(
                pos2(left + gap::SNUG, middle - galley.size().y / 2.0),
                galley,
                *hue,
            );
        }
    }
}

fn total<T>(counts: &[FacetCount<T>]) -> u32 {
    counts.iter().map(|counted| counted.count).sum()
}

/// What a group's menu reads: the view, the values ticked, and how many notes the space holds.
type Counted<'a> = (&'a NotesView, &'a Facets, u32);

/// « All » at the head of a menu, the line under it: ticked while the group filters nothing.
fn all(
    ui: &mut Ui,
    (words, author_id, lead): (&str, &str, Lead),
    (count, on): (u32, bool),
    entries: &mut Vec<Id>,
) -> bool {
    let clicked = Value {
        words,
        author_id,
        count,
        lead,
        on,
        every: true,
    }
    .show(ui, entries);
    widgets::menu_line(ui);
    clicked
}

/// Each kind with what it holds in the space.
fn kinds(
    ui: &mut Ui,
    (view, facets, everything): Counted<'_>,
    language: Language,
    actions: &mut Actions,
) {
    let none = facets.kinds.is_empty();
    if everything == 0 && none {
        return;
    }
    let tr = |key| i18n::translate(language, key, &[]);
    let name = tr(keys::notes::KINDS);
    let ticked = facets.kinds.len();
    group(
        ui,
        (&name, "facet-menu-kind"),
        ticked,
        language,
        |ui, entries| {
            let every = tr(keys::notes::KIND_ALL);
            if all(
                ui,
                (&every, "kind-chip-all", Lead::Room(TILE)),
                (everything, none),
                entries,
            ) {
                press(actions, Facet::AllKinds);
            }
            for counted in &view.kind_counts {
                let words = tr(kind_key(counted.value));
                let author_id = format!("kind-chip-{}", counted.value.as_str());
                let value = Value {
                    words: &words,
                    author_id: &author_id,
                    count: counted.count,
                    lead: Lead::Kind(counted.value),
                    on: facets.kinds.contains(&counted.value),
                    every: false,
                };
                if value.show(ui, entries) {
                    press(actions, Facet::Kind(counted.value));
                }
            }
        },
    );
}

fn kind_key(kind: NoteKind) -> Words {
    match kind {
        NoteKind::Snippet => keys::notes::kind_plural::SNIPPET,
        NoteKind::Note => keys::notes::kind_plural::NOTE,
        NoteKind::Checklist => keys::notes::kind_plural::CHECKLIST,
        NoteKind::Calc => keys::notes::kind_plural::CALC,
        NoteKind::Drawing => keys::notes::kind_plural::DRAWING,
    }
}

/// The levels from the most pressing down; « none » is no value of its own, and the menu stays
/// away from a space where nothing has a priority.
fn priorities(
    ui: &mut Ui,
    (view, facets, everything): Counted<'_>,
    language: Language,
    actions: &mut Actions,
) {
    let none = facets.priorities.is_empty();
    let levels: Vec<&FacetCount<Priority>> = view
        .priority_counts
        .iter()
        .filter(|counted| counted.value != Priority::None)
        .rev()
        .collect();
    if none && levels.iter().all(|counted| counted.count == 0) {
        return;
    }
    let tr = |key| i18n::translate(language, key, &[]);
    let name = tr(keys::notes::PRIORITIES);
    let ticked = facets.priorities.len();
    group(
        ui,
        (&name, "facet-menu-priority"),
        ticked,
        language,
        |ui, entries| {
            let every = tr(keys::notes::PRIORITY_ALL);
            if all(
                ui,
                (&every, "priority-chip-all", Lead::Room(BARS_WIDTH)),
                (everything, none),
                entries,
            ) {
                press(actions, Facet::AllPriorities);
            }
            for counted in levels {
                let key = match counted.value {
                    Priority::Urgent => keys::notes::priority::URGENT,
                    Priority::High => keys::notes::priority::HIGH,
                    Priority::Medium => keys::notes::priority::MEDIUM,
                    Priority::Low | Priority::None => keys::notes::priority::LOW,
                };
                let words = tr(key);
                let author_id = format!("priority-chip-{}", counted.value.as_str());
                let value = Value {
                    words: &words,
                    author_id: &author_id,
                    count: counted.count,
                    lead: Lead::Priority(counted.value),
                    on: facets.priorities.contains(&counted.value),
                    every: false,
                };
                if value.show(ui, entries) {
                    press(actions, Facet::Priority(counted.value));
                }
            }
        },
    );
}

/// The space's tags with what each holds; they scroll, « Manage » stays under them.
fn tags(
    ui: &mut Ui,
    (view, facets, everything): Counted<'_>,
    language: Language,
    actions: &mut Actions,
) {
    if view.available_tags.is_empty() {
        return;
    }
    let tr = |key| i18n::translate(language, key, &[]);
    let name = tr(keys::notes::TAGS);
    let none = facets.tags.is_empty();
    let ticked = facets.tags.len();
    group(
        ui,
        (&name, "facet-menu-tag"),
        ticked,
        language,
        |ui, entries| {
            let every = tr(keys::notes::TAG_ALL);
            if all(
                ui,
                (&every, "tag-all", Lead::None),
                (everything, none),
                entries,
            ) {
                press(actions, Facet::AllTags);
            }
            egui::ScrollArea::vertical()
                .id_salt("tag-menu")
                .max_height(TAGS_HEIGHT)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for tag in &view.available_tags {
                        let count = view
                            .tag_counts
                            .iter()
                            .find(|counted| &counted.value == tag)
                            .map_or(0, |counted| counted.count);
                        let on = facets.tags.contains(tag);
                        let value = Value {
                            words: tag,
                            author_id: "tag-pill",
                            count,
                            lead: Lead::None,
                            on,
                            every: false,
                        };
                        if value.show(ui, entries) {
                            press(actions, Facet::Tag(tag.clone()));
                        }
                    }
                });
            widgets::menu_line(ui);
            // The library's tag manager: it acts on exactly the tags listed above.
            let manage = tr(keys::notes::MANAGE_TAGS);
            let entry = widgets::icon_entry(
                ui,
                (Icon::Pencil, None),
                &manage,
                "tag-manage",
                (false, false),
            );
            entries.push(entry.id);
            if entry.clicked() {
                ui.close();
                actions.push(Action::Notes(crate::notes::Action::Tags(
                    crate::notes::Tags::Open,
                )));
            }
        },
    );
}

/// Each format after its badge, which carries its hue: tinted amber when ticked, it would lose
/// the very clue it is known by, so the box and the words say it instead.
fn formats(
    ui: &mut Ui,
    (view, facets, everything): Counted<'_>,
    language: Language,
    actions: &mut Actions,
) {
    if view.available_languages.is_empty() {
        return;
    }
    let tr = |key| i18n::translate(language, key, &[]);
    let name = tr(keys::notes::LANGUAGES);
    let none = facets.languages.is_empty();
    let ticked = facets.languages.len();
    group(
        ui,
        (&name, "facet-menu-language"),
        ticked,
        language,
        |ui, entries| {
            let every = tr(keys::notes::LANGUAGE_ALL);
            if all(
                ui,
                (&every, "language-all", Lead::None),
                (everything, none),
                entries,
            ) {
                press(actions, Facet::AllLanguages);
            }
            for format in &view.available_languages {
                let count = view
                    .language_counts
                    .iter()
                    .find(|counted| counted.value == *format)
                    .map_or(0, |counted| counted.count);
                let hue = crate::notes::ui::language_hue(ui, *format);
                let badge = crate::notes::language::label(*format).to_owned();
                let value = Value {
                    words: crate::notes::language::name(*format),
                    author_id: "language-chip",
                    count,
                    lead: Lead::Badge(badge, hue),
                    on: facets.languages.contains(format),
                    every: false,
                };
                if value.show(ui, entries) {
                    press(actions, Facet::Language(*format));
                }
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use engine::notes::kind::NoteKind;
    use engine::notes::model::NotePatch;

    use crate::notes::bench::{Bench, area, cards, click_id, names, settle};
    use crate::testing;

    /// A tagged snippet, a Note, a plain snippet; the band open.
    fn three() -> Harness<'static, Bench> {
        let (backend, profile) = testing::unlocked();
        let tagged = testing::note(&backend, "tagged").id.clone();
        let prose = testing::note(&backend, "prose").id.clone();
        testing::note(&backend, "plain");
        let patch = |tags: Option<Vec<String>>, kind: Option<NoteKind>| NotePatch {
            tags,
            kind,
            ..NotePatch::default()
        };
        let (ops, note) = (
            patch(Some(vec!["ops".into()]), None),
            patch(None, Some(NoteKind::Note)),
        );
        engine::db::run_here(backend.engine(), move |engine| {
            engine::notes::update_note(engine, &tagged, &ops)?;
            engine::notes::update_note(engine, &prose, &note)
        })
        .unwrap();
        let mut harness = area(backend, profile);
        click_id(&mut harness, "facets-toggle");
        harness
    }

    fn has(harness: &Harness<'_, Bench>, author_id: &str) -> bool {
        harness
            .query_by(|node| node.author_id() == Some(author_id))
            .is_some()
    }

    fn rect_of(harness: &Harness<'_, Bench>, author_id: &str) -> egui::Rect {
        harness
            .get_by(|node| node.author_id() == Some(author_id))
            .rect()
    }

    /// The words painted inside `within`, and where each stands.
    fn painted(harness: &Harness<'_, Bench>, within: egui::Rect) -> Vec<(String, egui::Rect)> {
        let shapes = &harness.output().shapes;
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    let rect = text.galley.rect.translate(text.pos.to_vec2());
                    within
                        .contains_rect(rect)
                        .then(|| (text.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect()
    }

    fn count_in(harness: &Harness<'_, Bench>, author_id: &str) -> Vec<String> {
        harness
            .query_all_by(|node| node.author_id() == Some(author_id))
            .map(|node| {
                let words = painted(harness, node.rect());
                words
                    .last()
                    .map(|(text, _)| text.clone())
                    .unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn type_lists_its_six_values_with_the_spaces_counts() {
        let mut harness = three();
        assert!(!has(&harness, "kind-chip-all"), "closed until asked");

        click_id(&mut harness, "facet-menu-kind");

        let values: Vec<String> = ["all", "snippet", "note", "checklist", "calc", "drawing"]
            .iter()
            .flat_map(|kind| names(&harness, &format!("kind-chip-{kind}")))
            .collect();
        assert_eq!(
            values,
            [
                "All",
                "Snippets",
                "Notes",
                "Tasks",
                "Calculations",
                "Drawings"
            ]
        );
        assert_eq!(count_in(&harness, "kind-chip-all"), ["3"]);
        assert_eq!(count_in(&harness, "kind-chip-snippet"), ["2"]);
        assert_eq!(count_in(&harness, "kind-chip-note"), ["1"]);
        let empty = harness.get_by(|node| node.author_id() == Some("kind-chip-calc"));
        assert!(empty.accesskit_node().is_disabled(), "nothing to tick");
    }

    #[test]
    fn a_ticked_kind_narrows_the_cards_and_all_gives_them_back() {
        let mut harness = three();
        click_id(&mut harness, "facet-menu-kind");
        click_id(&mut harness, "kind-chip-note");

        assert_eq!(cards(&harness), 1);
        assert!(
            harness
                .state()
                .state
                .notes_query
                .facets()
                .kinds
                .contains(&NoteKind::Note)
        );
        assert!(
            has(&harness, "kind-chip-all"),
            "the menu stays open on a tick"
        );
        let toggle = harness.get_by(|node| node.author_id() == Some("facets-toggle"));
        assert!(
            toggle.accesskit_node().is_disabled(),
            "it holds open while a value is ticked"
        );
        let menu = harness.get_by(|node| node.author_id() == Some("facet-menu-kind"));
        assert_eq!(
            menu.accesskit_node().label().as_deref(),
            Some("Type, 1 ticked")
        );

        click_id(&mut harness, "kind-chip-all");

        assert_eq!(cards(&harness), 3);
        assert!(!has(&harness, "facets-count"));
    }

    #[test]
    fn a_tag_narrows_and_one_click_clears_it_with_the_search() {
        let mut harness = three();
        click_id(&mut harness, "facet-menu-tag");
        click_id(&mut harness, "tag-pill");
        assert_eq!(cards(&harness), 1);
        harness.key_press(egui::Key::Escape);
        settle(&mut harness);

        click_id(&mut harness, "clear-filters");

        assert_eq!(cards(&harness), 3);
        assert!(!has(&harness, "clear-filters"));
    }

    #[test]
    fn manage_at_the_foot_of_the_tags_opens_the_tag_manager() {
        let mut harness = three();
        click_id(&mut harness, "facet-menu-tag");
        click_id(&mut harness, "tag-manage");

        assert!(harness.state().state.tags.is_open());
        assert!(!has(&harness, "tag-all"), "the menu closed behind it");
    }

    #[test]
    fn escape_closes_the_menu_before_anything_else() {
        let mut harness = three();
        click_id(&mut harness, "facet-menu-kind");
        click_id(&mut harness, "kind-chip-snippet");
        assert_eq!(cards(&harness), 2);

        harness.key_press(egui::Key::Escape);
        settle(&mut harness);
        assert!(!has(&harness, "kind-chip-all"), "the menu closed");
        assert_eq!(cards(&harness), 2, "the value stays ticked");
        assert!(
            harness
                .get_by(|node| node.author_id() == Some("facet-menu-kind"))
                .is_focused(),
            "the focus is back on the group's control"
        );

        harness.key_press(egui::Key::Escape);
        settle(&mut harness);
        assert_eq!(cards(&harness), 3, "then it falls through, as before");
    }

    #[test]
    fn the_keys_open_a_menu_walk_it_and_tick() {
        let mut harness = three();
        harness
            .get_by(|node| node.author_id() == Some("facet-menu-kind"))
            .focus();
        settle(&mut harness);

        harness.key_press(egui::Key::Space);
        settle(&mut harness);
        assert!(
            harness
                .get_by(|node| node.author_id() == Some("kind-chip-all"))
                .is_focused(),
            "the first value takes the focus"
        );
        harness.key_press(egui::Key::ArrowDown);
        settle(&mut harness);
        harness.key_press(egui::Key::Space);
        settle(&mut harness);

        assert_eq!(cards(&harness), 2, "Space ticked the snippets");
    }

    #[test]
    fn folded_the_band_is_gone() {
        let mut harness = three();
        click_id(&mut harness, "facets-toggle");
        assert!(!has(&harness, "facet-menu-kind"));
    }

    /// Every control of the band on one line, inside the area, a value of each group ticked.
    fn one_line(harness: &Harness<'_, Bench>) {
        let ids = [
            "facet-menu-kind",
            "facet-menu-tag",
            "facet-menu-language",
            "clear-filters",
        ];
        let rects: Vec<egui::Rect> = ids.iter().map(|id| rect_of(harness, id)).collect();
        let middle = rects[0].center().y;
        let width = harness.ctx.content_rect().width();
        for (id, rect) in ids.iter().zip(&rects) {
            assert!((rect.center().y - middle).abs() < 1.0, "{id} {rect:?}");
            assert!(rect.right() <= width, "{id} runs past {width}: {rect:?}");
            assert!(
                rect.width() >= 24.0 && rect.height() >= 24.0,
                "{id} {rect:?}"
            );
        }
    }

    #[test]
    fn the_band_is_one_line_at_1100_and_at_640() {
        let mut harness = three();
        for (menu, value) in [
            ("facet-menu-kind", "kind-chip-snippet"),
            ("facet-menu-tag", "tag-pill"),
            ("facet-menu-language", "language-chip"),
        ] {
            click_id(&mut harness, menu);
            click_id(&mut harness, value);
            harness.key_press(egui::Key::Escape);
            settle(&mut harness);
        }
        one_line(&harness);

        harness.set_size(egui::vec2(640.0, 700.0));
        settle(&mut harness);
        one_line(&harness);
    }

    #[test]
    fn a_tag_is_named_alone_and_its_count_stands_apart_in_a_badge() {
        let (backend, profile) = testing::unlocked();
        let ids: Vec<String> = (0..4)
            .map(|n| testing::note(&backend, &format!("v2 n°{n}")).id.clone())
            .collect();
        let tagged = NotePatch {
            tags: Some(vec!["v2".into()]),
            ..NotePatch::default()
        };
        engine::db::run_here(backend.engine(), move |engine| {
            for id in &ids {
                engine::notes::update_note(engine, id, &tagged)?;
            }
            Ok::<_, engine::error::AppError>(())
        })
        .unwrap();
        let mut harness = area(backend, profile);
        click_id(&mut harness, "facets-toggle");
        click_id(&mut harness, "facet-menu-tag");

        let pill = harness.get_by(|node| node.author_id() == Some("tag-pill"));
        assert_eq!(
            pill.accesskit_node().label().as_deref(),
            Some("v2"),
            "the count stays out"
        );
        let words = painted(&harness, pill.rect());
        assert!(
            words.iter().all(|(text, _)| !text.starts_with('#')),
            "{words:?}"
        );
        let rect_of = |text: &str| {
            words
                .iter()
                .find(|(painted, _)| painted == text)
                .unwrap_or_else(|| panic!("{text} in {words:?}"))
                .1
        };
        let (name, count) = (rect_of("v2"), rect_of("4"));
        let p = crate::theme::palette(&harness.ctx);
        let badge = harness
            .output()
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape)
                    if shape.fill == p.bg_3
                        && shape.rect.contains_rect(count)
                        && shape.rect.width() < pill.rect().width() / 2.0 =>
                {
                    Some(shape.rect)
                }
                _ => None,
            });
        let badge = badge.expect("the count sits on a badge of its own");
        assert!(badge.left() > name.right(), "{name:?} {badge:?}");
    }

    /// Two notes of one tag, language and level each, and one with none; the band open.
    fn faceted() -> Harness<'static, Bench> {
        use engine::notes::language::Language;
        use engine::notes::priority::Priority;

        let (backend, profile) = testing::unlocked();
        for (title, tag, language, priority) in [
            ("a", "ops", Language::Sh, Priority::High),
            ("b", "ops", Language::Sh, Priority::High),
            ("c", "db", Language::Sql, Priority::Low),
        ] {
            let id = testing::note(&backend, title).id.clone();
            let patch = NotePatch {
                tags: Some(vec![tag.to_owned()]),
                language: Some(language),
                ..NotePatch::default()
            };
            engine::db::run_here(backend.engine(), move |engine| {
                engine::notes::update_note(engine, &id, &patch)?;
                engine::notes::set_priority(engine, &[id], priority)
            })
            .unwrap();
        }
        testing::note(&backend, "bare");
        let mut harness = area(backend, profile);
        click_id(&mut harness, "facets-toggle");
        harness
    }

    /// A value narrows, the two of a group widen, « All » gives every card back.
    #[test]
    fn each_group_narrows_by_its_values_and_all_undoes_it() {
        for (menu, values, every) in [
            (
                "facet-menu-priority",
                "priority-chip-high",
                "priority-chip-all",
            ),
            ("facet-menu-tag", "tag-pill", "tag-all"),
            ("facet-menu-language", "language-chip", "language-all"),
        ] {
            let mut harness = faceted();
            assert_eq!(cards(&harness), 4);
            click_id(&mut harness, menu);
            let value = harness
                .query_all_by(|node| node.author_id() == Some(values))
                .last()
                .unwrap();
            value.click();
            settle(&mut harness);
            let narrowed = cards(&harness);
            assert!(narrowed == 1 || narrowed == 2, "{menu}: {narrowed}");
            assert!(has(&harness, every), "{menu} stays open");

            click_id(&mut harness, every);
            assert_eq!(cards(&harness), 4, "{menu}");
        }
    }

    #[test]
    fn two_levels_ticked_show_the_notes_of_either() {
        let mut harness = faceted();
        click_id(&mut harness, "facet-menu-priority");
        click_id(&mut harness, "priority-chip-high");
        assert_eq!(cards(&harness), 2);
        click_id(&mut harness, "priority-chip-low");
        assert_eq!(cards(&harness), 3);
        click_id(&mut harness, "priority-chip-high");
        assert_eq!(cards(&harness), 1);
    }

    /// From the most pressing, each with its count; « none » is no level.
    #[test]
    fn the_levels_go_from_the_most_pressing_down() {
        let mut harness = faceted();
        click_id(&mut harness, "facet-menu-priority");
        let levels: Vec<String> = harness
            .query_all_by(|node| {
                node.author_id()
                    .is_some_and(|id| id.starts_with("priority-chip-"))
            })
            .filter_map(|node| node.accesskit_node().author_id().map(str::to_owned))
            .collect();

        assert_eq!(
            levels,
            [
                "priority-chip-all",
                "priority-chip-urgent",
                "priority-chip-high",
                "priority-chip-medium",
                "priority-chip-low",
            ]
        );
    }

    /// Nothing to narrow by, nothing offered.
    #[test]
    fn a_group_with_no_value_is_not_offered() {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "bare");
        let mut harness = area(backend, profile);
        click_id(&mut harness, "facets-toggle");

        assert!(has(&harness, "facet-menu-kind"));
        assert!(!has(&harness, "facet-menu-priority") && !has(&harness, "facet-menu-tag"));
    }

    #[test]
    fn the_arrows_walk_a_menu_up_as_well_as_down() {
        let mut harness = faceted();
        click_id(&mut harness, "facet-menu-kind");
        let focused = |harness: &Harness<'_, Bench>| {
            harness
                .query_all_by(|node| {
                    node.author_id()
                        .is_some_and(|id| id.starts_with("kind-chip-"))
                })
                .position(|node| node.is_focused())
        };
        harness.key_press(egui::Key::ArrowDown);
        settle(&mut harness);
        harness.key_press(egui::Key::ArrowDown);
        settle(&mut harness);
        let down = focused(&harness).unwrap();
        harness.key_press(egui::Key::ArrowUp);
        settle(&mut harness);

        assert_eq!(focused(&harness), Some(down - 1));
    }
}
