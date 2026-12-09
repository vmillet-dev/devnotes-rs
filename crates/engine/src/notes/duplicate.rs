//! A note copied whole, attachments included, to start another from.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::model::Note;
use super::store;
use crate::attachments;
use crate::attachments::model::Attachment;
use crate::db::Library;
use crate::error::{FileContext, StorageError};

/// The files first, then the rows in one transaction, as for any attachment: a copy that fails
/// half way leaves files the startup sweep collects, never a record without its bytes. The
/// sealed bytes are copied as they are — the key that opens them is the library's.
pub(crate) fn duplicate(
    library: &mut Library,
    id: &str,
    title: String,
    now: DateTime<Utc>,
) -> Result<Note, StorageError> {
    let mut copy = store::get(library, id)?.duplicate(Uuid::new_v4().to_string(), title, now);

    let directory = attachments::files::directory(library);
    let mut carried = Vec::new();
    let mut renamed = BTreeMap::new();
    for attachment in attachments::store::list(library, id)? {
        let source = directory.join(attachment.stored_name());
        // Left behind, as an export leaves it: the original has no bytes to give either.
        if !source.is_file() {
            continue;
        }

        let twin = Attachment { id: Uuid::new_v4().to_string(), note_id: copy.id.clone(), ..attachment };
        std::fs::copy(&source, directory.join(twin.stored_name())).context(twin.stored_name())?;
        renamed.insert(attachment.id, twin.id.clone());
        carried.push(twin);
    }
    // The copy's images are its own files, not the original's.
    if copy.is_rich_text() {
        copy.content = super::markdown::attachments_renamed(&copy.content, &renamed);
    }

    library.transaction(|connection, vault| {
        store::insert_imported_in(connection, vault, &copy)?;
        store::pictures::copy(connection, id, &copy.id)?;
        for attachment in &carried {
            attachments::store::create(connection, vault, attachment)?;
        }

        Ok(())
    })?;

    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::notes::drawing::{ByPaper, Paper, Pictures};
    use crate::notes::fixtures::{NOW, at, note};
    use crate::notes::kind::NoteKind;
    use crate::notes::store::pictures::{self, Which};

    struct Shelf {
        _scratch: tempfile::TempDir,
        library: Library,
        original: Note,
    }

    /// A pinned note filed with a field value, and a library that writes its files to disk.
    fn shelf(kind: NoteKind) -> Shelf {
        shelf_of(kind, "psql -h {{host}}")
    }

    fn shelf_of(kind: NoteKind, content: &str) -> Shelf {
        let scratch = tempfile::tempdir().unwrap();
        let mut library = open_in_memory().unwrap().with_directory(scratch.path().to_path_buf());
        let space_id = crate::spaces::store::create(&mut library, "Work").unwrap().id;
        let original = Note {
            space_id,
            kind,
            pinned: true,
            content: content.into(),
            placeholder_values: [("host".to_string(), "db".to_string())].into(),
            ..note()
        };
        store::insert_imported(&mut library, &original).unwrap();
        Shelf { _scratch: scratch, library, original }
    }

    fn attach(shelf: &mut Shelf, id: &str, with_file: bool) -> Attachment {
        let attachment = Attachment {
            id: id.into(),
            note_id: shelf.original.id.clone(),
            file_name: format!("{id}.txt"),
            mime_type: "text/plain".into(),
            byte_size: 5,
            created_at: at(NOW),
        };
        let directory = attachments::files::directory(&shelf.library);
        std::fs::create_dir_all(&directory).unwrap();
        if with_file {
            std::fs::write(directory.join(attachment.stored_name()), id.as_bytes()).unwrap();
        }
        let (db, vault) = shelf.library.split();
        attachments::store::create(db, vault, &attachment).unwrap();
        attachment
    }

    fn later() -> DateTime<Utc> {
        at("2026-07-26T10:00:00.000Z")
    }

    #[test]
    fn a_copy_says_what_the_note_says_under_a_new_id_and_title_unpinned_and_dated_now() {
        let mut shelf = shelf(NoteKind::Snippet);

        let copy = duplicate(&mut shelf.library, "n-1", "Copy".into(), later()).unwrap();

        assert_ne!(copy.id, shelf.original.id);
        assert_eq!(store::get(&mut shelf.library, &copy.id).unwrap(), copy);
        assert_eq!(
            copy,
            Note {
                id: copy.id.clone(),
                title: "Copy".into(),
                pinned: false,
                created_at: later(),
                updated_at: later(),
                ..shelf.original.clone()
            }
        );
        assert_eq!(store::get(&mut shelf.library, "n-1").unwrap(), shelf.original);
    }

    #[test]
    fn a_copy_carries_each_attachment_with_its_own_file() {
        let mut shelf = shelf(NoteKind::Snippet);
        attach(&mut shelf, "a-1", true);

        let copy = duplicate(&mut shelf.library, "n-1", "Copy".into(), later()).unwrap();

        let carried = attachments::store::list(&mut shelf.library, &copy.id).unwrap();
        assert_eq!(carried.len(), 1);
        assert_ne!(carried[0].id, "a-1");
        assert_eq!(carried[0].file_name, "a-1.txt");
        let directory = attachments::files::directory(&shelf.library);
        assert_eq!(std::fs::read(directory.join(carried[0].stored_name())).unwrap(), b"a-1");
        assert_eq!(attachments::store::list(&mut shelf.library, "n-1").unwrap().len(), 1);
    }

    #[test]
    fn a_copy_of_a_note_shows_its_own_images() {
        let source = richtext::picture::ATTACHMENT_SOURCE;
        let mut shelf =
            shelf_of(NoteKind::Note, &format!("![plan]({source}a-1?w=50)\n\n![autre]({source}b-2)"));
        attach(&mut shelf, "a-1", true);

        let copy = duplicate(&mut shelf.library, "n-1", "Copy".into(), later()).unwrap();

        let carried = attachments::store::list(&mut shelf.library, &copy.id).unwrap();
        let expected = format!("![plan]({source}{}?w=50)\n\n![autre]({source}b-2)", carried[0].id);
        assert_eq!(copy.content, expected);
        assert_eq!(store::get(&mut shelf.library, &copy.id).unwrap().content, expected);
    }

    /// As an export leaves it: the original has no bytes to give either.
    #[test]
    fn an_attachment_whose_file_is_gone_is_left_behind() {
        let mut shelf = shelf(NoteKind::Snippet);
        attach(&mut shelf, "a-1", false);
        attach(&mut shelf, "a-2", true);

        let copy = duplicate(&mut shelf.library, "n-1", "Copy".into(), later()).unwrap();

        let carried = attachments::store::list(&mut shelf.library, &copy.id).unwrap();
        let names: Vec<_> = carried.iter().map(|each| each.file_name.as_str()).collect();
        assert_eq!(names, ["a-2.txt"]);
    }

    #[test]
    fn a_copy_of_a_drawing_carries_its_pictures() {
        let mut shelf = shelf(NoteKind::Drawing);
        let dark = Pictures { thumbnail: b"small".to_vec(), picture: b"large".to_vec() };
        let light = Pictures { thumbnail: b"pale".to_vec(), picture: b"paler".to_vec() };
        let (db, vault) = shelf.library.split();
        pictures::save(db, vault, "n-1", &ByPaper { dark, light }).unwrap();

        let copy = duplicate(&mut shelf.library, "n-1", "Copy".into(), later()).unwrap();

        let (db, vault) = shelf.library.split();
        for paper in [Paper::Dark, Paper::Light] {
            assert_eq!(
                pictures::read(db, vault, &copy.id, (Which::Picture, paper)).unwrap(),
                pictures::read(db, vault, "n-1", (Which::Picture, paper)).unwrap()
            );
        }
    }

    #[test]
    fn copying_a_note_that_is_not_there_fails_by_name() {
        let mut shelf = shelf(NoteKind::Snippet);

        assert!(matches!(
            duplicate(&mut shelf.library, "missing", "Copy".into(), later()),
            Err(StorageError::NoteNotFound(id)) if id == "missing"
        ));
    }

    #[test]
    fn a_copy_of_a_todo_list_keeps_its_items() {
        let mut shelf = shelf(NoteKind::Checklist);
        let items = vec![crate::notes::checklist::ChecklistItem { text: "Publish".into(), done: true }];
        let patch = crate::notes::model::NotePatch {
            items: Some(items.clone()),
            ..crate::notes::model::NotePatch::default()
        };
        store::update(&mut shelf.library, "n-1", &patch, later()).unwrap();

        let copy = duplicate(&mut shelf.library, "n-1", "Copy".into(), later()).unwrap();

        assert_eq!(store::get(&mut shelf.library, &copy.id).unwrap().items, items);
    }
}
