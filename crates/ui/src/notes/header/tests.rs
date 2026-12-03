//! The header over a real core: what it asks changes what the canvas shows.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use engine::notes::model::NotePatch;
use engine::notes::view::{Grouping, SortKey};

use crate::notes::bench::{Bench, area, cards, click, click_id, remembered, settle, until};
use crate::state::notes_query::{
    ARRANGEMENT_KEY, Arrangement, DIRECTIONS, SORT_KEYS, natural_order,
};
use crate::testing;

fn headings(harness: &egui_kittest::Harness<'_, crate::notes::bench::Bench>) -> usize {
    harness
        .query_all_by(|node| node.author_id() == Some("note-section"))
        .count()
}

#[test]
fn a_search_narrows_the_canvas_once_the_keys_rest_and_its_cross_empties_it() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "psql prod");
    testing::note(&backend, "curl health");
    let mut harness = area(backend, profile);

    click_id(&mut harness, "search-input");
    harness
        .get_by(|node| node.author_id() == Some("search-input"))
        .type_text("PSQL");
    until(&mut harness, "the search narrowed the canvas", |harness| {
        cards(harness) == 1
    });

    let matched = harness
        .get_by(|node| node.author_id() == Some("search-matched"))
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert_eq!(matched, "1 result");
    click_id(&mut harness, "search-clear");
    assert_eq!(cards(&harness), 2);
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("search-matched"))
            .is_none()
    );
}

#[test]
fn nothing_found_is_still_a_count() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "psql prod");
    let mut harness = area(backend, profile);

    click_id(&mut harness, "search-input");
    harness
        .get_by(|node| node.author_id() == Some("search-input"))
        .type_text("nothing matches this");
    until(&mut harness, "the canvas says nothing matches", |harness| {
        harness
            .query_by(|node| node.author_id() == Some("canvas-no-results"))
            .is_some()
    });

    let matched = harness
        .get_by(|node| node.author_id() == Some("search-matched"))
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert_eq!(matched, "no results");
}

#[test]
fn the_quick_filter_keeps_the_pinned_notes() {
    let (backend, profile) = testing::unlocked();
    let pinned = testing::note(&backend, "pinned").id.clone();
    testing::note(&backend, "loose");
    let patch = NotePatch {
        pinned: Some(true),
        ..NotePatch::default()
    };
    engine::db::run_here(backend.engine(), move |engine| {
        engine::notes::update_note(engine, &pinned, &patch)
    })
    .unwrap();
    let mut harness = area(backend, profile);
    assert_eq!(cards(&harness), 2);

    click(&mut harness, "quick-filter-1", "Pinned");
    assert_eq!(cards(&harness), 1);
    click(&mut harness, "quick-filter-0", "All");
    assert_eq!(cards(&harness), 2);
}

#[test]
fn a_grouping_chosen_lays_the_canvas_out_and_is_the_librarys() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "psql prod");
    let mut harness = area(backend, profile);
    assert_eq!(headings(&harness), 2);

    click_id(&mut harness, "sort-trigger");
    click(&mut harness, "sort-grouping", "No grouping");

    assert!(headings(&harness) < 2);
    // The menu stays open: order, direction and grouping are set together.
    harness.get_by(|node| node.author_id() == Some("sort-pinned-first"));
    let mut stored = crate::services::preferences::Preferences::default();
    stored.set(
        ARRANGEMENT_KEY,
        &remembered(&harness, ARRANGEMENT_KEY).unwrap(),
    );
    assert_eq!(Arrangement::read(&stored).grouping, Grouping::None);
}

#[test]
fn ctrl_k_puts_the_caret_in_the_search() {
    let (backend, profile) = testing::unlocked();
    let mut harness = area(backend, profile);

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    settle(&mut harness);

    assert!(
        harness
            .get_by(|node| node.author_id() == Some("search-input"))
            .is_focused()
    );
}

#[test]
fn the_board_is_not_offered_across_every_space() {
    let (backend, profile) = testing::unlocked();
    let harness = area(backend, profile);

    let board = harness.get_by(|node| node.author_id() == Some("view-board"));
    assert!(board.accesskit_node().is_disabled());
}

fn hide_the_rail(harness: &mut egui_kittest::Harness<'_, crate::notes::bench::Bench>) {
    click_id(harness, "library-rail-toggle");
    assert!(!harness.state().state.settings.rail_shown);
}

#[test]
fn the_switchers_take_the_rails_place_when_it_is_put_away() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "in home");
    let work = crate::notes::bench::space(&backend, "Work");
    let mut harness = area(backend, profile);
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("space-switcher"))
            .is_none()
    );

    hide_the_rail(&mut harness);
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("space-option"))
            .is_none()
    );
    click_id(&mut harness, "space-switcher");
    click(&mut harness, "space-option", "Work");

    assert_eq!(
        harness.state().state.spaces.active_space(),
        Some(work.id.as_str())
    );
    let name = harness
        .get_by(|node| node.author_id() == Some("space-switcher-name"))
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert_eq!(name, "Work");
    assert_eq!(cards(&harness), 0);
}

#[test]
fn a_space_is_made_from_the_switcher() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "in home");
    let mut harness = area(backend, profile);
    hide_the_rail(&mut harness);

    click_id(&mut harness, "space-switcher");
    click_id(&mut harness, "space-create-open");
    crate::notes::bench::type_and_enter(&mut harness, "space-create-input", "Reading");

    let spaces = crate::notes::bench::spaces_of(&harness);
    assert!(spaces.iter().any(|space| space.name == "Reading"));
}

#[test]
fn a_folder_open_is_a_breadcrumb_back_to_its_space() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "in home");
    let home = crate::notes::bench::spaces_of_backend(&backend)[0].clone();
    let runbooks = crate::notes::bench::folder(&backend, &home, None, "Runbooks");
    crate::notes::bench::folder(&backend, &home, Some(&runbooks), "api");
    let mut harness = area(backend, profile);
    hide_the_rail(&mut harness);

    click_id(&mut harness, "folder-switcher");
    click(&mut harness, "folder-option", "api");

    let here = harness
        .get_by(|node| node.author_id() == Some("folder-breadcrumb-name"))
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert_eq!(here, "api");
    click(&mut harness, "folder-breadcrumb-step", "Runbooks");
    assert_eq!(
        harness.state().state.active_folder(),
        Some(runbooks.id.as_str())
    );
    click_id(&mut harness, "folder-breadcrumb-back");
    assert_eq!(harness.state().state.active_folder(), None);
    harness.get_by(|node| node.author_id() == Some("folder-switcher"));
}

#[test]
fn the_kind_menu_opens_a_draft_of_its_kind() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "in home");
    let mut harness = area(backend, profile);

    click_id(&mut harness, "new-note-kind");
    click_id(&mut harness, "new-note-checklist");

    let opened = harness.state().state.editor.opened().unwrap();
    assert_eq!(
        opened.note().unwrap().kind,
        engine::notes::kind::NoteKind::Checklist
    );
    harness.get_by(|node| node.author_id() == Some("editor-title"));
}

/// The menu and the palette write the keys the person bound, not the defaults.
#[test]
fn a_moved_new_note_key_is_the_one_shown() {
    use crate::services::shortcuts::{ACTIONS, Bindings};
    let action = *ACTIONS
        .iter()
        .find(|action| action.id == "canvas.newSnippet")
        .unwrap();
    let mut bindings = Bindings::default();
    bindings.set(action, "Ctrl+Alt+N".to_owned());

    assert_eq!(
        crate::notes::header::shortcut(engine::notes::kind::NoteKind::Snippet, &bindings),
        bindings.of(action)
    );
}

// The order

fn arrangement(harness: &Harness<'_, Bench>) -> Arrangement {
    harness.state().state.notes_query.arrangement()
}

fn sorting() -> Harness<'static, Bench> {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "psql prod");
    let mut harness = area(backend, profile);
    click_id(&mut harness, "sort-trigger");
    harness
}

fn choose(harness: &mut Harness<'_, Bench>, author_id: &str, rank: usize) {
    harness
        .query_all_by(|node| node.author_id() == Some(author_id))
        .nth(rank)
        .unwrap()
        .click();
    settle(harness);
}

/// The newest first, the titles from A, the most urgent first.
#[test]
fn a_sort_key_starts_the_way_it_reads_first() {
    for (rank, key) in SORT_KEYS.into_iter().enumerate() {
        let mut harness = sorting();
        let (grouping, pinned_first) = (
            arrangement(&harness).grouping,
            arrangement(&harness).pinned_first,
        );
        choose(&mut harness, "sort-key", rank);

        let now = arrangement(&harness);
        assert_eq!(now.order, natural_order(key), "{key:?}");
        assert_eq!(
            (now.grouping, now.pinned_first),
            (grouping, pinned_first),
            "{key:?}"
        );
    }
}

#[test]
fn the_direction_turns_round_without_the_key() {
    let mut harness = sorting();
    for (rank, direction) in DIRECTIONS.into_iter().enumerate().rev() {
        choose(&mut harness, "sort-direction", rank);
        let order = arrangement(&harness).order;
        assert_eq!((order.direction, order.key), (direction, SortKey::Modified));
    }
}

#[test]
fn the_pinned_notes_stand_first_or_not() {
    let mut harness = sorting();
    let before = arrangement(&harness).pinned_first;
    choose(&mut harness, "sort-pinned-first", 0);
    assert_eq!(arrangement(&harness).pinned_first, !before);
    choose(&mut harness, "sort-pinned-first", 0);
    assert_eq!(arrangement(&harness).pinned_first, before);
}

/// It is a choice of the menu, not a way back to the key's own direction.
#[test]
fn the_key_in_force_chosen_again_changes_nothing() {
    let mut harness = sorting();
    choose(&mut harness, "sort-direction", 1);
    let before = arrangement(&harness);
    let rank = SORT_KEYS
        .iter()
        .position(|key| *key == before.order.key)
        .unwrap();
    choose(&mut harness, "sort-key", rank);

    assert_eq!(arrangement(&harness), before);
}

#[test]
fn a_wide_window_says_the_order_in_words() {
    let mut harness = sorting();
    let said = |harness: &Harness<'_, Bench>| {
        harness
            .get_by(|node| node.author_id() == Some("sort-trigger"))
            .rect()
            .width()
    };
    assert!(said(&harness) <= 32.0);
    harness.set_size(egui::vec2(1_400.0, 700.0));
    settle(&mut harness);

    assert!(said(&harness) > 60.0);
}

// The switchers

/// A library of two spaces, the rail put away, the switcher `id` open.
fn switching(id: &str) -> Harness<'static, Bench> {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "in home");
    crate::notes::bench::space(&backend, "Work");
    let home = crate::notes::bench::spaces_of_backend(&backend)[0].clone();
    crate::notes::bench::folder(&backend, &home, None, "Runbooks");
    let mut harness = area(backend, profile);
    hide_the_rail(&mut harness);
    click_id(&mut harness, id);
    harness
}

fn present(harness: &Harness<'_, Bench>, author_id: &str) -> bool {
    harness
        .query_all_by(|node| node.author_id() == Some(author_id))
        .next()
        .is_some()
}

fn retype(harness: &mut Harness<'_, Bench>, author_id: &str, words: &str) {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .focus();
    settle(harness);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    crate::notes::bench::type_and_enter(harness, author_id, words);
}

#[test]
fn every_space_is_one_choice_of_the_switcher() {
    let mut harness = switching("space-switcher");
    click(&mut harness, "space-option", "Work");
    click_id(&mut harness, "space-switcher");
    click_id(&mut harness, "space-option-all");

    assert_eq!(harness.state().state.spaces.active_space(), None);
    assert!(!present(&harness, "space-option"), "it closed");
}

#[test]
fn a_space_is_renamed_and_pinned_from_its_options() {
    let mut harness = switching("space-switcher");
    click(&mut harness, "space-edit", "Options for space Work");
    click_id(&mut harness, "space-pin");
    let work = |harness: &Harness<'_, Bench>| {
        let spaces = crate::notes::bench::spaces_of(harness);
        spaces
            .into_iter()
            .find(|space| space.name == "Work" || space.name == "Job")
            .unwrap()
    };
    assert!(work(&harness).pinned);

    retype(&mut harness, "space-rename-input", "Job");
    assert_eq!(work(&harness).name, "Job");
    assert!(!present(&harness, "space-rename-input"), "Enter closed it");
}

#[test]
fn a_space_deleted_hands_its_notes_to_the_other_once_confirmed() {
    let mut harness = switching("space-switcher");
    let home = crate::notes::bench::spaces_of(&harness)
        .into_iter()
        .find(|space| space.name != "Work")
        .unwrap();
    click(
        &mut harness,
        "space-edit",
        &format!("Options for space {}", home.name),
    );
    click_id(&mut harness, "space-delete");
    assert_eq!(
        crate::notes::bench::spaces_of(&harness).len(),
        2,
        "asked first"
    );
    click_id(&mut harness, "space-delete");

    let spaces = crate::notes::bench::spaces_of(&harness);
    assert_eq!(
        spaces
            .iter()
            .map(|space| space.name.as_str())
            .collect::<Vec<_>>(),
        ["Work"]
    );
    assert_eq!(cards(&harness), 1);
}

/// Opened again, it is the list.
#[test]
fn a_panel_left_open_is_not_there_the_next_time() {
    for (switcher, edit, name, field) in [
        (
            "space-switcher",
            "space-edit",
            "Options for space Work",
            "space-rename-input",
        ),
        (
            "folder-switcher",
            "folder-edit",
            "Options for folder Runbooks",
            "folder-rename-input",
        ),
    ] {
        let mut harness = switching(switcher);
        click(&mut harness, edit, name);
        assert!(present(&harness, field));
        harness.key_press(egui::Key::Escape);
        settle(&mut harness);
        click_id(&mut harness, switcher);
        assert!(
            !present(&harness, field) && present(&harness, edit),
            "{switcher}"
        );
    }
}

#[test]
fn a_folder_is_made_in_the_space_shown() {
    let mut harness = switching("space-switcher");
    click(&mut harness, "space-option", "Work");
    click_id(&mut harness, "folder-switcher");
    click_id(&mut harness, "folder-create-open");
    crate::notes::bench::type_and_enter(&mut harness, "folder-create-input", "Backlog");

    let work = harness
        .state()
        .state
        .spaces
        .active_space()
        .unwrap()
        .to_owned();
    let folders = harness.state().state.folders.list();
    let made = folders
        .iter()
        .find(|folder| folder.name == "Backlog")
        .unwrap();
    assert_eq!(
        (made.space_id.as_str(), made.parent_id.as_deref()),
        (work.as_str(), None)
    );
}

/// Across every space, nothing says which one it would be in.
#[test]
fn no_folder_is_made_across_every_space() {
    let harness = switching("folder-switcher");

    assert!(present(&harness, "folder-option"), "every folder is listed");
    assert!(present(&harness, "folder-create-blocked"));
    assert!(!present(&harness, "folder-create-open"));
}

#[test]
fn the_folder_switcher_lists_the_folders_of_the_space_shown() {
    let mut harness = switching("space-switcher");
    click(&mut harness, "space-option", "Work");
    click_id(&mut harness, "folder-switcher");
    assert!(!present(&harness, "folder-option"));

    click_id(&mut harness, "folder-option-all");
    assert!(!present(&harness, "folder-option-all"), "it closed");
}

#[test]
fn a_folder_is_renamed_and_deleted_from_its_options() {
    let mut harness = switching("folder-switcher");
    click(&mut harness, "folder-edit", "Options for folder Runbooks");
    retype(&mut harness, "folder-rename-input", "Guides");
    let named = |harness: &Harness<'_, Bench>| -> Vec<String> {
        let folders = harness.state().state.folders.list();
        folders.iter().map(|folder| folder.name.clone()).collect()
    };
    assert_eq!(named(&harness), ["Guides"]);

    click_id(&mut harness, "folder-switcher");
    click(&mut harness, "folder-edit", "Options for folder Guides");
    click_id(&mut harness, "folder-delete");
    assert_eq!(named(&harness).len(), 1, "asked first");
    click_id(&mut harness, "folder-delete");
    assert!(named(&harness).is_empty());
}

#[test]
fn the_folder_open_is_told_from_the_breadcrumb() {
    let mut harness = switching("folder-switcher");
    click(&mut harness, "folder-option", "Runbooks");
    click_id(&mut harness, "folder-breadcrumb-menu");
    retype(&mut harness, "folder-rename-input", "Guides");

    assert_eq!(harness.state().state.folders.list()[0].name, "Guides");
}
