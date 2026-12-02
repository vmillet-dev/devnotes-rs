use diesel::prelude::*;
use engine::db::Library;
use engine::db::open_in_memory;
use engine::db::schema::{notes, spaces as spaces_table};
use engine::error::StorageError;
use engine::notes::model::NoteDraft;
use engine::notes::store as note_store;
use engine::spaces::model::SpaceContents;
use engine::spaces::store::{contents, create, delete, exists, list, rename, set_pinned};

#[path = "common/mod.rs"]
mod common;
use common::{snippet, t0, t1};

fn names(connection: &mut Library) -> Vec<String> {
    list(connection)
        .unwrap()
        .into_iter()
        .map(|space| space.name)
        .collect()
}

fn note_in(connection: &mut Library, space_id: &str, folder_id: Option<String>) -> String {
    let draft = NoteDraft {
        folder_id,
        ..snippet(space_id)
    };
    note_store::create(connection, draft, t0()).unwrap().id
}

fn folder_in(connection: &mut Library, space_id: &str, name: &str) -> String {
    engine::folders::store::create(connection, space_id, None, name, t0())
        .unwrap()
        .id
}

#[test]
fn a_library_starts_with_no_space() {
    let mut connection = open_in_memory().unwrap();

    assert!(list(&mut connection).unwrap().is_empty());
}

#[test]
fn a_space_created_is_listed_under_its_name_and_exists() {
    let mut connection = open_in_memory().unwrap();

    let space = create(&mut connection, "Work").unwrap();

    assert_eq!((space.name.as_str(), space.pinned), ("Work", false));
    assert_eq!(names(&mut connection), ["Work"]);
    assert!(exists(connection.db(), &space.id).unwrap());
    assert!(!exists(connection.db(), "missing").unwrap());
}

#[test]
fn a_space_s_name_is_sealed_in_its_column() {
    let mut connection = open_in_memory().unwrap();
    create(&mut connection, "Secret project").unwrap();

    let stored: String = spaces_table::table
        .select(spaces_table::name)
        .first(connection.db())
        .unwrap();

    assert!(!stored.contains("Secret"));
}

#[test]
fn a_name_held_by_another_space_whatever_its_case_is_refused() {
    let mut connection = open_in_memory().unwrap();
    create(&mut connection, "Work").unwrap();
    let home = create(&mut connection, "Home").unwrap();

    assert!(matches!(
        create(&mut connection, "WORK"),
        Err(StorageError::DuplicateSpaceName(name)) if name == "WORK"
    ));
    assert!(matches!(
        rename(&mut connection, &home.id, "work"),
        Err(StorageError::DuplicateSpaceName(_))
    ));
    assert_eq!(names(&mut connection), ["Home", "Work"]);
}

#[test]
fn a_space_renamed_may_correct_its_own_case() {
    let mut connection = open_in_memory().unwrap();
    let space = create(&mut connection, "work").unwrap();

    let renamed = rename(&mut connection, &space.id, "Work").unwrap();

    assert_eq!(renamed.name, "Work");
    assert_eq!(names(&mut connection), ["Work"]);
}

/// A rename answers the row read back, not what it was sent: a pinned space stays pinned.
#[test]
fn a_space_renamed_keeps_its_identifier_and_its_pin() {
    let mut connection = open_in_memory().unwrap();
    let space = create(&mut connection, "Personal").unwrap();
    set_pinned(&mut connection, &space.id, true).unwrap();

    let renamed = rename(&mut connection, &space.id, "Personnel").unwrap();

    assert_eq!((renamed.id, renamed.pinned), (space.id, true));
}

#[test]
fn renaming_or_pinning_a_space_that_is_not_there_fails_by_name() {
    let mut connection = open_in_memory().unwrap();

    assert!(matches!(
        rename(&mut connection, "missing", "x"),
        Err(StorageError::SpaceNotFound(id)) if id == "missing"
    ));
    assert!(matches!(
        set_pinned(&mut connection, "missing", true),
        Err(StorageError::SpaceNotFound(_))
    ));
}

/// The names are sealed: the order is decided in Rust, case aside.
#[test]
fn spaces_list_pinned_first_then_by_name_case_aside() {
    let mut connection = open_in_memory().unwrap();
    for name in ["zebra", "Alpha", "beta", "Gamma"] {
        create(&mut connection, name).unwrap();
    }
    let id = |connection: &mut Library, name: &str| {
        let spaces = list(connection).unwrap();
        spaces
            .into_iter()
            .find(|space| space.name == name)
            .unwrap()
            .id
    };
    let (zebra, gamma) = (id(&mut connection, "zebra"), id(&mut connection, "Gamma"));

    let pinned = set_pinned(&mut connection, &zebra, true).unwrap();
    set_pinned(&mut connection, &gamma, true).unwrap();

    assert!(pinned.pinned);
    assert_eq!(names(&mut connection), ["Gamma", "zebra", "Alpha", "beta"]);
    set_pinned(&mut connection, &gamma, false).unwrap();
    assert_eq!(names(&mut connection), ["zebra", "Alpha", "beta", "Gamma"]);
}

#[test]
fn a_space_s_contents_are_its_live_notes_and_its_folders() {
    let mut connection = open_in_memory().unwrap();
    let work = create(&mut connection, "Work").unwrap().id;
    let home = create(&mut connection, "Home").unwrap().id;
    folder_in(&mut connection, &work, "Infra");
    note_in(&mut connection, &work, None);
    let trashed = note_in(&mut connection, &work, None);
    note_store::trash::trash(&mut connection, &trashed, t1()).unwrap();
    note_in(&mut connection, &home, None);

    assert_eq!(
        contents(&mut connection, &work).unwrap(),
        SpaceContents {
            notes: 1,
            folders: 1
        }
    );
    assert!(matches!(
        contents(&mut connection, "missing"),
        Err(StorageError::SpaceNotFound(_))
    ));
}

/// The notes move to the refuge, out of their folder, the trashed ones too; the folders go.
#[test]
fn deleting_a_space_gives_its_notes_to_the_refuge_and_takes_its_folders() {
    let mut connection = open_in_memory().unwrap();
    let work = create(&mut connection, "Work").unwrap().id;
    let home = create(&mut connection, "Home").unwrap().id;
    let folder = folder_in(&mut connection, &work, "Infra");
    let filed = note_in(&mut connection, &work, Some(folder));
    let trashed = note_in(&mut connection, &work, None);
    note_store::trash::trash(&mut connection, &trashed, t1()).unwrap();
    let already_home = note_in(&mut connection, &home, None);

    let moved = delete(&mut connection, &work, &home, None).unwrap();

    assert_eq!(moved, 1);
    assert_eq!(names(&mut connection), ["Home"]);
    let read = note_store::get(&mut connection, &filed).unwrap();
    assert_eq!(
        (read.space_id.as_str(), read.folder_id),
        (home.as_str(), None)
    );
    assert_eq!(read.updated_at, t0());
    let trashed_space: String = notes::table
        .find(&trashed)
        .select(notes::space_id)
        .first(connection.db())
        .unwrap();
    assert_eq!(trashed_space, home);
    assert!(
        engine::folders::store::list(&mut connection, None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        note_store::get(&mut connection, &already_home)
            .unwrap()
            .space_id,
        home
    );
}

#[test]
fn deleting_a_space_may_send_its_live_notes_to_the_trash_on_the_way() {
    let mut connection = open_in_memory().unwrap();
    let work = create(&mut connection, "Work").unwrap().id;
    let home = create(&mut connection, "Home").unwrap().id;
    let first = note_in(&mut connection, &work, None);
    note_in(&mut connection, &work, None);
    let resident = note_in(&mut connection, &home, None);

    let trashed = delete(&mut connection, &work, &home, Some(t1())).unwrap();

    assert_eq!(trashed, 2);
    let in_trash = note_store::trash::list_trashed(&mut connection).unwrap();
    assert_eq!(in_trash.len(), 2);
    assert!(
        in_trash
            .iter()
            .all(|(note, at)| note.space_id == home && *at == t1())
    );
    assert!(in_trash.iter().any(|(note, _)| note.id == first));
    assert!(note_store::get(&mut connection, &resident).is_ok());
}

#[test]
fn deleting_into_a_refuge_that_does_not_exist_changes_nothing() {
    let mut connection = open_in_memory().unwrap();
    let work = create(&mut connection, "Work").unwrap().id;
    let id = note_in(&mut connection, &work, None);

    assert!(matches!(
        delete(&mut connection, &work, "nowhere", None),
        Err(StorageError::SpaceNotFound(space)) if space == "nowhere"
    ));
    assert_eq!(names(&mut connection), ["Work"]);
    assert_eq!(
        note_store::get(&mut connection, &id).unwrap().space_id,
        work
    );
}

#[test]
fn deleting_a_space_that_is_not_there_fails_by_name() {
    let mut connection = open_in_memory().unwrap();
    let home = create(&mut connection, "Home").unwrap().id;

    assert!(matches!(
        delete(&mut connection, "missing", &home, None),
        Err(StorageError::SpaceNotFound(id)) if id == "missing"
    ));
}
