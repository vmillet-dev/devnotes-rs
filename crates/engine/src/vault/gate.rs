//! The one way in: a library opened under its key and handed to the connection `Mutex`.

use std::path::Path;

use crate::count::saturating_u32;
use crate::db::{self, Db};
use crate::error::{FileContext, StorageError};

use super::key::{Cost, Vault};
use super::{PassphraseChange, VaultState, file};

pub(super) fn state_of(directory: &Path) -> VaultState {
    if file::exists(directory) {
        VaultState::Locked
    } else if directory.join(crate::layout::DATABASE).exists() {
        VaultState::KeyMissing
    } else {
        VaultState::Absent
    }
}

pub(super) fn create(
    passphrase: &str,
    directory: &Path,
    db: &Db,
    cost: Cost,
) -> Result<(), StorageError> {
    // The directory in the error: a full disk or a permission reaches this first, in a folder
    // the user has never opened.
    std::fs::create_dir_all(directory).context(directory.display())?;
    refuse_a_database_without_its_key(directory)?;

    let vault = file::create(directory, passphrase, cost)?;

    install(directory, db, vault)
}

/// A database here without a key file lost it, or predates encryption (before 0.2.0). A new
/// key over it would open nothing it holds, so it is answered as damaged, which the gate
/// offers to set aside.
fn refuse_a_database_without_its_key(directory: &Path) -> Result<(), StorageError> {
    if directory.join(crate::layout::DATABASE).exists() {
        return Err(StorageError::Damaged(format!(
            "{}: a library is here without its key file",
            directory.display()
        )));
    }

    Ok(())
}

pub(super) fn unlock(passphrase: &str, directory: &Path, db: &Db) -> Result<(), StorageError> {
    let vault = file::unlock(directory, passphrase)?;

    install(directory, db, vault)
}

pub(super) fn change(
    current: &str,
    next: &str,
    db: &Db,
    cost: Cost,
) -> Result<PassphraseChange, StorageError> {
    // Asked and released: the derivations below cost tens of milliseconds each.
    let directory = db
        .lock()
        .map_err(|_| StorageError::Unavailable)?
        .as_ref()
        .ok_or(StorageError::Locked)?
        .directory()
        .to_path_buf();
    // The live file first, and the change fails here if it cannot be written: it is the only
    // one whose loss is fatal. A copy that resists is counted instead (`backup::copies::rewrap`).
    let vault = file::change_passphrase(&directory, current, next, cost)?;
    let copies = crate::backup::copies::rewrap(&directory, &vault, next, cost);

    Ok(PassphraseChange {
        backups_rewrapped: saturating_u32(copies.done),
        backups_left: saturating_u32(copies.left),
    })
}

/// Opens the library under the key and hands it over; the caller runs the sweeps. Creates
/// `attachments/`, which every writer and the startup sweep then assume.
fn install(directory: &Path, db: &Db, vault: Vault) -> Result<(), StorageError> {
    let library = db::open(&directory.join(crate::layout::DATABASE), vault)?;
    let attachments = crate::attachments::files::directory(&library);
    std::fs::create_dir_all(&attachments).context(attachments.display())?;

    {
        let mut held = db.lock().map_err(|_| StorageError::Unavailable)?;
        // The front gates on `vault_state`, so a second unlock is a race: keep the first.
        if held.is_none() {
            *held = Some(library);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHRASE: &str = "a passphrase";

    /// A scratch library folder and the empty connection slot the gate fills.
    fn folder() -> (tempfile::TempDir, Db) {
        (tempfile::tempdir().unwrap(), std::sync::Mutex::new(None))
    }

    fn is_open(db: &Db) -> bool {
        db.lock().unwrap().is_some()
    }

    fn close(db: &Db) {
        *db.lock().unwrap() = None;
    }

    /// ⚠️ A database without its key file is neither new nor locked: asking for a new phrase
    /// would be the first step towards a key that opens nothing it holds.
    #[test]
    fn a_folder_is_new_locked_or_missing_its_key_by_what_it_holds() {
        let (scratch, db) = folder();
        let directory = scratch.path();

        assert_eq!(state_of(directory), VaultState::Absent);
        create(PHRASE, directory, &db, Cost::FOR_TESTS).unwrap();
        close(&db);
        assert_eq!(state_of(directory), VaultState::Locked);
        std::fs::remove_file(file::path_in(directory)).unwrap();
        assert_eq!(state_of(directory), VaultState::KeyMissing);
    }

    /// Created, the library is open, with its attachments folder made for every writer.
    #[test]
    fn a_library_created_is_open_and_its_attachments_folder_is_there() {
        let (scratch, db) = folder();
        let directory = scratch.path().join("nested").join("library");

        create(PHRASE, &directory, &db, Cost::FOR_TESTS).unwrap();

        assert!(is_open(&db));
        assert!(directory.join(crate::layout::ATTACHMENTS).is_dir());
    }

    #[test]
    fn a_library_unlocks_with_its_phrase_alone() {
        let (scratch, db) = folder();
        create(PHRASE, scratch.path(), &db, Cost::FOR_TESTS).unwrap();
        close(&db);

        let wrong = unlock("not the phrase", scratch.path(), &db);

        assert!(matches!(wrong, Err(StorageError::WrongPassphrase)));
        assert!(!is_open(&db));
        unlock(PHRASE, scratch.path(), &db).unwrap();
        assert!(is_open(&db));
    }

    /// The key file is the only way into the notes beside it: never written over, and a
    /// database without one is answered as damaged rather than given a new key.
    #[test]
    fn a_library_is_never_created_over_a_key_file_or_a_database() {
        let (scratch, db) = folder();
        let directory = scratch.path();
        create(PHRASE, directory, &db, Cost::FOR_TESTS).unwrap();
        close(&db);
        let database = directory.join(crate::layout::DATABASE);
        let key = file::path_in(directory);

        let over_both = create("another phrase", directory, &db, Cost::FOR_TESTS);
        let kept = std::fs::read(&database).unwrap();
        std::fs::rename(&database, directory.join("aside")).unwrap();
        let over_the_key = create("another phrase", directory, &db, Cost::FOR_TESTS);
        std::fs::rename(directory.join("aside"), &database).unwrap();
        std::fs::remove_file(&key).unwrap();
        let over_the_database = create("another phrase", directory, &db, Cost::FOR_TESTS);

        assert!(over_both.is_err());
        assert!(matches!(over_the_key, Err(StorageError::Vault(_))));
        assert!(matches!(over_the_database, Err(StorageError::Damaged(_))));
        assert_eq!(std::fs::read(&database).unwrap(), kept);
        assert!(!is_open(&db));
    }

    /// Not a re-encryption: the key is rewrapped, and the library stays open on it.
    #[test]
    fn a_changed_phrase_opens_the_library_and_the_retired_one_no_longer_does() {
        let (scratch, db) = folder();
        create(PHRASE, scratch.path(), &db, Cost::FOR_TESTS).unwrap();

        let changed = change(PHRASE, "the next passphrase", &db, Cost::FOR_TESTS).unwrap();

        assert_eq!((changed.backups_rewrapped, changed.backups_left), (0, 0));
        assert!(is_open(&db));
        close(&db);
        assert!(matches!(
            unlock(PHRASE, scratch.path(), &db),
            Err(StorageError::WrongPassphrase)
        ));
        unlock("the next passphrase", scratch.path(), &db).unwrap();
    }

    #[test]
    fn a_phrase_is_changed_only_on_an_open_library_and_from_its_current_one() {
        let (scratch, db) = folder();
        create(PHRASE, scratch.path(), &db, Cost::FOR_TESTS).unwrap();

        let wrong = change(
            "not the phrase",
            "the next passphrase",
            &db,
            Cost::FOR_TESTS,
        );
        close(&db);
        let closed = change(PHRASE, "the next passphrase", &db, Cost::FOR_TESTS);

        assert!(matches!(wrong, Err(StorageError::WrongPassphrase)));
        assert!(matches!(closed, Err(StorageError::Locked)));
        unlock(PHRASE, scratch.path(), &db).unwrap();
    }
}
