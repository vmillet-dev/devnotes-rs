use std::path::{Path, PathBuf};

use engine::error::ErrorCode;
use engine::libraries::open_library_directory;
use engine::recovery::{archive_locked_library, set_aside_damaged_library};
use engine::vault::{VaultState, create_vault, secret, unlock_vault, vault_state};

use super::{Session, code};

const PHRASE: &str = "correct horse battery staple";

/// A library created at the gate, then closed with the process: where it lives.
fn closed_library(session: &Session) -> PathBuf {
    session.engine.keep_launch_copies(false);
    session
        .call(|e| create_vault(e, secret(PHRASE.to_owned())))
        .unwrap();
    let directory = session.call(open_library_directory).unwrap();
    *session.engine.db().lock().unwrap() = None;

    directory
}

/// ⚠️ Moving a database under a live connection loses it.
#[test]
fn an_open_library_is_never_set_aside() {
    let session = Session::open();

    assert_eq!(
        code(session.call(set_aside_damaged_library)),
        ErrorCode::LibraryOpen
    );
    assert_eq!(
        code(session.call(archive_locked_library)),
        ErrorCode::LibraryOpen
    );
}

/// Damaged, the phrase still works: the gate asks for it, and opens a fresh library under it.
#[test]
fn a_damaged_library_set_aside_leaves_the_gate_asking_for_the_same_phrase() {
    let session = Session::locked();
    let directory = closed_library(&session);

    let aside = session.call(set_aside_damaged_library).unwrap();

    assert!(Path::new(&aside).starts_with(directory.join("damaged")));
    assert_eq!(session.call(vault_state).unwrap(), VaultState::Locked);
    session
        .call(|e| unlock_vault(e, secret(PHRASE.to_owned())))
        .unwrap();
}

/// Forgotten, the key file leaves with the notes: the gate starts a fresh library on a new
/// phrase.
#[test]
fn a_forgotten_library_archived_leaves_the_gate_asking_for_a_new_phrase() {
    let session = Session::locked();
    let directory = closed_library(&session);

    let aside = session.call(archive_locked_library).unwrap();

    assert!(Path::new(&aside).starts_with(directory.join("archived")));
    assert_eq!(session.call(vault_state).unwrap(), VaultState::Absent);
    session
        .call(|e| create_vault(e, secret("another long passphrase".to_owned())))
        .unwrap();
}

#[test]
fn a_library_never_created_has_nothing_to_set_aside() {
    let session = Session::locked();

    assert_eq!(
        code(session.call(set_aside_damaged_library)),
        ErrorCode::NothingToSetAside
    );
}
