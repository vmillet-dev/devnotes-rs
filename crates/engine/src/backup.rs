//! A rolling copy of the library, taken at launch.
//!
//! The trash protects a note, not the file: this covers an emptied trash or a botched
//! update, not a dead disk. ⚠️ `VACUUM INTO` rather than a file copy: under WAL the database
//! file alone is not a consistent snapshot, and a copy can open short of what was written.

pub mod copies;

use std::path::PathBuf;

use chrono::{DateTime, Utc};

use crate::Engine;
use crate::db::{Db, Library, lock};
use crate::error::{AppError, StorageError};
use copies::{Backup, list, openable, replace, rotate};

/// The launch copy, when the person wants them. Never fatal: a library that cannot be copied
/// still has to open.
pub(crate) fn take(wanted: bool, db: &Db) {
    if wanted {
        copy(db);
    }
}

fn copy(db: &Db) {
    let mut connection = match crate::db::lock(db) {
        Ok(connection) => connection,
        Err(error) => {
            log::warn!("No backup taken: {error}");
            return;
        }
    };
    let directory = connection.directory().to_path_buf();

    match rotate(&directory, &mut connection, Utc::now()) {
        // The copy's name alone: its path holds the person's home.
        Ok(Some(target)) => {
            log::info!("Library copied: {}", target.file_name().unwrap_or_default().display());
        }
        Ok(None) => {}
        Err(error) => log::warn!("No backup taken: {error}"),
    }
}

/// Lets go of the oldest copies, once the library was read through and what it is worth is known.
pub(crate) fn prune(library: &Library, damaged: bool) {
    copies::prune(library.directory(), Utc::now(), damaged);
}

/// The copies that exist, newest first, for the panel that lists them.
pub fn list_backups(engine: &Engine) -> Result<Vec<Backup>, AppError> {
    let db = &engine.db;
    Ok(list(lock(db)?.directory()))
}

/// Puts a copy back, and answers where the library it replaced was moved to.
///
/// ⚠️ Closes the library first, under the lock every command takes: renaming a database out
/// from under a live connection loses it. Every command then answers `Locked`, which sends
/// the interface back to the gate to ask for the restored copy's phrase.
pub fn restore_backup(engine: &Engine, id: &str) -> Result<String, AppError> {
    let db = &engine.db;
    engine.let_go_of_the_network();

    Ok(restore(db, id, Utc::now())?.to_string_lossy().to_string())
}

fn restore(db: &Db, id: &str, now: DateTime<Utc>) -> Result<PathBuf, StorageError> {
    let mut open = db.lock().map_err(|_| StorageError::Unavailable)?;
    let directory = open.as_ref().ok_or(StorageError::Locked)?.directory().to_path_buf();
    // Refused while the library is open: it stays so.
    openable(&directory, id)?;
    // Dropped before a single file moves, and the lock held for the whole swap.
    *open = None;

    replace(&directory, id, now)
}
