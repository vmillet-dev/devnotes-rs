//! The bytes on disk beside their records: where they live, how they arrive and how they go.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use uuid::Uuid;

use crate::count::saturating_u32;
use crate::db::{Db, Library, lock};
use crate::error::{FileContext, StorageError};
use crate::vault::key::Vault;

use super::model::{self, Attachment};
use super::{sealed, store};

/// Created when the library opens (`vault::gate::install`), so every writer can assume it.
pub fn directory(library: &Library) -> PathBuf {
    library.directory().join(crate::layout::ATTACHMENTS)
}

/// Deletes without reporting: a file already gone is the intended result.
pub(crate) fn remove_files(directory: &Path, stored_names: &[String]) {
    for name in stored_names {
        let path = directory.join(name);
        if let Err(error) = std::fs::remove_file(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("Attachment file {} not removed: {error}", path.display());
        }
    }
}

/// The limit is enforced by the read rather than by `metadata`, which a growing file would
/// outrun. One byte past it is enough to refuse.
pub(crate) fn read_within_limit(source: &str) -> Result<Vec<u8>, StorageError> {
    let reader = std::fs::File::open(source).context(source)?;

    let mut bytes = Vec::new();
    std::io::copy(&mut reader.take(model::MAX_BYTES + 1), &mut bytes).context(source)?;

    Ok(bytes)
}

/// A new attachment of `note_id`: `bytes` sealed beside the library, then recorded; their size
/// is the caller's to have validated. The file before the record, removed again if the
/// record fails: a record without a file is a broken thumbnail, a file without one is swept.
pub(crate) fn store_new(
    note_id: String,
    file_name: String,
    bytes: &[u8],
    db: &Db,
) -> Result<Attachment, StorageError> {
    let attachment = Attachment {
        id: Uuid::new_v4().to_string(),
        note_id,
        mime_type: model::mime_of(&file_name),
        file_name,
        byte_size: saturating_u32(bytes.len()),
        created_at: Utc::now(),
    };

    let mut connection = lock(db)?;
    let directory = directory(&connection);
    let destination = directory.join(attachment.stored_name());
    let (db, vault) = connection.split();

    let stored =
        sealed::write_sealed(vault, &destination, bytes).and_then(|_| store::create(db, vault, &attachment));
    if stored.is_err() {
        remove_files(&directory, &[attachment.stored_name()]);
    }

    stored.map(|()| attachment)
}

/// The record and its bytes, opened. The record is looked up first: opening a file nothing
/// refers to would read outside what the library knows.
pub fn read_plain(library: &mut Library, id: &str) -> Result<(Attachment, Vec<u8>), StorageError> {
    let (attachment, path, vault) = locate(library, id)?;

    Ok((attachment, sealed::read_sealed(&vault, &path)?))
}

/// The same for the read commands, with the lock held for the lookup alone: up to 10 MiB read
/// and opened is time every other command would spend waiting.
pub(crate) fn read_outside_lock(db: &Db, id: &str) -> Result<(Attachment, Vec<u8>), StorageError> {
    let (attachment, path, vault) = locate(&mut *lock(db)?, id)?;

    Ok((attachment, sealed::read_sealed(&vault, &path)?))
}

/// The decrypted copy the desktop opens, under `directory`. Named after the record: two
/// `capture.png` must not overwrite each other here either.
pub(crate) fn write_plaintext_copy(
    directory: &Path,
    attachment: &Attachment,
    bytes: &[u8],
) -> Result<PathBuf, StorageError> {
    std::fs::create_dir_all(directory).context("a directory for decrypted copies")?;

    let copy = directory.join(attachment.opened_copy());
    if let Some(folder) = copy.parent() {
        std::fs::create_dir_all(folder).context("a directory for decrypted copies")?;
    }
    std::fs::write(&copy, bytes).context(&attachment.file_name)?;

    Ok(copy)
}

/// In the clear, where the user chose: that is what "save as" means.
pub(crate) fn write_plain(path: &str, bytes: &[u8]) -> Result<(), StorageError> {
    std::fs::write(path, bytes).context(path)
}

fn locate(library: &mut Library, id: &str) -> Result<(Attachment, PathBuf, Arc<Vault>), StorageError> {
    let attachment =
        store::find(library, id)?.ok_or_else(|| StorageError::AttachmentNotFound(id.to_string()))?;
    let path = directory(library).join(attachment.stored_name());

    Ok((attachment, path, library.shared_vault()))
}

/// Files no record claims: an interrupted copy or a purge failing halfway leaves one.
pub fn sweep_orphan_files(db: &Db) -> Result<usize, StorageError> {
    let (directory, known) = {
        let mut connection = lock(db)?;
        (directory(&connection), store::all_stored_names(&mut connection)?)
    };

    let entries = std::fs::read_dir(&directory).context("attachments sweep")?;

    let orphans: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !known.contains(name))
        .collect();

    remove_files(&directory, &orphans);

    Ok(orphans.len())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A library on disk, its attachments directory made, holding one note: answered with the
    /// scratch directory that must outlive it, and the note's id.
    pub(crate) fn a_library_with_a_note() -> (tempfile::TempDir, Db, String) {
        let scratch = tempfile::tempdir().unwrap();
        let mut library = crate::db::open_in_memory()
            .unwrap()
            .with_directory(scratch.path().to_path_buf());
        let space = crate::spaces::store::create(&mut library, "Work").unwrap();
        let draft = crate::notes::model::NoteDraft {
            folder_id: None,
            title: "T".to_string(),
            language: crate::notes::language::Language::Txt,
            content: String::new(),
            source: String::new(),
            tags: Vec::new(),
            pinned: false,
            lifecycle: crate::notes::model::NoteLifecycle::Permanent,
            kind: crate::notes::kind::NoteKind::Snippet,
            priority: crate::notes::priority::Priority::None,
            items: Vec::new(),
            space_id: space.id,
        };
        let note = crate::notes::store::create(&mut library, draft, Utc::now()).unwrap();
        std::fs::create_dir_all(directory(&library)).unwrap();

        (scratch, std::sync::Mutex::new(Some(library)), note.id)
    }

    pub(crate) fn attachments_of(db: &Db) -> PathBuf {
        directory(&lock(db).unwrap())
    }

    fn listed(db: &Db, note_id: &str) -> Vec<Attachment> {
        store::list(&mut lock(db).unwrap(), note_id).unwrap()
    }

    #[test]
    fn attachments_live_in_the_library_s_own_directory() {
        let (scratch, db, _) = a_library_with_a_note();

        assert_eq!(attachments_of(&db), scratch.path().join(crate::layout::ATTACHMENTS));
    }

    /// Sealed like the rows beside it: the plain bytes are nowhere on disk.
    #[test]
    fn a_new_attachment_is_sealed_on_disk_and_recorded_with_its_plain_size_and_type() {
        let (_scratch, db, note_id) = a_library_with_a_note();
        let bytes = b"a credentials page";

        let stored = store_new(note_id.clone(), "capture.png".to_string(), bytes, &db).unwrap();

        let on_disk = std::fs::read(attachments_of(&db).join(stored.stored_name())).unwrap();
        assert!(!on_disk.windows(bytes.len()).any(|window| window == bytes));
        assert_eq!((stored.byte_size, stored.mime_type.as_str()), (18, "image/png"));
        assert_eq!(listed(&db, &note_id)[0].id, stored.id);
    }

    /// A file without a record would only be swept later; none is left behind.
    #[test]
    fn an_attachment_of_a_note_not_there_leaves_no_file() {
        let (_scratch, db, _) = a_library_with_a_note();

        let refused = store_new("missing".to_string(), "capture.png".to_string(), b"png", &db);

        assert!(matches!(refused, Err(StorageError::NoteNotFound(id)) if id == "missing"));
        assert_eq!(std::fs::read_dir(attachments_of(&db)).unwrap().count(), 0);
    }

    #[test]
    fn an_attachment_is_read_back_opened_with_its_record() {
        let (_scratch, db, note_id) = a_library_with_a_note();
        let stored = store_new(note_id, "notes.txt".to_string(), b"plain", &db).unwrap();

        let (record, bytes) = read_plain(&mut lock(&db).unwrap(), &stored.id).unwrap();
        let (_, outside) = read_outside_lock(&db, &stored.id).unwrap();

        assert_eq!((record.file_name.as_str(), bytes.as_slice()), ("notes.txt", &b"plain"[..]));
        assert_eq!(outside, b"plain");
        assert!(db.try_lock().is_ok(), "the lock is free once the bytes are in hand");
    }

    /// Opening a file nothing refers to would read outside what the library knows.
    #[test]
    fn a_file_no_record_names_is_never_read() {
        let (_scratch, db, _) = a_library_with_a_note();
        std::fs::write(attachments_of(&db).join("stray"), b"stray").unwrap();

        for id in ["stray", "missing"] {
            assert!(matches!(read_outside_lock(&db, id), Err(StorageError::AttachmentNotFound(_))));
        }
    }

    /// One byte past the limit is enough to refuse: a growing file cannot outrun the read.
    #[test]
    fn a_source_is_read_one_byte_past_the_limit_at_most() {
        let scratch = tempfile::tempdir().unwrap();
        let source = scratch.path().join("big.bin");
        let too_long = usize::try_from(model::MAX_BYTES).unwrap() + 10;
        std::fs::write(&source, vec![0u8; too_long]).unwrap();

        let read = read_within_limit(&source.to_string_lossy()).unwrap();

        assert_eq!(read.len() as u64, model::MAX_BYTES + 1);
        let missing = scratch.path().join("missing.bin");
        assert!(matches!(read_within_limit(&missing.to_string_lossy()), Err(StorageError::File(_))));
    }

    /// Two copies of one name do not overwrite each other.
    #[test]
    fn an_opened_copy_is_written_in_the_clear_in_a_folder_of_its_own() {
        let (_scratch, db, note_id) = a_library_with_a_note();
        let copies = tempfile::tempdir().unwrap();
        let first = store_new(note_id.clone(), "capture.png".to_string(), b"one", &db).unwrap();
        let second = store_new(note_id, "capture.png".to_string(), b"two", &db).unwrap();

        let one = write_plaintext_copy(copies.path(), &first, b"one").unwrap();
        let two = write_plaintext_copy(copies.path(), &second, b"two").unwrap();

        assert_eq!(one, copies.path().join(first.opened_copy()));
        assert_ne!(one, two);
        assert_eq!(std::fs::read(&one).unwrap(), b"one");
        assert_eq!(std::fs::read(&two).unwrap(), b"two");
    }

    /// That is what "save as" means.
    #[test]
    fn a_saved_attachment_is_written_in_the_clear_where_asked() {
        let scratch = tempfile::tempdir().unwrap();
        let path = scratch.path().join("saved.txt");

        write_plain(&path.to_string_lossy(), b"plain").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"plain");
    }

    /// An interrupted copy or a purge cut short leaves one; a file already gone is no error.
    #[test]
    fn the_sweep_removes_the_files_no_record_claims_and_keeps_the_others() {
        let (_scratch, db, note_id) = a_library_with_a_note();
        let directory = attachments_of(&db);
        let kept = store_new(note_id, "capture.png".to_string(), b"png", &db).unwrap();
        std::fs::write(directory.join("orphan.png"), b"orphan").unwrap();

        let swept = sweep_orphan_files(&db).unwrap();

        assert_eq!(swept, 1);
        assert!(!directory.join("orphan.png").exists());
        assert!(directory.join(kept.stored_name()).exists());
        remove_files(&directory, &["orphan.png".to_string()]);
    }

    /// A record whose name no longer opens still claims its file, under a name nobody can tell.
    #[test]
    fn the_sweep_removes_nothing_while_a_name_does_not_open() {
        use diesel::prelude::*;

        let (_scratch, db, note_id) = a_library_with_a_note();
        let kept = store_new(note_id, "capture.png".to_string(), b"png", &db).unwrap();
        let sealed = crate::db::schema::attachments::file_name;
        diesel::update(crate::db::schema::attachments::table)
            .set(sealed.eq("no longer sealed"))
            .execute(lock(&db).unwrap().db())
            .unwrap();

        assert!(sweep_orphan_files(&db).is_err());
        assert!(attachments_of(&db).join(kept.stored_name()).exists());
    }
}
