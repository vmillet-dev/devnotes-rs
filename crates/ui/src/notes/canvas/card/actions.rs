//! What a card offers under the pointer: its box, copy, and the ⋯ of its menu — open, pin, priority ›,
//! copy, duplicate, move to another place, delete in two steps. A pill over the card's bottom
//! edge, clear of its footer and costing it no room.

use crate::theme::tokens::{gap, radius};
use egui::{
    CornerRadius, Id, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Stroke, Ui, Vec2, pos2,
};
use engine::notes::kind::NoteKind;
use engine::notes::model::DisplayNote;
use engine::notes::priority::Priority;
use i18n::keys;

use super::Context;
use crate::action::{Action, Actions};
use crate::notes::Action as Asked;
use crate::notes::destinations::{self, Destination, Moving};
use crate::theme::icons::Icon;
use crate::theme::palette;
use crate::widgets::{self, IconButton, MIN_TARGET};

const LEVELS: [Priority; 5] = [
    Priority::None,
    Priority::Low,
    Priority::Medium,
    Priority::High,
    Priority::Urgent,
];

fn push(actions: &mut Actions, action: Asked) {
    actions.push(Action::Notes(action));
}

/// Shown while the pointer is on the card or the pill, or its menu is open.
pub(super) fn show(
    ui: &mut Ui,
    card: Rect,
    note: &DisplayNote,
    context: &Context<'_>,
    actions: &mut Actions,
) {
    let ctx = ui.ctx().clone();
    let here = Id::unique("note-card-actions").with(&note.id);
    let (drawn, open) = ctx.data(|data| data.get_temp::<(Rect, bool)>(here)).unzip();
    // Copy, but for a drawing; the ⋯. The card's box is in its top band.
    let copies = note.kind != NoteKind::Drawing;
    let buttons = 1.0 + f32::from(u8::from(copies));
    let width = buttons * MIN_TARGET + (buttons - 1.0) * 6.0 + 10.0;
    // Over the bottom edge, ending short of the next row.
    let pill = Rect::from_min_size(
        pos2(card.right() - 12.0 - width, card.bottom() - MIN_TARGET),
        Vec2::new(width, MIN_TARGET + 8.0),
    );
    // Where it was drawn last: the pointer on its way to a button stays on the pill.
    let pointed = ui.rect_contains_pointer(card) || ui.rect_contains_pointer(drawn.unwrap_or(pill));
    if !(pointed || open.unwrap_or(false)) {
        return;
    }
    let p = palette(&ctx);
    let language = context.language;
    let tr = |key| i18n::translate(language, key, &[]);
    let title = if note.title.is_empty() {
        tr(keys::notes::UNTITLED)
    } else {
        note.title.clone()
    };
    // ⚠️ In the card's own layer, drawn after its click surface: a pill in an area above it
    // lost its clicks to that surface.
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(pill).id_salt(here));
    let shown = egui::Frame::new()
        .fill(p.bg_2)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(radius::MENU))
        .inner_margin(gap::margin(gap::TIGHT, gap::TIGHT))
        .show(&mut ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap::SNUG;
                // A note with fields asks for them before it is copied.
                let (icon, key, author_id) = if note.placeholders.is_empty() {
                    (Icon::Copy, keys::notes::COPY_CONTENT, "note-card-copy")
                } else {
                    (Icon::Zap, keys::placeholders::TITLE, "note-card-fill")
                };
                if copies
                    && IconButton::new(icon, &tr(key), author_id)
                        .show(ui)
                        .clicked()
                {
                    push(actions, Asked::Copy(note.id.clone()));
                }
                let label = i18n::translate(
                    language,
                    keys::notes::NOTE_OPTIONS_LABEL,
                    &[("title", title.as_str().into())],
                );
                let trigger = IconButton::new(Icon::Ellipsis, &label, "note-card-menu").show(ui);
                menu(ui, &trigger, note, context, actions);
                Popup::is_id_open(ui.ctx(), Popup::default_response_id(&trigger))
            })
            .inner
        });
    let open = shown.inner;
    let drawn = shown.response.rect;
    ctx.data_mut(|data| data.insert_temp(here, (drawn, open)));
}

fn menu(
    ui: &Ui,
    trigger: &Response,
    note: &DisplayNote,
    context: &Context<'_>,
    actions: &mut Actions,
) {
    let language = context.language;
    let tr = |key| i18n::translate(language, key, &[]);
    let armed_id = trigger.id.with("armed");
    let armed = ui
        .data(|data| data.get_temp::<bool>(armed_id))
        .unwrap_or(false);
    // The places take the entries' room: the menu keeps its size whatever the folders are.
    let moving_id = trigger.id.with("moving");
    let moving = ui
        .data(|data| data.get_temp::<bool>(moving_id))
        .unwrap_or(false);
    let shown = Popup::menu(trigger)
        .frame(widgets::menu_frame(ui.ctx()))
        .align(RectAlign::BOTTOM_END)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            if moving {
                return places(ui, note, context, actions);
            }
            widgets::fitted_menu(ui, 0.0, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let id = note.id.clone();
                first_entries(ui, note, language, actions);
                let label = tr(keys::notes::MOVE_TO);
                let about = (Icon::Folder, None);
                let plain = (false, false);
                if widgets::icon_entry(ui, about, &label, "note-card-move", plain).clicked() {
                    ui.data_mut(|data| data.insert_temp(moving_id, true));
                }
                widgets::menu_line(ui);
                let delete = tr(if armed {
                    keys::editor::DELETE_CONFIRM
                } else {
                    keys::editor::DELETE
                });
                let about = (Icon::Trash, None);
                let deleted =
                    widgets::icon_entry(ui, about, &delete, "note-card-delete", (true, false));
                if deleted.clicked() {
                    if armed {
                        push(actions, Asked::Delete(id));
                        ui.close();
                    } else {
                        ui.data_mut(|data| data.insert_temp(armed_id, true));
                    }
                }
            });
        });
    // Folded with the menu: the next opening starts on its entries, unarmed.
    if shown.is_none() && (armed || moving) {
        ui.data_mut(|data| {
            data.insert_temp(armed_id, false);
            data.insert_temp(moving_id, false);
        });
    }
}

fn places(ui: &mut Ui, note: &DisplayNote, context: &Context<'_>, actions: &mut Actions) {
    let here = match &note.folder_id {
        Some(folder) => Destination::Folder(folder.clone()),
        None => Destination::Space(note.space_id.clone()),
    };
    let moving = Moving {
        spaces: context.library.spaces(),
        folders: context.folders.list(),
        recent: context.recent_moves,
        home: Some(&note.space_id),
        here: Some(here),
        filed: note.folder_id.is_some(),
        language: context.language,
    };
    if let Some(to) = destinations::picker(ui, &moving, "note-card-move") {
        let id = note.id.clone();
        push(actions, Asked::MoveTo { id, to });
    }
}

/// Open, pin, priority, copy, duplicate: what is the note's own.
fn first_entries(ui: &mut Ui, note: &DisplayNote, language: i18n::Language, actions: &mut Actions) {
    let tr = |key| i18n::translate(language, key, &[]);
    let id = note.id.clone();
    let plain = (false, false);
    let open = (Icon::ArrowUpRight, None);
    if widgets::icon_entry(
        ui,
        open,
        &tr(keys::notes::OPEN_NOTE),
        "note-card-open-menu",
        plain,
    )
    .clicked()
    {
        push(actions, Asked::OpenNote(id.clone()));
        ui.close();
    }
    // What the entry does, not the state the note is in.
    let pin = tr(if note.pinned {
        keys::selection::UNPIN
    } else {
        keys::editor::PIN
    });
    let p = palette(ui.ctx());
    let mark = if note.pinned {
        (Icon::PinFilled, Some(p.red))
    } else {
        (Icon::Pin, None)
    };
    if widgets::icon_entry(ui, mark, &pin, "note-card-pin-toggle", plain).clicked() {
        push(
            actions,
            Asked::Pin {
                id: id.clone(),
                pinned: !note.pinned,
            },
        );
        ui.close();
    }
    priority(ui, note, language, actions);
    if note.kind != NoteKind::Drawing
        && widgets::icon_entry(
            ui,
            (Icon::Copy, None),
            &tr(keys::notes::COPY),
            "note-card-copy-menu",
            plain,
        )
        .clicked()
    {
        push(actions, Asked::Copy(id.clone()));
        ui.close();
    }
    if widgets::icon_entry(
        ui,
        (Icon::CopyPlus, None),
        &tr(keys::notes::DUPLICATE),
        "note-card-duplicate",
        plain,
    )
    .clicked()
    {
        let copy = if note.title.is_empty() {
            String::new()
        } else {
            i18n::translate(
                language,
                keys::notes::COPY_TITLE,
                &[("title", note.title.as_str().into())],
            )
        };
        push(
            actions,
            Asked::Duplicate {
                id: id.clone(),
                title: copy,
            },
        );
        ui.close();
    }
}

/// « Priority › », its five levels to the side, the note's ticked.
fn priority(ui: &mut Ui, note: &DisplayNote, language: i18n::Language, actions: &mut Actions) {
    let label = i18n::translate(language, keys::notes::PRIORITY_LABEL, &[]);
    let about = (Icon::Flag, None);
    let parent = widgets::icon_entry(ui, about, &label, "note-card-priority", (false, true));
    let picked = widgets::sub_menu(ui, &parent, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut ids = Vec::new();
        let mut picked = None;
        for level in LEVELS {
            let name = i18n::translate(language, level_key(level), &[]);
            let on = level == note.priority;
            let entry =
                widgets::menu_entry(ui, &name, "note-card-priority-level", false, on, false);
            ids.push(entry.id);
            if entry.clicked() {
                picked = Some(level);
            }
        }
        widgets::menu_arrows(ui, &ids);
        picked
    });
    let Some(level) = picked.flatten() else {
        return;
    };
    if level != note.priority {
        push(
            actions,
            Asked::Prioritise {
                id: note.id.clone(),
                priority: level,
            },
        );
    }
    ui.close();
}

fn level_key(level: Priority) -> i18n::Key {
    match level {
        Priority::None => keys::notes::priority::NONE,
        Priority::Low => keys::notes::priority::LOW,
        Priority::Medium => keys::notes::priority::MEDIUM,
        Priority::High => keys::notes::priority::HIGH,
        Priority::Urgent => keys::notes::priority::URGENT,
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use engine::notes::model::DisplayNote;
    use engine::notes::priority::Priority;

    use crate::notes::bench::{Bench, area, cards, click, click_id, folder, settle, space};
    use crate::testing;

    fn stored(harness: &Harness<'_, Bench>, id: &str) -> DisplayNote {
        let id = id.to_owned();
        engine::db::run_here(harness.state().backend.engine(), move |engine| {
            engine::notes::get_note(engine, &id)
        })
        .unwrap()
    }

    /// The pill shows under the pointer: the menu opens from it.
    fn open_menu(harness: &mut Harness<'_, Bench>) {
        harness
            .get_by(|node| node.author_id() == Some("note-card-open"))
            .hover();
        settle(harness);
        click_id(harness, "note-card-menu");
    }

    #[test]
    fn the_menu_pins_and_sets_a_priority() {
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "psql").id.clone();
        let mut harness = area(backend, profile);

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-pin-toggle");
        assert!(stored(&harness, &id).pinned);

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-priority");
        click(&mut harness, "note-card-priority-level", "Urgent");
        assert_eq!(stored(&harness, &id).priority, Priority::Urgent);
    }

    #[test]
    fn deleting_from_the_menu_takes_two_clicks() {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "psql");
        let mut harness = area(backend, profile);

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-delete");
        assert_eq!(cards(&harness), 1);
        let armed = harness
            .get_by(|node| node.author_id() == Some("note-card-delete"))
            .accesskit_node()
            .label()
            .unwrap_or_default();
        assert_eq!(armed, "Confirm?");
        click_id(&mut harness, "note-card-delete");

        assert_eq!(cards(&harness), 0);
    }

    #[test]
    fn a_note_is_filed_then_moved_to_another_space() {
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "psql").id.clone();
        let spaces = engine::db::run_here(backend.engine(), engine::spaces::list_spaces).unwrap();
        let runbooks = folder(&backend, &spaces[0], None, "Runbooks");
        let work = space(&backend, "Work");
        let mut harness = area(backend, profile);

        let home = format!("{} › Runbooks", spaces_name(&harness, 0));
        open_menu(&mut harness);
        click_id(&mut harness, "note-card-move");
        click(&mut harness, "note-card-move-place", &home);
        assert_eq!(stored(&harness, &id).folder_id, Some(runbooks.id));

        open_menu(&mut harness);
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("note-card-move-filter"))
                .is_none(),
            "the menu opens on its entries again"
        );
        click_id(&mut harness, "note-card-move");
        click(&mut harness, "note-card-move-place", "Work");
        let moved = stored(&harness, &id);
        assert_eq!(moved.space_id, work.id);
        assert_eq!(moved.folder_id, None);
    }

    fn spaces_name(harness: &Harness<'_, Bench>, at: usize) -> String {
        let backend = &harness.state().backend;
        let spaces = engine::db::run_here(backend.engine(), engine::spaces::list_spaces).unwrap();
        spaces[at].name.clone()
    }

    #[test]
    fn a_note_goes_straight_to_a_folder_of_another_space_and_the_place_is_offered_again() {
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "psql").id.clone();
        let work = space(&backend, "Work");
        let scripts = folder(&backend, &work, None, "Scripts");
        let mut harness = area(backend, profile);

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-move");
        click(&mut harness, "note-card-move-place", "Work › Scripts");
        let moved = stored(&harness, &id);
        assert_eq!(
            (moved.space_id.clone(), moved.folder_id.clone()),
            (work.id, Some(scripts.id))
        );

        let offered = |harness: &Harness<'_, Bench>| -> Vec<String> {
            harness
                .query_all_by(|node| node.author_id() == Some("note-card-move-place"))
                .map(|node| node.accesskit_node().label().unwrap_or_default())
                .collect()
        };
        open_menu(&mut harness);
        click_id(&mut harness, "note-card-move");
        let first = offered(&harness);
        assert_eq!(first[0], "No folder");
        assert_eq!(
            first[1], "Work",
            "its own space first, the place it is in not again"
        );
        click(&mut harness, "note-card-move-place", "No folder");
        assert_eq!(stored(&harness, &id).folder_id, None);

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-move");
        assert_eq!(offered(&harness)[0], "Work › Scripts", "the last one used");

        // The filter has the keys: typed, walked, picked.
        harness.event(egui::Event::Text("scri".to_owned()));
        settle(&mut harness);
        assert_eq!(offered(&harness), ["Work › Scripts"]);
        harness.key_press(egui::Key::Enter);
        settle(&mut harness);
        assert!(stored(&harness, &id).folder_id.is_some());
    }

    #[test]
    fn with_many_folders_the_menu_keeps_its_size() {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "psql");
        let spaces = engine::db::run_here(backend.engine(), engine::spaces::list_spaces).unwrap();
        for at in 0..300 {
            folder(
                &backend,
                &spaces[0],
                None,
                &format!("A folder of a long name, number {at}"),
            );
        }
        let mut harness = area(backend, profile);

        open_menu(&mut harness);
        let last = |harness: &Harness<'_, Bench>, id| {
            let rects = harness.query_all_by(|node| node.author_id() == Some(id));
            rects.map(|node| node.rect().bottom()).fold(0.0, f32::max)
        };
        let height = last(&harness, "note-card-delete")
            - harness
                .get_by(|node| node.author_id() == Some("note-card-open-menu"))
                .rect()
                .top();
        assert!(height < 300.0, "{height}");
        click_id(&mut harness, "note-card-move");
        let filter = harness.get_by(|node| node.author_id() == Some("note-card-move-filter"));
        let height = last(&harness, "note-card-move-place") - filter.rect().top();
        assert!(height < 300.0, "{height}");
    }

    #[test]
    fn a_copy_opens_in_the_editor_under_its_own_title() {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "psql");
        let mut harness = area(backend, profile);

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-duplicate");

        // The editor opened on the copy may cover the cards: the view counts them.
        let view = harness.state().state.notes_query.view().unwrap();
        assert_eq!(view.cards().count(), 2);
        let opened = harness.state().state.editor.opened().unwrap();
        assert_eq!(opened.note().unwrap().title, "psql (copy)");
    }

    #[test]
    fn copying_reads_the_note_whole_and_says_so() {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "psql");
        let mut harness = area(backend, profile);

        harness
            .get_by(|node| node.author_id() == Some("note-card-open"))
            .hover();
        settle(&mut harness);
        click_id(&mut harness, "note-card-copy");

        let (_, said) = harness.state().state.status.latest().unwrap();
        assert_eq!(said.key, i18n::keys::notes::COPIED_NOTE);
    }

    #[test]
    fn the_menu_opens_the_note_and_copies_it() {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "psql");
        let mut harness = area(backend, profile);
        open_menu(&mut harness);
        click_id(&mut harness, "note-card-copy-menu");
        crate::notes::bench::until(&mut harness, "it is copied", |harness| {
            harness.state().state.status.latest().is_some()
        });

        open_menu(&mut harness);
        click_id(&mut harness, "note-card-open-menu");
        assert!(harness.state().state.editor.is_open());
    }

    /// A copy of a note with no title has none either, and its options still say whose they are.
    #[test]
    fn a_note_with_no_title_is_duplicated_without_one() {
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "psql").id.clone();
        let patch = engine::notes::model::NotePatch {
            title: Some(String::new()),
            content: Some("select 1".to_owned()),
            ..Default::default()
        };
        engine::db::run_here(backend.engine(), move |engine| {
            engine::notes::update_note(engine, &id, &patch)
        })
        .unwrap();
        let mut harness = area(backend, profile);
        open_menu(&mut harness);
        let menu = harness.get_by(|node| node.author_id() == Some("note-card-menu"));
        assert!(
            menu.accesskit_node()
                .label()
                .unwrap_or_default()
                .contains("Untitled")
        );
        click_id(&mut harness, "note-card-duplicate");

        let view = harness.state().state.notes_query.view().unwrap();
        let titles: Vec<&str> = view.cards().map(|card| card.title.as_str()).collect();
        assert_eq!(titles, ["", ""]);
    }
}
