//! What to do with a library that will not open.
//!
//! The other half of the integrity check: without a way out, a library that will not open
//! leaves deleting a file by hand as the only move.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::Text;

use crate::Engine;
use crate::db::Db;
use crate::error::{AppError, FileContext, StorageError};
use crate::layout::{self, ARCHIVED, ATTACHMENTS, DAMAGED, DATABASE, DATABASE_SIDECARS, KEY_FILE};

/// Why a library is being set aside, which is what decides what travels with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    /// SQLite says the file is corrupt. The phrase still works, so `vault.json` stays and the
    /// rescued copy opens under it.
    Damaged,
    /// The phrase was forgotten. `vault.json` travels: it is the only thing that phrase would
    /// ever open again. Nothing is rescued, since the file is sealed.
    Forgotten,
}

impl Reason {
    fn directory(self) -> &'static str {
        match self {
            Self::Damaged => DAMAGED,
            Self::Forgotten => ARCHIVED,
        }
    }
}

/// The name the rescued copy takes, beside the file it was rescued from.
const RESCUED: &str = "rescued.sqlite3";

/// Best effort: `VACUUM INTO` often rescues most of a partly readable file, and the original
/// is set aside either way.
fn rescue(damaged: &Path, into: &Path) -> Option<PathBuf> {
    let mut connection = SqliteConnection::establish(&damaged.to_string_lossy()).ok()?;
    let target = into.join(RESCUED);

    diesel::sql_query("VACUUM INTO ?")
        .bind::<Text, _>(target.to_string_lossy().to_string())
        .execute(&mut connection)
        .ok()?;

    Some(target)
}

/// Moves a library aside and leaves the directory ready for a fresh one.
///
/// The attachments go too, whatever the reason: a fresh library would call them orphans and
/// the startup sweep would delete them. ⚠️ `vault.json` is [`Reason`]'s to decide, and the two
/// answers are opposite: getting it wrong either way loses the library for good.
pub(crate) fn set_aside(
    directory: &Path,
    reason: Reason,
    now: DateTime<Utc>,
) -> Result<PathBuf, StorageError> {
    let database = directory.join(DATABASE);
    if !database.exists() {
        return Err(StorageError::NothingToSetAside(
            database.display().to_string(),
        ));
    }

    let target = directory.join(reason.directory()).join(layout::stamp(now));
    std::fs::create_dir_all(&target).context(target.display())?;

    if reason == Reason::Damaged {
        // Before the move, while SQLite still finds its sidecars beside the file.
        rescue(&database, &target);
    }

    std::fs::rename(&database, target.join(DATABASE)).context(database.display())?;

    for sidecar in DATABASE_SIDECARS {
        // Absent is the ordinary case: a clean shutdown leaves neither.
        let _ = std::fs::rename(directory.join(sidecar), target.join(sidecar));
    }

    if reason == Reason::Forgotten {
        std::fs::rename(directory.join(KEY_FILE), target.join(KEY_FILE)).context(KEY_FILE)?;
    }

    let attachments = directory.join(ATTACHMENTS);
    if attachments.is_dir() {
        std::fs::rename(&attachments, target.join(ATTACHMENTS)).context(attachments.display())?;
    }

    Ok(target)
}

/// Refused on an open library: moving a database under a live connection loses it.
fn set_aside_closed(directory: &Path, db: &Db, reason: Reason) -> Result<String, StorageError> {
    if db.lock().map_err(|_| StorageError::Unavailable)?.is_some() {
        return Err(StorageError::LibraryOpen);
    }

    let target = set_aside(directory, reason, Utc::now())?;

    Ok(target.to_string_lossy().to_string())
}

/// Sets the damaged library aside so the next unlock starts on a fresh one.
///
/// Answers the folder it moved everything into, so the interface can say where.
pub fn set_aside_damaged_library(engine: &Engine) -> Result<String, AppError> {
    let db = &engine.db;
    let directory = crate::libraries::open_directory(engine)?;

    Ok(set_aside_closed(&directory, db, Reason::Damaged)?)
}

/// Archives a library whose passphrase was forgotten, so a fresh one can be started.
///
/// Nothing is recovered: the notes leave sealed, under the forgotten phrase, and `vault.json`
/// goes with them for the day the phrase comes back.
pub fn archive_locked_library(engine: &Engine) -> Result<String, AppError> {
    let db = &engine.db;
    let directory = crate::libraries::open_directory(engine)?;

    Ok(set_aside_closed(&directory, db, Reason::Forgotten)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::model::{NoteDraft, NoteLifecycle};
    use crate::notes::store as notes;
    use crate::spaces::store as spaces;
    use crate::vault::file;
    use crate::vault::key::Cost;

    const PHRASE: &str = "a passphrase";

    fn now() -> DateTime<Utc> {
        crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap()
    }

    /// A closed library as a real one is: one note, its key file, one attachment.
    fn library(directory: &Path) {
        let vault = file::create(directory, PHRASE, Cost::FOR_TESTS).unwrap();
        let mut connection = crate::db::open(&directory.join(DATABASE), vault).unwrap();
        let space = spaces::create(&mut connection, "Work").unwrap().id;
        let draft = NoteDraft {
            space_id: space,
            folder_id: None,
            title: "Kept".to_string(),
            language: crate::notes::language::Language::Txt,
            content: "psql -h prod".to_string(),
            source: String::new(),
            tags: Vec::new(),
            pinned: false,
            lifecycle: NoteLifecycle::Permanent,
            kind: crate::notes::kind::NoteKind::Snippet,
            priority: crate::notes::priority::Priority::None,
            items: Vec::new(),
        };
        notes::create(&mut connection, draft, now()).unwrap();
        std::fs::create_dir_all(directory.join(ATTACHMENTS)).unwrap();
        std::fs::write(directory.join(ATTACHMENTS).join("a-1.png"), b"png").unwrap();
    }

    /// ⚠️ The key file is the reason's to decide, and the two answers are opposite: a damaged
    /// file leaves it for the fresh library its phrase still opens, a forgotten phrase takes
    /// it, the only thing that phrase would open again. The attachments go either way: a fresh
    /// library would sweep them as orphans. Nothing of the old database stays for the fresh
    /// one to read: its sidecars travel, or the rescue has already read them in.
    #[test]
    fn a_library_is_set_aside_under_its_reason_with_the_key_file_its_reason_decides() {
        for (reason, folder, key_travels) in [
            (Reason::Damaged, DAMAGED, false),
            (Reason::Forgotten, ARCHIVED, true),
        ] {
            let scratch = tempfile::tempdir().unwrap();
            let directory = scratch.path();
            library(directory);
            for sidecar in DATABASE_SIDECARS {
                std::fs::write(directory.join(sidecar), b"").unwrap();
            }

            let target = set_aside(directory, reason, now()).unwrap();

            assert_eq!(target, directory.join(folder).join(layout::stamp(now())));
            for name in [DATABASE, ATTACHMENTS] {
                assert!(target.join(name).exists(), "{reason:?}: {name} stayed");
            }
            for name in DATABASE_SIDECARS.iter().chain(&[DATABASE, ATTACHMENTS]) {
                assert!(
                    !directory.join(name).exists(),
                    "{reason:?}: {name} left behind"
                );
            }
            assert_eq!(target.join(KEY_FILE).exists(), key_travels, "{reason:?}");
            assert_eq!(
                directory.join(KEY_FILE).exists(),
                !key_travels,
                "{reason:?}"
            );
        }
    }

    /// Damaged, what SQLite can still read is copied out beside the original, and opens under
    /// the phrase that stays; a forgotten phrase rescues nothing, the file being sealed.
    #[test]
    fn a_damaged_library_leaves_a_rescued_copy_that_opens_under_its_key() {
        let scratch = tempfile::tempdir().unwrap();
        library(scratch.path());
        let forgotten = tempfile::tempdir().unwrap();
        library(forgotten.path());

        let damaged = set_aside(scratch.path(), Reason::Damaged, now()).unwrap();
        let archived = set_aside(forgotten.path(), Reason::Forgotten, now()).unwrap();

        let vault = file::unlock(scratch.path(), PHRASE).unwrap();
        let mut rescued = crate::db::open(&damaged.join(RESCUED), vault).unwrap();
        assert_eq!(notes::count_live(&mut rescued).unwrap(), 1);
        assert!(!archived.join(RESCUED).exists());
    }

    /// The notes leave sealed under the forgotten phrase, with the one key file it opens.
    #[test]
    fn a_library_archived_opens_on_the_day_its_phrase_comes_back() {
        let scratch = tempfile::tempdir().unwrap();
        library(scratch.path());

        let archived = set_aside(scratch.path(), Reason::Forgotten, now()).unwrap();

        let vault = file::unlock(&archived, PHRASE).unwrap();
        let mut found = crate::db::open(&archived.join(DATABASE), vault).unwrap();
        assert_eq!(notes::count_live(&mut found).unwrap(), 1);
    }

    /// Best effort: a file SQLite cannot read at all is still set aside.
    #[test]
    fn a_file_nothing_can_be_rescued_from_is_set_aside_all_the_same() {
        let scratch = tempfile::tempdir().unwrap();
        std::fs::write(scratch.path().join(DATABASE), b"not a database").unwrap();

        let target = set_aside(scratch.path(), Reason::Damaged, now()).unwrap();

        assert_eq!(
            std::fs::read(target.join(DATABASE)).unwrap(),
            b"not a database"
        );
        assert!(!target.join(RESCUED).exists());
        assert!(!scratch.path().join(DATABASE).exists());
    }

    #[test]
    fn a_folder_without_a_database_has_nothing_to_set_aside() {
        let scratch = tempfile::tempdir().unwrap();
        std::fs::write(scratch.path().join(KEY_FILE), b"{}").unwrap();

        let refused = set_aside(scratch.path(), Reason::Forgotten, now());

        assert!(matches!(refused, Err(StorageError::NothingToSetAside(_))));
        assert!(!scratch.path().join(ARCHIVED).exists());
        assert!(scratch.path().join(KEY_FILE).is_file());
    }
}
