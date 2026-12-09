//! Journey 11, « Several libraries, and moving notes between them »: a second library and its own
//! phrase, what a switch and a deletion ask, and the files notes leave and come in by.

use e2e::{App, Area, Export, Language, PASSPHRASE, Screen, step};

const FIRST: &str = "Personal";
const SECOND: &str = "Office";
const SECOND_PHRASE: &str = "another end-to-end passphrase";
const FILE_PHRASE: &str = "a passphrase for a file";
/// Only the first library holds it.
const SPACE: &str = "Travel";
const FOLDER: &str = "Perf";
const FILED: &str = "Slow query";
const LOOSE: &str = "Nightly dump";
/// The files notes leave by, under the extension the export proposes.
const SEALED_FILE: &str = concat!("sealed.", brand::file_extension!());
const EVERYTHING_FILE: &str = concat!("everything.", brand::file_extension!());
const SPACE_FILE: &str = concat!("space.", brand::file_extension!());
const SELECTION_FILE: &str = concat!("selection.", brand::file_extension!());
const NONE_FILE: &str = concat!("none.", brand::file_extension!());

#[test]
fn libraries_and_transfer() {
    let mut app = App::open("11_libraries_and_transfer");
    app.window().widen();
    step("the reports are read in English", || {
        app.prefs().change(|prefs| prefs.choose_language(Language::English));
    });

    two_libraries(&mut app);
    what_is_asked_first(&mut app);
    leaving(&mut app);
    coming_in(&mut app);
    app.quit();
}

fn two_libraries(app: &mut App) {
    step("a library alone is renamed, and cannot be deleted", || {
        app.rail().new_space(SPACE);
        app.libraries().open();
        app.expect_eq(Screen::libraries, 1, "it is the only one");
        app.expect(|s| s.libraries() > 0 && !s.open_library_deletable(), "it offers no deletion");
        app.libraries().rename_the_open_one(FIRST);
        app.capture("libraries");
    });

    step("a second one is made, with its own phrase and its own samples, and renamed", || {
        app.libraries().create("Work");
        app.gate().create_library(SECOND_PHRASE);
        app.notes().expect_samples("it has its own samples");
        app.expect(
            |s| !s.spaces().is_empty() && !s.spaces().iter().any(|space| space == SPACE),
            "and nothing of the first",
        );
        app.libraries().open();
        app.expect_eq(Screen::libraries, 2, "both are listed");
        app.libraries().rename_the_open_one(SECOND);
        app.libraries().close();
    });

    step("the gate lists both, each opened by its own phrase", || {
        app.relaunch();
        app.expect_eq(|s| s.gate().library, SECOND, "it asks for the last one open");
        app.gate().choose_library(FIRST);
        app.gate().try_phrase(SECOND_PHRASE);
        app.gate().expect_wrong_phrase("the other's phrase is refused");
        app.gate().choose_library(SECOND);
        app.gate().unlock(SECOND_PHRASE);
        app.expect(
            |s| !s.spaces().is_empty() && !s.spaces().iter().any(|space| space == SPACE),
            "the second is open",
        );
    });
}

fn what_is_asked_first(app: &mut App) {
    step("a switch asks before it loses a request left changed", || {
        app.window().go_to(Area::Http);
        app.http().new_draft();
        app.window().go_to(Area::Notes);
        app.libraries().open();
        app.libraries().switch_to(FIRST);
        app.expect_eq(Screen::changes_asked, 1, "the request is named");
        app.http().cancel_leaving();
        app.libraries().switch_to(FIRST);
        app.http().leave_without_saving();
        app.expect_eq(|s| s.gate().library, FIRST, "the gate asks for the other library");
        app.gate().unlock(PASSPHRASE);
        app.expect_eq(
            |s| s.spaces().iter().filter(|space| *space == SPACE).count(),
            1,
            "its own spaces are there",
        );
    });

    step("a deletion is named before it runs, and the open library has none", || {
        app.libraries().open();
        app.libraries().create("Old");
        app.gate().create_library(SECOND_PHRASE);
        app.libraries().open();
        app.expect(|s| s.libraries() > 0 && !s.open_library_deletable(), "the open one offers no deletion");
        app.libraries().switch_to(FIRST);
        app.gate().unlock(PASSPHRASE);
        app.libraries().open();
        app.libraries().ask_deletion("Old");
        app.libraries().cancel_deletion();
        app.expect_eq(Screen::libraries, 3, "nothing went");
        app.libraries().ask_deletion("Old");
        app.libraries().confirm_deletion();
        app.libraries().close();
    });
}

fn leaving(app: &mut App) {
    step("a space with a folder, its note, a note outside and a folder of nothing", || {
        app.rail().show_space(SPACE);
        app.rail().new_folder("Unused");
        app.rail().new_folder(FOLDER);
        app.notes().write_snippet(LOOSE, "pg_dump shop");
        app.rail().open_folder(FOLDER);
        app.notes().write_snippet(FILED, "EXPLAIN SELECT 1;");
        app.notes().leave_folder();
    });

    step("everything is exported, under a phrase and in the clear", || {
        app.transfer().expect_selection_waiting("a selection's entries wait for one");
        app.files().answer(SEALED_FILE);
        app.transfer().export_sealed(Export::Everything, FILE_PHRASE);
        app.transfer().expect_reported(SEALED_FILE, "the report names the file");
        app.files()
            .expect(SEALED_FILE, |bytes| !holds(bytes, FILED), "nothing is read in it");
        app.files().answer(EVERYTHING_FILE);
        app.transfer().export(Export::Everything);
        app.transfer().expect_reported(EVERYTHING_FILE, "the report names the file");
        app.files()
            .expect(EVERYTHING_FILE, |bytes| bytes.starts_with(b"PK"), "it is an archive");
    });

    step("a space is exported under a phrase, and a selection in the clear", || {
        app.files().answer(SPACE_FILE);
        app.transfer().export_sealed(Export::Space, FILE_PHRASE);
        app.transfer().expect_reported(SPACE_FILE, "the report names the file");
        app.selection().tick(LOOSE);
        app.files().answer(SELECTION_FILE);
        app.transfer().export(Export::Selection);
        app.transfer().expect_reported(SELECTION_FILE, "the report names the file");
    });

    step("*Copy selection as Markdown* copies the note with all that says it", || {
        app.transfer().copy_selection_as_markdown();
        app.clipboard().expect_saying(LOOSE, "its title");
        app.clipboard().expect_saying(SPACE, "its space");
        app.clipboard().expect_saying("pg_dump shop", "and its content");
        app.selection().clear();
        app.notes().clear_toasts();
    });

    step("an export given up, or of nothing, asks nothing more and leaves no file", || {
        app.files().answer(NONE_FILE);
        app.transfer().ask(Export::Everything);
        app.transfer().give_up();
        app.files().expect_none(NONE_FILE, "nothing was written");
        app.rail().new_space("Empty");
        app.transfer().ask(Export::Space);
        app.transfer()
            .expect_reported("this space has no notes", "an empty space is said to be");
        app.expect_still(|s| !s.file_phrase_asked(), "no phrase is asked");
        app.files().expect_none(NONE_FILE, "nothing was written");
    });
}

fn coming_in(app: &mut App) {
    step("in the other library, a protected file opens with its phrase alone, arranged as it was", || {
        app.libraries().open();
        app.libraries().switch_to(SECOND);
        app.gate().unlock(SECOND_PHRASE);
        app.files().answer(SPACE_FILE);
        app.transfer().import();
        app.transfer().try_phrase("not the file's phrase");
        app.expect(|s| !s.file_phrase_problem().is_empty(), "another phrase is refused");
        app.transfer().try_phrase(FILE_PHRASE);
        app.transfer()
            .expect_reported("2 notes imported", "the two notes are said to have come in");
        app.rail().show_space(SPACE);
        app.notes().expect_cards(2, "they are in their space");
        app.expect(
            |s| !s.spaces().is_empty() && !s.folders().iter().any(|folder| folder == "Unused"),
            "a folder of nothing did not come",
        );
        app.rail().open_folder(FOLDER);
        app.notes().expect_cards(1, "the folder holds its note");
        app.notes().expect_card(FILED, "the one it held");
        app.capture("imported");
    });

    step("the same file again adds nothing, and says so", || {
        app.transfer().import();
        app.transfer().try_phrase(FILE_PHRASE);
        app.transfer()
            .expect_reported("Nothing to import", "the same file adds nothing");
        app.rail().show_space(SPACE);
        app.notes().expect_cards(2, "nothing came in");
        app.expect_eq(
            |s| s.folders().iter().filter(|folder| *folder == FOLDER).count(),
            1,
            "nor a second folder",
        );
    });

    step("everything comes in, spaces merged by name", || {
        app.files().answer(EVERYTHING_FILE);
        app.transfer().import();
        app.transfer().expect_reported(
            "6 notes imported",
            "the first library's own notes come in, the two already here skipped",
        );
        app.expect_eq(
            |s| s.spaces().iter().filter(|space| *space == SPACE).count(),
            1,
            "the space is the same one",
        );
        app.files().answer(SELECTION_FILE);
        app.transfer().import();
        app.transfer()
            .expect_reported("Nothing to import", "the selection was here already");
        app.rail().show_space(SPACE);
        app.notes().expect_cards(2, "its notes were there already");
    });

    step("a note gone for good comes back from the file", || {
        app.notes().delete_from_the_keyboard(LOOSE);
        app.notes().dismiss_undo();
        app.notes().clear_search();
        app.trash().open();
        app.trash().empty();
        app.trash().close();
        app.transfer().import();
        app.transfer()
            .expect_reported("1 note imported", "the note gone for good comes in");
        app.notes().expect_card(LOOSE, "the note is back");
    });
}

fn holds(bytes: &[u8], words: &str) -> bool {
    bytes.windows(words.len()).any(|window| window == words.as_bytes())
}
