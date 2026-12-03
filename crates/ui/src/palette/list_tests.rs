//! What the palette lists, narrows to and runs.

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use engine::http::model::{HttpMethod, RequestKind};
use engine::notes::kind::NoteKind;

use super::commands::{COMMANDS, Command};
use crate::notes::bench::{Bench, area, settle, space, until};
use crate::services::shortcuts::Bindings;
use crate::state::Area;
use crate::testing;

/// A library of two spaces, a note tagged `db` and a request.
fn palette() -> Harness<'static, Bench> {
    let (backend, profile) = testing::unlocked();
    let home = space(&backend, "Home");
    space(&backend, "Work");
    let mut draft = testing::snippet(home.id, "psql prod".to_owned());
    draft.tags = vec!["db".to_owned()];
    engine::db::run_here(backend.engine(), move |engine| {
        engine::notes::create_note(engine, draft)
    })
    .unwrap();
    let api = crate::http::tests::collection(&backend, "API");
    let socket = (RequestKind::Websocket, HttpMethod::Get);
    crate::http::tests::request(&backend, (&api, None), "Events", socket);
    let mut harness = area(backend, profile);
    harness.key_press_modifiers(Modifiers::COMMAND | Modifiers::ALT, Key::P);
    settle(&mut harness);
    harness
}

fn options(harness: &Harness<'_, Bench>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("palette-option"))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn typed(harness: &mut Harness<'_, Bench>, words: &str) {
    harness
        .get_by(|node| node.author_id() == Some("palette-input"))
        .type_text(words);
    for _ in 0..20 {
        harness.step();
    }
    settle(harness);
}

fn press(harness: &mut Harness<'_, Bench>, key: Key) {
    harness.key_press(key);
    settle(harness);
}

fn lists(harness: &mut Harness<'_, Bench>, what: &str, holds: impl Fn(&[String]) -> bool) {
    until(harness, what, |harness| holds(&options(harness)));
}

fn chips(harness: &Harness<'_, Bench>) -> usize {
    harness.state().state.palette.chips().len()
}

// What it offers

#[test]
fn a_space_is_found_by_its_name_and_shown() {
    let mut harness = palette();
    typed(&mut harness, "Work");
    lists(&mut harness, "the space is found", |names| {
        names.iter().any(|name| name == "Work")
    });
    let at = options(&harness)
        .iter()
        .position(|name| name == "Work")
        .unwrap();
    for _ in 0..at {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);

    let state = &harness.state().state;
    let shown = state.spaces.active_space().unwrap();
    assert_eq!(
        state
            .spaces
            .spaces()
            .iter()
            .find(|space| space.id == shown)
            .unwrap()
            .name,
        "Work"
    );
}

#[test]
fn what_is_found_nowhere_is_offered_as_a_note() {
    let mut harness = palette();
    typed(&mut harness, "pg_dump nightly");
    until(&mut harness, "the creation is offered", |harness| {
        harness
            .query_by(|node| node.author_id() == Some("palette-create"))
            .is_some()
    });
    press(&mut harness, Key::Enter);

    let opened = harness.state().state.editor.opened().unwrap();
    assert_eq!(opened.note().unwrap().title, "pg_dump nightly");
}

#[test]
fn what_matches_no_chip_and_no_command_says_so() {
    for words in ["@zzzz", "#zzzz", "> zzzz"] {
        let mut harness = palette();
        typed(&mut harness, words);
        lists(&mut harness, words, <[String]>::is_empty);
        assert!(
            harness
                .query_by(|node| node.author_id() == Some("palette-empty"))
                .is_some(),
            "{words}"
        );
    }
}

// The chips

#[test]
fn a_tag_narrows_to_the_notes_that_carry_it() {
    let mut harness = palette();
    typed(&mut harness, "#d");
    lists(&mut harness, "the tag is offered", |names| names.len() == 1);
    press(&mut harness, Key::Tab);
    assert_eq!(chips(&harness), 1);

    lists(&mut harness, "its note alone", |names| {
        names == ["psql prod"]
    });
}

#[test]
fn a_space_narrows_to_its_notes() {
    let mut harness = palette();
    typed(&mut harness, "@Work");
    lists(&mut harness, "the space is offered", |names| {
        names.len() == 1
    });
    press(&mut harness, Key::Enter);

    assert_eq!(chips(&harness), 1);
    lists(&mut harness, "no note there", |names| {
        !names.iter().any(|name| name == "psql prod")
    });
}

#[test]
fn each_scope_lists_its_own() {
    for (scope, holds) in [
        ("@notes", "psql prod"),
        ("@requests", "Events"),
        ("@spaces", "Work"),
    ] {
        let mut harness = palette();
        typed(&mut harness, scope);
        press(&mut harness, Key::Tab);
        assert_eq!(chips(&harness), 1, "{scope}");
        lists(&mut harness, scope, |names| {
            names.iter().any(|name| name == holds)
        });
    }
}

#[test]
fn a_chip_is_taken_off_by_the_key_before_it_or_by_its_cross() {
    let mut harness = palette();
    typed(&mut harness, "@notes");
    press(&mut harness, Key::Tab);
    typed(&mut harness, "#db");
    press(&mut harness, Key::Tab);
    assert_eq!(chips(&harness), 2);

    press(&mut harness, Key::Backspace);
    assert_eq!(chips(&harness), 1);
    harness
        .get_by(|node| node.author_id() == Some("palette-chip-remove"))
        .click();
    settle(&mut harness);
    assert_eq!(chips(&harness), 0);
}

// The keys

#[test]
fn the_arrows_and_tab_walk_the_options_and_stay_on_them() {
    let mut harness = palette();
    lists(&mut harness, "they are listed", |names| names.len() >= 2);
    let last = options(&harness).len();
    let on = |harness: &Harness<'_, Bench>| harness.state().state.palette_view.highlighted;
    assert_eq!(on(&harness), 0);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(on(&harness), 0);
    press(&mut harness, Key::Tab);
    assert_eq!(on(&harness), 1);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Tab);
    settle(&mut harness);
    assert_eq!(on(&harness), 0);
    for _ in 0..last + 3 {
        press(&mut harness, Key::ArrowDown);
    }
    assert_eq!(on(&harness), last - 1);
}

#[test]
fn ctrl_c_copies_the_note_in_hand_and_closes() {
    let mut harness = palette();
    typed(&mut harness, "psql prod");
    lists(&mut harness, "the note is found", |names| {
        names.first().is_some_and(|name| name == "psql prod")
    });
    harness.key_press_modifiers(Modifiers::COMMAND, Key::C);
    settle(&mut harness);
    until(&mut harness, "it is copied", |harness| {
        harness.state().state.status.latest().is_some()
    });

    assert!(!harness.state().state.palette.is_open());
}

#[test]
fn escape_closes_it() {
    let mut harness = palette();
    press(&mut harness, Key::Escape);

    assert!(!harness.state().state.palette.is_open());
}

// The commands

#[test]
fn every_command_is_listed_by_its_prefix_and_found_by_its_words() {
    let mut harness = palette();
    typed(&mut harness, ">");
    lists(&mut harness, "all of them", |names| {
        names.len() >= COMMANDS.len() - 1
    });

    let mut harness = palette();
    typed(&mut harness, "> http");
    lists(&mut harness, "the area", |names| names.len() == 1);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().state.settings.area, Area::Http);
}

#[test]
fn each_command_has_its_own_name_and_the_key_it_answers_to() {
    let bindings = Bindings::default();
    let mut ids: Vec<String> = COMMANDS.iter().map(|command| command.id()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), COMMANDS.len());
    for (command, keys) in [
        (Command::Create(NoteKind::Snippet), vec!["Ctrl", "N"]),
        (Command::Create(NoteKind::Note), vec!["Ctrl", "Shift", "N"]),
        (Command::Area(Area::Notes), vec!["Ctrl", "1"]),
        (Command::Area(Area::Tools), vec!["Ctrl", "2"]),
        (Command::Area(Area::Http), vec!["Ctrl", "3"]),
        (Command::Request, vec![]),
        (Command::Preferences, vec![]),
    ] {
        assert_eq!(command.keys(&bindings), keys, "{command:?}");
    }
}
