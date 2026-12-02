use engine::attachments::{attach_file, list_attachments};
use engine::error::ErrorCode;
use engine::folders::create_folder;
use engine::folders::model::FolderDraft;
use engine::notes::model::{HeldNotes, NoteDraft};
use engine::notes::{create_note, get_note, list_trash, restore_notes};
use engine::spaces::model::{SpaceContents, SpaceDraft};
use engine::spaces::{
    count_space_contents, create_space, delete_space, list_spaces, pin_space, rename_space,
};

use super::common::snippet;
use super::{Session, code};

fn named(name: &str) -> SpaceDraft {
    SpaceDraft {
        name: name.to_string(),
    }
}

#[test]
fn nothing_answers_before_a_library_is_open() {
    let session = Session::locked();

    let codes = [
        code(session.call(list_spaces)),
        code(session.call(|e| create_space(e, &named("Work")))),
        code(session.call(|e| rename_space(e, "s", &named("Work")))),
        code(session.call(|e| pin_space(e, "s", true))),
        code(session.call(|e| count_space_contents(e, "s"))),
        code(session.call(|e| delete_space(e, "s", "t", HeldNotes::Keep))),
    ];

    assert!(
        codes.iter().all(|found| *found == ErrorCode::Locked),
        "{codes:?}"
    );
}

/// Checked before the lock: a blank name or a space as its own refuge never reaches it.
#[test]
fn a_blank_name_or_a_space_as_its_own_refuge_is_refused_as_input_first() {
    let session = Session::locked();

    for answer in [
        code(session.call(|e| create_space(e, &named("  ")))),
        code(session.call(|e| rename_space(e, "s", &named("")))),
        code(session.call(|e| delete_space(e, "s", "s", HeldNotes::Keep))),
    ] {
        assert_eq!(answer, ErrorCode::InvalidInput);
    }
}

#[test]
fn a_space_is_created_trimmed_renamed_and_pinned_to_the_head_of_the_list() {
    let session = Session::open();
    session.space("Archive");
    let id = session
        .call(|e| create_space(e, &named("  Personal ")))
        .unwrap()
        .id;

    let renamed = session
        .call(|e| rename_space(e, &id, &named(" Work ")))
        .unwrap();
    let pinned = session.call(|e| pin_space(e, &id, true)).unwrap();

    assert_eq!(renamed.name, "Work");
    assert!(pinned.pinned);
    assert_eq!(session.spaces(), ["Work", "Archive"]);
}

#[test]
fn a_name_taken_or_a_space_gone_is_answered_by_its_code() {
    let session = Session::open();
    session.space("Work");

    assert_eq!(
        code(session.call(|e| create_space(e, &named("work")))),
        ErrorCode::DuplicateSpaceName
    );
    assert_eq!(
        code(session.call(|e| rename_space(e, "missing", &named("x")))),
        ErrorCode::SpaceNotFound
    );
    assert_eq!(
        code(session.call(|e| count_space_contents(e, "missing"))),
        ErrorCode::SpaceNotFound
    );
}

#[test]
fn a_space_deleted_says_what_it_held_and_hands_its_notes_to_the_refuge() {
    let session = Session::open();
    let work = session.space("Work");
    let home = session.space("Home");
    let folder = FolderDraft {
        space_id: work.clone(),
        parent_id: None,
        name: "Infra".to_string(),
    };
    session.call(|e| create_folder(e, &folder)).unwrap();
    let id = session
        .call(|e| create_note(e, snippet(&work)))
        .unwrap()
        .note
        .id;
    session.wait(engine::index::fill);

    let held = session.call(|e| count_space_contents(e, &work)).unwrap();
    let moved = session
        .call(|e| delete_space(e, &work, &home, HeldNotes::Keep))
        .unwrap();

    assert_eq!(
        held,
        SpaceContents {
            notes: 1,
            folders: 1
        }
    );
    assert_eq!(moved, 1);
    assert_eq!(session.spaces(), ["Home"]);
    assert_eq!(session.call(|e| get_note(e, &id)).unwrap().space_id, home);
    assert_eq!(session.call(engine::Engine::index_matches_library), Ok(()));
}

/// Trashed, they still go to the refuge, which a restore brings them back into.
/// Nothing is erased: a note trashed on the way keeps its attachment and comes back into the
/// refuge, out of its folder; the refuge's own notes are not touched.
#[test]
fn a_space_deleted_with_its_notes_to_the_trash_lets_them_come_back_in_the_refuge() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let work = session.space("Work");
    let home = session.space("Home");
    let shelf = FolderDraft {
        space_id: work.clone(),
        parent_id: None,
        name: "Shelf".to_string(),
    };
    let shelf = session.call(|e| create_folder(e, &shelf)).unwrap().id;
    let filed = NoteDraft {
        folder_id: Some(shelf),
        ..snippet(&work)
    };
    let id = session.call(|e| create_note(e, filed)).unwrap().note.id;
    let resident = session
        .call(|e| create_note(e, snippet(&home)))
        .unwrap()
        .note
        .id;
    let picture = scratch.path().join("capture.png");
    std::fs::write(&picture, b"\x89PNG").unwrap();
    let path = picture.to_string_lossy().to_string();
    session.wait(|e| attach_file(e, id.clone(), path)).unwrap();

    let trashed = session
        .call(|e| delete_space(e, &work, &home, HeldNotes::Trash))
        .unwrap();

    assert_eq!(trashed, 1);
    let trash = session.call(|e| list_trash(e, "")).unwrap();
    assert_eq!(
        trash.iter().map(|row| &row.note.id).collect::<Vec<_>>(),
        [&id]
    );
    assert!(session.call(|e| get_note(e, &resident)).is_ok());
    session
        .call(|e| restore_notes(e, std::slice::from_ref(&id)))
        .unwrap();
    let back = session.call(|e| get_note(e, &id)).unwrap();
    assert_eq!(
        (back.space_id.as_str(), back.folder_id.as_deref()),
        (home.as_str(), None)
    );
    assert_eq!(session.call(|e| list_attachments(e, &id)).unwrap().len(), 1);
}

#[test]
fn a_space_deleted_into_a_refuge_that_does_not_exist_is_answered_by_its_code() {
    let session = Session::open();
    let work = session.space("Work");

    assert_eq!(
        code(session.call(|e| delete_space(e, &work, "nowhere", HeldNotes::Keep))),
        ErrorCode::SpaceNotFound
    );
    assert_eq!(session.spaces(), ["Work"]);
}
