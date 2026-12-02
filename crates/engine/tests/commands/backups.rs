use std::path::Path;

use chrono::{TimeDelta, Utc};
use diesel::prelude::*;
use engine::backup::{list_backups, restore_backup, take_restored_aside};
use engine::db::schema::notes as notes_table;
use engine::error::ErrorCode;
use engine::libraries::open_library_directory;
use engine::notes::store::trash::trashed_ids;
use engine::notes::{create_note, delete_note, get_note, list_trash};
use engine::spaces::list_spaces;
use engine::vault::{VaultState, create_vault, secret, unlock_vault, vault_state};

use super::common::snippet;
use super::{Session, code};

const PHRASE: &str = "correct horse battery staple";

/// A library created at the gate, as on a first launch: its key file beside it.
fn created(copies: bool) -> Session {
    let session = Session::locked();
    session.engine.keep_launch_copies(copies);
    session
        .call(|e| create_vault(e, secret(PHRASE.to_owned())))
        .unwrap();

    session
}

/// The next launch: the library closed with the process, then unlocked.
fn relaunch(session: &Session) {
    *session.engine.db().lock().unwrap() = None;
    session
        .call(|e| unlock_vault(e, secret(PHRASE.to_owned())))
        .unwrap();
}

fn a_note(session: &Session) -> String {
    let space = session.space("Copied");

    session
        .call(|e| create_note(e, snippet(&space)))
        .unwrap()
        .note
        .id
}

fn newest_copy(session: &Session) -> String {
    session.call(list_backups).unwrap().remove(0).id
}

#[test]
fn copies_answer_locked_before_a_library_is_open() {
    let session = Session::locked();

    assert_eq!(code(session.call(list_backups)), ErrorCode::Locked);
    assert_eq!(
        code(session.call(|e| restore_backup(e, "2026-07-25_09-00-00"))),
        ErrorCode::Locked
    );
    assert_eq!(session.call(take_restored_aside), None);
}

/// The person's setting reaches the core as a flag: off, the unlock takes no copy.
#[test]
fn the_launch_copy_is_taken_only_while_the_setting_wants_it() {
    let off = created(false);
    let on = created(true);

    assert!(off.call(list_backups).unwrap().is_empty());
    let taken = on.call(list_backups).unwrap();
    assert_eq!(taken.len(), 1);
    assert!(taken[0].openable);
}

/// ⚠️ Taken before the launch sweeps: a copy is worth most holding what retention purges.
#[test]
fn the_launch_copy_holds_what_the_launch_purges_from_the_trash() {
    let session = created(false);
    let note = a_note(&session);
    session.call(|e| delete_note(e, &note)).unwrap();
    let long_ago = engine::db::iso8601::format(Utc::now() - TimeDelta::days(40));
    {
        let mut db = session.engine.db().lock().unwrap();
        diesel::update(notes_table::table.filter(notes_table::id.eq(&note)))
            .set(notes_table::deleted_at.eq(long_ago))
            .execute(db.as_mut().unwrap().db())
            .unwrap();
    }
    session.engine.keep_launch_copies(true);

    relaunch(&session);

    assert!(session.call(|e| list_trash(e, "")).unwrap().is_empty());
    let directory = session.call(open_library_directory).unwrap();
    let copy = directory.join("backups").join(newest_copy(&session));
    let vault = engine::vault::file::unlock(&copy, PHRASE).unwrap();
    let mut copied = engine::db::open(&copy.join("devnotes.sqlite3"), vault).unwrap();
    assert_eq!(trashed_ids(&mut copied).unwrap(), [note]);
}

/// ⚠️ Never fatal: a library that cannot be copied still has to open.
#[test]
fn a_library_whose_copy_cannot_be_written_still_opens() {
    let session = created(false);
    let directory = session.call(open_library_directory).unwrap();
    std::fs::write(directory.join("backups"), b"not a folder").unwrap();
    session.engine.keep_launch_copies(true);

    relaunch(&session);

    assert_eq!(session.call(vault_state).unwrap(), VaultState::Unlocked);
    assert!(session.call(list_backups).unwrap().is_empty());
}

/// ⚠️ Closed before a file moves: every command then answers `Locked`, which sends the
/// interface back to the gate for the copy's phrase. The index of the library replaced goes
/// with it, and the page the restore reloads is told once where that library went.
#[test]
fn a_copy_put_back_closes_the_library_and_says_once_where_the_live_one_went() {
    let session = created(true);
    let directory = session.call(open_library_directory).unwrap();
    let copy = newest_copy(&session);
    let since = a_note(&session);
    session.wait(engine::index::fill);
    assert!(session.engine.indexed() > 0);

    let aside = session.call(|e| restore_backup(e, &copy)).unwrap();

    assert!(Path::new(&aside).starts_with(directory.join("replaced")));
    assert_eq!(code(session.call(list_spaces)), ErrorCode::Locked);
    assert_eq!(session.engine.indexed(), 0);
    assert_eq!(session.call(take_restored_aside), Some(aside));
    assert_eq!(session.call(take_restored_aside), None);
    session
        .call(|e| unlock_vault(e, secret(PHRASE.to_owned())))
        .unwrap();
    assert_eq!(
        code(session.call(|e| get_note(e, &since))),
        ErrorCode::NoteNotFound
    );
}

/// A copy gone since the list was drawn is answered by its code, and the page told nothing.
#[test]
fn a_copy_not_there_is_not_put_back() {
    let session = created(true);
    let directory = session.call(open_library_directory).unwrap();

    let answer = session.call(|e| restore_backup(e, "2026-07-25_09-00-00"));

    assert_eq!(code(answer), ErrorCode::BackupNotFound);
    assert_eq!(session.call(take_restored_aside), None);
    assert!(!directory.join("replaced").exists());
}
