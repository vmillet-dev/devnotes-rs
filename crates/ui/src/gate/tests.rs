use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use i18n::Language;

use super::*;
use crate::backend::Backend;
use crate::testing;

/// The gate alone, over a real core: drawn, its actions applied, its answers adopted.
struct Screen {
    backend: Backend,
    _profile: tempfile::TempDir,
    gate: Gate,
    view: GateView,
    status: StatusNotifier,
    errors: ErrorNotifier,
}

fn screen(backend: Backend, profile: tempfile::TempDir) -> Harness<'static, Screen> {
    let mut gate = Gate::default();
    gate.ask(&backend);
    backend.settle();
    testing::harness().with_size(egui::vec2(900.0, 700.0)).build_ui_state(
        |ui, screen: &mut Screen| {
            screen.gate.update(&screen.backend, &mut screen.status, &mut screen.errors);
            let mut asked = Vec::new();
            show(ui, &screen.gate, &mut screen.view, (Language::En, None), &mut asked);
            for action in asked {
                screen.gate.apply(action, &mut screen.view, &screen.backend);
            }
        },
        Screen {
            backend,
            _profile: profile,
            gate,
            view: GateView::default(),
            status: StatusNotifier::default(),
            errors: ErrorNotifier::default(),
        },
    )
}

fn node<'a>(harness: &'a Harness<'_, Screen>, author_id: &'a str) -> egui_kittest::Node<'a> {
    harness.get_by(|node| node.author_id() == Some(author_id))
}

fn present(harness: &Harness<'_, Screen>, author_id: &str) -> bool {
    harness.query_by(|node| node.author_id() == Some(author_id)).is_some()
}

fn type_into(harness: &mut Harness<'_, Screen>, author_id: &str, words: &str) {
    node(harness, author_id).click();
    harness.run();
    node(harness, author_id).type_text(words);
    harness.run();
}

fn settle(harness: &mut Harness<'_, Screen>) {
    testing::settle(harness, |screen| &screen.backend);
}

#[test]
fn a_first_launch_asks_for_a_phrase_twice_and_holds_it_to_twelve_characters() {
    let (backend, profile) = testing::backend();
    let mut harness = screen(backend, profile);
    harness.run();

    assert!(present(&harness, "vault-confirmation"));
    assert!(!present(&harness, "vault-forgotten"), "a fresh library has nothing to forget");

    type_into(&mut harness, "vault-passphrase", "too short");
    type_into(&mut harness, "vault-confirmation", "too short");
    assert!(node(&harness, "vault-submit").accesskit_node().is_disabled());

    type_into(&mut harness, "vault-passphrase", " no more");
    assert!(node(&harness, "vault-submit").accesskit_node().is_disabled(), "the two differ");
    type_into(&mut harness, "vault-confirmation", " no more");
    assert!(!node(&harness, "vault-submit").accesskit_node().is_disabled());

    node(&harness, "vault-submit").click();
    harness.run();
    settle(&mut harness);

    assert!(harness.state().gate.is_open());
    assert!(harness.state().view.passphrase.is_empty(), "nothing typed is kept");
}

#[test]
fn the_pointer_over_the_phrase_is_the_i_beam() {
    let (backend, profile) = testing::backend();
    let mut harness = screen(backend, profile);
    settle(&mut harness);

    let phrase = node(&harness, "vault-passphrase").rect().center();
    harness.event(egui::Event::PointerMoved(phrase));
    harness.run();

    assert_eq!(harness.output().platform_output.cursor_icon, egui::CursorIcon::Text);
}

/// A library locked on the profile, and the gate over it.
fn locked() -> Harness<'static, Screen> {
    let profile = testing::locked();
    let backend = testing::backend_on(profile.path());
    let mut harness = screen(backend, profile);
    harness.run();
    harness
}

fn unlock(harness: &mut Harness<'_, Screen>, phrase: &str) {
    type_into(harness, "vault-passphrase", phrase);
    harness.key_press(Key::Enter);
    harness.run();
    settle(harness);
}

/// The floor is for a phrase being chosen.
#[test]
fn an_unlock_takes_a_phrase_of_any_length() {
    let mut harness = locked();
    assert!(!present(&harness, "vault-confirmation"));
    type_into(&mut harness, "vault-passphrase", "short");

    let submit = node(&harness, "vault-submit");
    assert!(!submit.accesskit_node().is_disabled());
}

#[test]
fn a_wrong_phrase_is_said_and_the_right_one_opens() {
    let mut harness = locked();
    unlock(&mut harness, "short");
    assert!(harness.state().gate.refused);
    let problem = node(&harness, "vault-problem").accesskit_node();
    let said = problem.label().or_else(|| problem.value()).unwrap_or_default();
    assert!(said.contains("passphrase"), "{said:?}");

    unlock(&mut harness, testing::PASSPHRASE);
    assert!(harness.state().gate.is_open());
}

#[test]
fn the_phrase_is_shown_while_it_is_asked_and_hidden_again() {
    let mut harness = locked();
    type_into(&mut harness, "vault-passphrase", "short");
    let shown =
        |harness: &Harness<'_, Screen>| testing::painted(harness).iter().any(|text| text.contains("short"));
    assert!(!shown(&harness));

    node(&harness, "vault-reveal").click();
    harness.run();
    assert!(shown(&harness));
    node(&harness, "vault-reveal").click();
    harness.run();
    assert!(!shown(&harness));
}

/// The library's folder, as the core made it.
fn library_files(profile: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut folders = vec![profile.to_owned()];
    let mut files = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}

fn file_named(profile: &std::path::Path, ending: &str) -> std::path::PathBuf {
    let files = library_files(profile);
    let found = files.iter().find(|file| file.to_string_lossy().ends_with(ending));
    found.unwrap_or_else(|| panic!("no {ending} in {files:?}")).clone()
}

/// Nothing can be typed that would open it: it is set aside, and a new one begun.
#[test]
fn a_library_whose_key_is_missing_is_set_aside() {
    let profile = testing::locked();
    std::fs::remove_file(file_named(profile.path(), "vault.json")).unwrap();
    let backend = testing::backend_on(profile.path());
    let mut harness = screen(backend, profile);
    settle(&mut harness);
    assert!(present(&harness, "vault-key-missing"));
    assert!(!present(&harness, "vault-passphrase"));

    node(&harness, "vault-set-aside").click();
    settle(&mut harness);
    assert!(present(&harness, "vault-confirmation"), "a new library begins");
    assert!(harness.state().status.latest().is_some(), "where the old one is");
    assert!(harness.state().errors.notice().is_none());
}

#[test]
fn a_damaged_library_is_set_aside_and_its_phrase_opens_a_new_one() {
    let profile = testing::locked();
    let file = file_named(profile.path(), &format!("{}.sqlite3", brand::SLUG));
    let mut bytes = std::fs::read(&file).unwrap();
    for byte in bytes.iter_mut().skip(100) {
        *byte = 0x5a;
    }
    std::fs::write(&file, bytes).unwrap();
    let backend = testing::backend_on(profile.path());
    let mut harness = screen(backend, profile);
    settle(&mut harness);
    unlock(&mut harness, testing::PASSPHRASE);
    assert!(present(&harness, "vault-damaged"));
    assert!(!present(&harness, "vault-passphrase"));
    harness.run();

    node(&harness, "vault-set-aside").click();
    settle(&mut harness);
    assert!(harness.state().status.latest().is_some(), "where it is");
    unlock(&mut harness, testing::PASSPHRASE);
    assert!(harness.state().gate.is_open(), "its phrase opens the new one");
}

#[test]
fn one_library_offers_no_other_to_open() {
    let harness = locked();

    assert!(!present(&harness, "vault-library-switch"));
}

#[test]
fn a_forgotten_phrase_asks_before_archiving_and_can_be_left() {
    let profile = testing::locked();
    let backend = testing::backend_on(profile.path());
    let mut harness = screen(backend, profile);
    harness.run();

    node(&harness, "vault-forgotten").click();
    harness.run();
    assert!(present(&harness, "vault-archive"));
    assert!(present(&harness, "vault-archive-confirm"));

    node(&harness, "vault-keep-trying").click();
    harness.run();
    assert!(present(&harness, "vault-passphrase"));
}

#[test]
fn archiving_a_forgotten_library_says_where_and_starts_a_new_one() {
    let profile = testing::locked();
    let backend = testing::backend_on(profile.path());
    let mut harness = screen(backend, profile);
    harness.run();

    node(&harness, "vault-forgotten").click();
    harness.run();
    node(&harness, "vault-archive-confirm").click();
    settle(&mut harness);

    assert!(present(&harness, "vault-confirmation"));
    assert!(harness.state().status.latest().is_some());
    assert!(harness.state().errors.notice().is_none());
}

/// Closed before a file moved, the library is shut however the restore ends: still said open, every
/// call would answer that it is locked.
#[test]
fn a_restore_that_fails_says_so_and_asks_for_the_phrase_again() {
    let (backend, profile) = testing::unlocked();
    let mut harness = screen(backend, profile);
    settle(&mut harness);
    assert!(harness.state().gate.is_open());

    let screen = harness.state_mut();
    testing::close_library(&screen.backend);
    let error = engine::error::StorageError::File("disk full".to_owned());
    let refused = screen.backend.db(move |_| Err(error.into()));
    screen.gate.leave_for_copy(refused);
    settle(&mut harness);

    assert!(harness.state().errors.notice().is_some());
    assert!(!harness.state().gate.is_open());
    assert!(present(&harness, "vault-passphrase"));
}

#[test]
fn opening_another_library_asks_for_its_own_phrase() {
    let profile = testing::locked();
    let backend = testing::backend_on(profile.path());
    let other = engine::libraries::create_library(backend.engine(), "Travail").unwrap().id;
    let mut harness = screen(backend, profile);
    settle(&mut harness);

    let screen = harness.state_mut();
    let rank = screen
        .gate
        .registry
        .as_ref()
        .unwrap()
        .libraries
        .iter()
        .position(|entry| entry.id == other)
        .unwrap();
    screen.view.switch_to = Some(rank);
    screen.gate.apply(Action::SwitchLibrary, &mut screen.view, &screen.backend);
    settle(&mut harness);

    assert!(present(&harness, "vault-confirmation"));
    let open = engine::libraries::list_libraries(harness.state().backend.engine()).open;
    assert_eq!(open.as_deref(), Some(other.as_str()));
}
