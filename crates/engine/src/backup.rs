//! A rolling copy of the library, taken at launch.
//!
//! The trash protects a note, not the file: this covers an emptied trash or a botched
//! update, not a dead disk. ⚠️ `VACUUM INTO` rather than a file copy: under WAL the database
//! file alone is not a consistent snapshot, and a copy can open short of what was written.

pub mod copies;

use std::path::PathBuf;
use std::sync::Mutex;

use chrono::{DateTime, Utc};

use crate::Engine;
use crate::db::{Db, lock};
use crate::error::{AppError, StorageError};
use copies::{Backup, list, replace, rotate};

/// Where the library the last restore replaced went, kept for the page the restore reloads:
/// nothing in the page survives the reload on every platform.
#[derive(Default)]
pub struct Restored(Mutex<Option<String>>);

impl Restored {
    fn keep(&self, aside: String) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = Some(aside);
        }
    }

    fn take(&self) -> Option<String> {
        self.0.lock().ok().and_then(|mut kept| kept.take())
    }
}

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
        Ok(Some(target)) => log::info!("Library copied to {}", target.display()),
        Ok(None) => {}
        Err(error) => log::warn!("No backup taken: {error}"),
    }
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
    let aside = restore(db, id, Utc::now())?.to_string_lossy().to_string();
    engine.restored.keep(aside.clone());

    Ok(aside)
}

/// Where the library the last restore replaced went, once: the page it reloaded says it.
pub fn take_restored_aside(engine: &Engine) -> Option<String> {
    engine.restored.take()
}

fn restore(db: &Db, id: &str, now: DateTime<Utc>) -> Result<PathBuf, StorageError> {
    let mut open = db.lock().map_err(|_| StorageError::Unavailable)?;
    let directory = open
        .as_ref()
        .ok_or(StorageError::Locked)?
        .directory()
        .to_path_buf();
    // Dropped before a single file moves, and the lock held for the whole swap.
    *open = None;

    replace(&directory, id, now)
}
