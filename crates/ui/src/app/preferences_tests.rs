//! The preferences over the whole window: what waits for « Apply », what is shown at once, and
//! the pages that ask something of the core.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::DevNotesApp;
use super::tests::{click as click_at, count, open_library, present, settle, type_into};
use crate::services::settings::Settings;
use crate::testing::PASSPHRASE;

const NEXT: &str = "another horse battery staple";

fn preferences(directory: &std::path::Path) -> Harness<'static, DevNotesApp> {
    let mut harness = open_library(directory);
    open(&mut harness);
    harness
}

fn open(harness: &mut Harness<'_, DevNotesApp>) {
    click(harness, "file-menu");
    click(harness, "file-preferences");
}

fn page(directory: &std::path::Path, id: &str) -> Harness<'static, DevNotesApp> {
    let mut harness = preferences(directory);
    click(&mut harness, &format!("settings-page-{id}"));
    harness
}

/// Brought in view first: a click below the page is one on what is behind it.
fn click(harness: &mut Harness<'_, DevNotesApp>, author_id: &str) {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .scroll_to_me();
    settle(harness);
    click_at(harness, author_id);
}

fn settings<'a>(harness: &'a Harness<'_, DevNotesApp>) -> &'a Settings {
    &harness.state().state().settings
}

fn said(harness: &Harness<'_, DevNotesApp>, author_id: &str) -> String {
    let node = harness.get_by(|node| node.author_id() == Some(author_id));
    let node = node.accesskit_node();
    node.value().or_else(|| node.label()).unwrap_or_default()
}

// What waits

#[test]
fn what_is_changed_waits_for_apply() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = preferences(directory.path());
    let before = settings(&harness).clone();
    click(&mut harness, "setting-code-wrap");
    click(&mut harness, "setting-copy-confirmation");
    assert_eq!(settings(&harness), &before);

    click(&mut harness, "settings-apply");
    assert!(settings(&harness).code_wrap && !settings(&harness).copy_confirmation);
    assert!(present(&harness, "settings-dialog"), "it stays open");
    harness.key_press(Key::Escape);
    settle(&mut harness);
    assert!(
        !present(&harness, "settings-dialog"),
        "nothing is left to ask about"
    );
}

#[test]
fn applied_and_closed_they_are_kept_for_the_next_launch() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = preferences(directory.path());
    click(&mut harness, "setting-code-wrap");
    click(&mut harness, "settings-close");
    assert!(!present(&harness, "settings-dialog"));

    let written = crate::services::preferences::Preferences::read(
        &directory.path().join(engine::layout::PREFERENCES),
    );
    assert!(Settings::read(&written).code_wrap);
}

#[test]
fn cancelled_they_change_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = preferences(directory.path());
    let before = settings(&harness).clone();
    click(&mut harness, "setting-code-wrap");
    click(&mut harness, "settings-cancel");
    if present(&harness, "settings-discard") {
        click(&mut harness, "settings-discard");
    }

    assert!(!present(&harness, "settings-dialog"));
    assert_eq!(settings(&harness), &before);
    open(&mut harness);
    assert!(!present(&harness, "settings-unapplied"));
}

/// Escape makes no click: with work in hand it asks before it drops it.
#[test]
fn escape_asks_before_it_drops_what_was_changed() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = preferences(directory.path());
    click(&mut harness, "setting-code-wrap");
    harness.key_press(Key::Escape);
    settle(&mut harness);
    assert!(present(&harness, "settings-dialog") && present(&harness, "settings-discard"));

    click(&mut harness, "settings-discard");
    assert!(!present(&harness, "settings-dialog"));
    assert!(!settings(&harness).code_wrap);
}

#[test]
fn escape_closes_them_with_nothing_changed() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = preferences(directory.path());
    harness.key_press(Key::Escape);
    settle(&mut harness);

    assert!(!present(&harness, "settings-dialog"));
}

#[test]
fn a_version_skipped_can_be_told_again() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = open_library(directory.path());
    "9.9.9".clone_into(&mut harness.state_mut().state.settings.skipped_update);
    open(&mut harness);
    assert!(said(&harness, "setting-skipped-update").contains("9.9.9"));

    click(&mut harness, "setting-forget-skipped");
    click(&mut harness, "settings-close");
    assert_eq!(settings(&harness).skipped_update, "");
}

// The keys

fn listening(directory: &std::path::Path, action: &str) -> Harness<'static, DevNotesApp> {
    let mut harness = page(directory, "shortcuts");
    click(&mut harness, &format!("shortcut-field-{action}"));
    harness
}

fn press(harness: &mut Harness<'_, DevNotesApp>, modifiers: Modifiers, key: Key) {
    harness.event(Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    });
    settle(harness);
}

#[test]
fn a_key_pressed_in_its_field_is_the_action_s_once_applied() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = listening(directory.path(), "canvas.pin");
    press(&mut harness, Modifiers::COMMAND, Key::J);
    click(&mut harness, "settings-apply");

    let pin = crate::services::shortcuts::ACTIONS[9];
    assert_eq!(settings(&harness).bindings.of(pin), "Ctrl+J");
    click(&mut harness, "shortcut-reset-canvas.pin");
    click(&mut harness, "settings-apply");
    assert!(settings(&harness).bindings.is_default(pin));
}

#[test]
fn a_key_another_action_has_is_refused_and_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = listening(directory.path(), "canvas.pin");
    press(&mut harness, Modifiers::NONE, Key::C);

    assert!(present(&harness, "shortcut-error-canvas.pin"));
    assert!(!present(&harness, "settings-unapplied"));
}

#[test]
fn a_key_the_navigation_keeps_is_refused_and_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = listening(directory.path(), "canvas.pin");
    press(&mut harness, Modifiers::NONE, Key::ArrowDown);

    assert!(present(&harness, "shortcut-error-canvas.pin"));
}

#[test]
fn a_global_key_without_a_modifier_is_refused_and_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = listening(directory.path(), "palette");
    press(&mut harness, Modifiers::NONE, Key::J);

    assert!(present(&harness, "shortcut-error-palette"));
}

/// A file edited by hand: no field could have refused it.
#[test]
fn two_actions_on_one_key_are_said() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = open_library(directory.path());
    let pin = crate::services::shortcuts::ACTIONS[9];
    harness
        .state_mut()
        .state
        .settings
        .bindings
        .set(pin, "C".to_owned());
    open(&mut harness);
    click(&mut harness, "settings-page-shortcuts");

    assert!(present(&harness, "shortcut-conflict"));
}

// The passphrase

fn change(directory: &std::path::Path) -> Harness<'static, DevNotesApp> {
    let mut harness = page(directory, "security");
    click(&mut harness, "setting-change-passphrase");
    harness
}

fn fields(harness: &mut Harness<'_, DevNotesApp>, current: &str, next: &str, confirmation: &str) {
    for (id, words) in [
        ("change-passphrase-current", current),
        ("change-passphrase-next", next),
        ("change-passphrase-confirmation", confirmation),
    ] {
        type_into(harness, id, words);
    }
}

#[test]
fn the_passphrase_is_changed_and_the_dialog_closes() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = change(directory.path());
    fields(&mut harness, PASSPHRASE, NEXT, NEXT);
    click(&mut harness, "change-passphrase-submit");

    assert!(!present(&harness, "change-passphrase-current"));
    assert!(harness.state().state().status.latest().is_some());
    assert!(harness.state().state().errors.notice().is_none());
}

#[test]
fn a_wrong_passphrase_is_refused_there_and_typing_withdraws_it() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = change(directory.path());
    fields(&mut harness, "not the phrase", NEXT, NEXT);
    click(&mut harness, "change-passphrase-submit");
    assert!(present(&harness, "change-passphrase-current"));
    assert!(harness.state().state().security.refused());

    type_into(&mut harness, "change-passphrase-current", "x");
    assert!(!harness.state().state().security.refused());
}

#[test]
fn a_new_phrase_too_short_or_mistyped_cannot_be_sent() {
    for (next, confirmation) in [("too short", "too short"), (NEXT, "another horse battery")] {
        let directory = tempfile::tempdir().unwrap();
        let mut harness = change(directory.path());
        fields(&mut harness, PASSPHRASE, next, confirmation);
        click(&mut harness, "change-passphrase-submit");
        assert!(present(&harness, "change-passphrase-current"), "{next}");
        assert!(!harness.state().state().security.is_changing());
        assert!(harness.state().state().status.latest().is_none());
    }
}

// The copies

#[test]
fn a_library_just_made_has_no_copy_yet_or_lists_them() {
    let directory = tempfile::tempdir().unwrap();
    let harness = page(directory.path(), "backups");
    let copies = harness.state().state().backups.copies().len();

    assert_eq!(present(&harness, "backup-empty"), copies == 0);
    assert_eq!(count(&harness, "backup-row"), copies);
}

// The variables

#[test]
fn a_variable_added_is_proposed_once_applied() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = page(directory.path(), "variables");
    click(&mut harness, "variable-add");
    assert_eq!(count(&harness, "variable-row"), 1);
    type_into(&mut harness, "variable-name", "host");
    type_into(&mut harness, "variable-value", "prod");
    click(&mut harness, "settings-apply");

    let kept = harness.state().state().security.variables().unwrap();
    assert_eq!(
        (kept[0].name.as_str(), kept[0].value.as_str()),
        ("host", "prod")
    );
    click(&mut harness, "variable-remove");
    assert_eq!(count(&harness, "variable-row"), 0);
    click(&mut harness, "settings-apply");
    assert!(
        harness
            .state()
            .state()
            .security
            .variables()
            .unwrap()
            .is_empty()
    );
}

/// The library left and opened again: its launch copy is taken then, and listed on its page.
fn copies(directory: &std::path::Path) -> Harness<'static, DevNotesApp> {
    let first = open_library(directory);
    crate::testing::close_library(first.state().backend());
    drop(first);
    let startup = super::tests::startup(directory);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1_100.0, 720.0))
        .build_eframe(|cc| DevNotesApp::new(cc, startup).unwrap());
    harness
        .ctx
        .set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
    settle(&mut harness);
    type_into(&mut harness, "vault-passphrase", PASSPHRASE);
    harness.key_press(Key::Enter);
    settle(&mut harness);
    harness.set_size(egui::vec2(1_300.0, 2_400.0));
    settle(&mut harness);
    open(&mut harness);
    click(&mut harness, "settings-page-backups");
    harness
}

#[test]
fn a_copy_put_back_is_asked_first_and_can_be_let_be() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = copies(directory.path());
    assert_eq!(count(&harness, "backup-row"), 1);
    let said = said(&harness, "backup-detail");
    assert!(said.contains(" · "), "its date and its size: {said}");

    click(&mut harness, "backup-restore");
    assert!(present(&harness, "backup-confirm") && !present(&harness, "backup-restore"));
    click(&mut harness, "backup-cancel");
    assert!(present(&harness, "backup-restore") && !present(&harness, "backup-confirm"));
}

/// The library closes under it: the copy's own phrase is asked for.
#[test]
fn a_copy_put_back_closes_the_library_and_asks_for_its_phrase() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = copies(directory.path());
    click(&mut harness, "backup-restore");
    click(&mut harness, "backup-confirm-restore");
    settle(&mut harness);

    assert!(present(&harness, "vault-passphrase"));
    assert!(!harness.state().state().gate.is_open());
}
