use chrono::{DateTime, TimeDelta, Utc};

use super::model::Note;
use super::store;
use crate::attachments;
use crate::db::{Db, lock};
use crate::error::StorageError;

/// Single threshold: the panel shows the deadline the purge applies.
pub const RETENTION: TimeDelta = TimeDelta::days(30);

#[derive(Debug, Clone)]
pub struct TrashedNote {
    /// Without its body: the row shows `preview`.
    pub note: Note,
    /// The first lines of the text the note shows, never its Markdown or a drawing's scene.
    pub preview: String,
    pub deleted_at: DateTime<Utc>,
    /// Derived, never stored: retention can change between versions.
    pub purge_at: DateTime<Utc>,
}

pub fn purge_at(deleted_at: DateTime<Utc>) -> DateTime<Utc> {
    deleted_at + RETENTION
}

pub fn is_expired(deleted_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    deleted_at <= expiry_cutoff(now)
}

/// A note deleted at or before this instant has outlived `RETENTION` by `now`.
pub fn expiry_cutoff(now: DateTime<Utc>) -> DateTime<Utc> {
    now - RETENTION
}

/// What a trash row shows of a body.
pub const PREVIEW_LINES: usize = 2;

pub fn trashed(mut note: Note, deleted_at: DateTime<Utc>) -> TrashedNote {
    let preview = note
        .readable_body()
        .lines()
        .take(PREVIEW_LINES)
        .collect::<Vec<_>>()
        .join("\n");
    note.content.clear();
    TrashedNote {
        note,
        preview,
        deleted_at,
        purge_at: purge_at(deleted_at),
    }
}

/// The attachment file names are collected before the `DELETE`, which cascades the records
/// that carried them away.
pub fn purge(db: &Db, ids: &[String]) -> Result<usize, StorageError> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut connection = lock(db)?;
    let directory = attachments::files::directory(&connection);
    let files = attachments::store::stored_names_of(&mut connection, ids)?;
    let purged = store::trash::purge(&mut connection, ids)?;
    drop(connection);

    attachments::files::remove_files(&directory, &files);

    Ok(purged)
}

pub fn purge_expired(db: &Db) -> Result<(), StorageError> {
    let expired = {
        let mut connection = lock(db)?;
        store::trash::expired_ids(&mut connection, Utc::now())?
    };

    purge(db, &expired)?;

    Ok(())
}

/// What makes retention hold even if nobody opens the trash. Never fatal.
pub fn sweep_at_startup(db: &Db) {
    if let Err(error) = purge_expired(db) {
        log::warn!("Expired trash not purged: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attachments::model::Attachment;
    use crate::notes::fixtures::{NOW, at, note};
    use crate::notes::kind::NoteKind;

    #[test]
    fn a_trashed_note_is_purged_thirty_days_after_it_was_trashed() {
        assert_eq!(purge_at(at(NOW)), at("2026-08-24T09:00:00.000Z"));
    }

    #[test]
    fn a_note_expires_once_thirty_days_have_passed_to_the_millisecond() {
        let now = at(NOW);

        for (deleted_at, expired) in [
            (at("2026-06-25T09:00:00.000Z"), true),
            (at("2026-06-25T08:59:59.999Z"), true),
            (at("2026-06-25T09:00:00.001Z"), false),
            (now, false),
        ] {
            assert_eq!(is_expired(deleted_at, now), expired, "{deleted_at}");
        }
        assert_eq!(expiry_cutoff(now), at("2026-06-25T09:00:00.000Z"));
    }

    #[test]
    fn a_trash_row_shows_the_first_two_lines_of_what_the_note_shows() {
        let prose = Note {
            kind: NoteKind::Note,
            content: "# Plan\n\n- **ship**\n- tell".into(),
            ..note()
        };

        let row = trashed(prose, at(NOW));

        assert_eq!(row.preview, "Plan\n• ship");
        assert!(row.note.content.is_empty());
        assert_eq!(row.deleted_at, at(NOW));
        assert_eq!(row.purge_at, purge_at(at(NOW)));
    }

    #[test]
    fn a_drawing_s_trash_row_shows_its_words_not_its_scene() {
        let drawing = Note {
            kind: NoteKind::Drawing,
            content: r#"{"scene":{"objects":[{"text":"Gateway"}]}}"#.into(),
            ..note()
        };

        assert_eq!(trashed(drawing, at(NOW)).preview, "Gateway");
    }

    /// A note trashed long ago, with an attachment whose file sits in the library.
    fn a_trashed_note_with_a_file() -> (tempfile::TempDir, Db, String, std::path::PathBuf) {
        let scratch = tempfile::tempdir().unwrap();
        let mut library = crate::db::open_in_memory()
            .unwrap()
            .with_directory(scratch.path().to_path_buf());
        let space_id = crate::spaces::store::create(&mut library, "Perso")
            .unwrap()
            .id;
        let trashed = Note { space_id, ..note() };
        store::insert_imported(&mut library, &trashed).unwrap();
        let attachment = Attachment {
            id: "a-1".to_string(),
            note_id: trashed.id.clone(),
            file_name: "capture.png".to_string(),
            mime_type: "image/png".to_string(),
            byte_size: 3,
            created_at: at("2020-01-01T00:00:00.000Z"),
        };
        let directory = attachments::files::directory(&library);
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join(attachment.stored_name());
        std::fs::write(&file, b"png").unwrap();
        let (db, vault) = library.split();
        attachments::store::create(db, vault, &attachment).unwrap();
        store::trash::trash(&mut library, &trashed.id, at("2020-01-01T00:00:00.000Z")).unwrap();

        (
            scratch,
            std::sync::Mutex::new(Some(library)),
            trashed.id,
            file,
        )
    }

    #[test]
    fn purging_a_note_removes_the_files_of_its_attachments() {
        let (_scratch, db, id, file) = a_trashed_note_with_a_file();

        assert_eq!(purge(&db, &[id]).unwrap(), 1);
        assert!(!file.exists());
        assert_eq!(purge(&db, &[]).unwrap(), 0);
    }

    #[test]
    fn the_startup_sweep_purges_what_outlived_its_retention() {
        let (_scratch, db, _, file) = a_trashed_note_with_a_file();

        sweep_at_startup(&db);

        assert!(!file.exists());
        let mut connection = crate::db::lock(&db).unwrap();
        assert!(
            store::trash::list_trashed(&mut connection)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_startup_sweep_without_a_library_open_is_never_fatal() {
        let locked: Db = std::sync::Mutex::new(None);

        sweep_at_startup(&locked);

        assert!(locked.lock().unwrap().is_none());
    }
}
