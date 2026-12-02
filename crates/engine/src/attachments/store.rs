use std::collections::HashMap;

use diesel::prelude::*;

use super::model::{self, Attachment};
use crate::count::saturating_u32;
use crate::db::Library;
use crate::db::iso8601;
use crate::db::schema::{attachments, notes};
use crate::error::StorageError;
use crate::vault::key::Vault;

#[derive(Queryable, Selectable, Insertable)]
#[diesel(table_name = attachments)]
#[diesel(check_for_backend(diesel::sqlite::Sqlite))]
struct AttachmentRow {
    id: String,
    note_id: String,
    file_name: String,
    mime_type: String,
    byte_size: i64,
    created_at: String,
}

/// `mime_type` stays in the clear, deliberately: the file on disk is named
/// `{id}.{extension}`, so the type is already public. Sealing it would be theatre.
impl AttachmentRow {
    fn open(row: Self, vault: &Vault) -> Result<Attachment, StorageError> {
        let created_at = iso8601::parse(&row.created_at).map_err(|_| StorageError::CorruptRow {
            id: row.id.clone(),
            field: "createdAt",
        })?;

        Ok(Attachment {
            byte_size: saturating_u32(row.byte_size),
            file_name: vault.open(&row.file_name)?,
            id: row.id,
            note_id: row.note_id,
            mime_type: row.mime_type,
            created_at,
        })
    }

    fn seal(attachment: &Attachment, vault: &Vault) -> Result<Self, StorageError> {
        Ok(Self {
            id: attachment.id.clone(),
            note_id: attachment.note_id.clone(),
            file_name: vault.seal(&attachment.file_name)?,
            mime_type: attachment.mime_type.clone(),
            byte_size: i64::from(attachment.byte_size),
            created_at: iso8601::format(attachment.created_at),
        })
    }
}

/// The foreign key would refuse it too, but with a message the front cannot translate.
pub fn create(
    connection: &mut SqliteConnection,
    vault: &Vault,
    attachment: &Attachment,
) -> Result<(), StorageError> {
    connection.transaction(|connection| {
        let known = notes::table
            .find(&attachment.note_id)
            .filter(notes::deleted_at.is_null())
            .select(notes::id)
            .first::<String>(connection)
            .optional()?
            .is_some();
        if !known {
            return Err(StorageError::NoteNotFound(attachment.note_id.clone()));
        }

        diesel::insert_into(attachments::table)
            .values(AttachmentRow::seal(attachment, vault)?)
            .execute(connection)?;

        Ok(())
    })
}

pub fn list(connection: &mut Library, note_id: &str) -> Result<Vec<Attachment>, StorageError> {
    let (db, vault) = connection.split();

    attachments::table
        .filter(attachments::note_id.eq(note_id))
        .select(AttachmentRow::as_select())
        .order((attachments::created_at.asc(), attachments::id.asc()))
        .load::<AttachmentRow>(db)?
        .into_iter()
        .map(|row| AttachmentRow::open(row, vault))
        .collect()
}

pub fn find(connection: &mut Library, id: &str) -> Result<Option<Attachment>, StorageError> {
    let (db, vault) = connection.split();

    attachments::table
        .find(id)
        .select(AttachmentRow::as_select())
        .first::<AttachmentRow>(db)
        .optional()?
        .map(|row| AttachmentRow::open(row, vault))
        .transpose()
}

pub fn delete(connection: &mut SqliteConnection, id: &str) -> Result<(), StorageError> {
    let deleted = diesel::delete(attachments::table.find(id)).execute(connection)?;

    if deleted == 0 {
        return Err(StorageError::AttachmentNotFound(id.to_string()));
    }

    Ok(())
}

/// The records an export carries. The bytes are not here: the caller reads them from the
/// attachments directory by [`model::stored_name`].
pub fn for_notes(
    connection: &mut Library,
    note_ids: &[String],
) -> Result<Vec<Attachment>, StorageError> {
    if note_ids.is_empty() {
        return Ok(Vec::new());
    }

    let (db, vault) = connection.split();

    attachments::table
        .filter(attachments::note_id.eq_any(note_ids))
        .select(AttachmentRow::as_select())
        .order((attachments::created_at.asc(), attachments::id.asc()))
        .load::<AttachmentRow>(db)?
        .into_iter()
        .map(|row| AttachmentRow::open(row, vault))
        .collect()
}

/// ⚠️ Collected before a purge: the cascade takes the records, never the files.
pub fn stored_names_of(
    connection: &mut Library,
    note_ids: &[String],
) -> Result<Vec<String>, StorageError> {
    if note_ids.is_empty() {
        return Ok(Vec::new());
    }

    let (db, vault) = connection.split();

    attachments::table
        .filter(attachments::note_id.eq_any(note_ids))
        .select((attachments::id, attachments::file_name))
        .load::<(String, String)>(db)?
        .iter()
        .map(|(id, file_name)| Ok(model::stored_name(id, &vault.open(file_name)?)))
        .collect::<Result<Vec<_>, StorageError>>()
}

pub fn all_stored_names(connection: &mut Library) -> Result<Vec<String>, StorageError> {
    let (db, vault) = connection.split();

    attachments::table
        .select((attachments::id, attachments::file_name))
        .load::<(String, String)>(db)?
        .iter()
        .map(|(id, file_name)| Ok(model::stored_name(id, &vault.open(file_name)?)))
        .collect::<Result<Vec<_>, StorageError>>()
}

/// One note; [`counts`] answers for the whole corpus at once.
pub fn counts(connection: &mut SqliteConnection) -> Result<HashMap<String, u32>, StorageError> {
    let rows = attachments::table
        .group_by(attachments::note_id)
        .select((attachments::note_id, diesel::dsl::count_star()))
        .load::<(String, i64)>(connection)?;

    Ok(rows
        .into_iter()
        .map(|(note_id, count)| (note_id, saturating_u32(count)))
        .collect())
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};

    use super::*;
    use crate::db::open_in_memory;
    use crate::notes::fixtures::at;

    fn note_in(library: &mut Library) -> String {
        let space = crate::spaces::store::create(library, &uuid::Uuid::new_v4().to_string())
            .unwrap()
            .id;
        let draft = crate::notes::model::NoteDraft {
            space_id: space,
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
        };
        crate::notes::store::create(library, draft, at("2026-07-25T09:00:00.000Z"))
            .unwrap()
            .id
    }

    fn attachment(
        id: &str,
        note_id: &str,
        file_name: &str,
        created_at: DateTime<Utc>,
    ) -> Attachment {
        Attachment {
            id: id.to_string(),
            note_id: note_id.to_string(),
            file_name: file_name.to_string(),
            mime_type: model::mime_of(file_name),
            byte_size: 3,
            created_at,
        }
    }

    fn record(library: &mut Library, attachment: &Attachment) {
        let (db, vault) = library.split();
        create(db, vault, attachment).unwrap();
    }

    fn ids(attachments: &[Attachment]) -> Vec<&str> {
        attachments
            .iter()
            .map(|attachment| attachment.id.as_str())
            .collect()
    }

    /// The foreign key would refuse it too, in words the screen cannot translate.
    #[test]
    fn an_attachment_is_recorded_only_for_a_live_note() {
        let mut library = open_in_memory().unwrap();
        let trashed = note_in(&mut library);
        crate::notes::store::trash::trash(&mut library, &trashed, Utc::now()).unwrap();
        let (db, vault) = library.split();

        for note_id in ["missing", trashed.as_str()] {
            let refused = create(db, vault, &attachment("a-1", note_id, "x.png", Utc::now()));

            assert!(
                matches!(refused, Err(StorageError::NoteNotFound(id)) if id == note_id),
                "{note_id}"
            );
        }
    }

    #[test]
    fn a_note_s_attachments_are_listed_in_the_order_they_came() {
        let mut library = open_in_memory().unwrap();
        let note = note_in(&mut library);
        let other = note_in(&mut library);
        record(
            &mut library,
            &attachment("late", &note, "b.png", at("2026-07-25T11:00:00.000Z")),
        );
        record(
            &mut library,
            &attachment("early", &note, "a.png", at("2026-07-25T10:00:00.000Z")),
        );
        record(
            &mut library,
            &attachment("else", &other, "c.png", at("2026-07-25T10:00:00.000Z")),
        );

        assert_eq!(ids(&list(&mut library, &note).unwrap()), ["early", "late"]);
    }

    /// The type stays in the clear: the file on disk already says it by its extension.
    #[test]
    fn a_record_s_name_is_sealed_and_read_back_whole() {
        let mut library = open_in_memory().unwrap();
        let note = note_in(&mut library);
        let made = attachment(
            "a-1",
            &note,
            "secret plan.png",
            at("2026-07-25T10:00:00.000Z"),
        );
        record(&mut library, &made);

        let (name, mime): (String, String) = attachments::table
            .select((attachments::file_name, attachments::mime_type))
            .first(library.db())
            .unwrap();
        let found = find(&mut library, "a-1").unwrap().unwrap();

        assert!(!name.contains("secret"));
        assert_eq!(mime, "image/png");
        assert_eq!(
            (found.file_name, found.byte_size, found.created_at),
            (made.file_name, 3, made.created_at)
        );
        assert!(find(&mut library, "missing").unwrap().is_none());
    }

    #[test]
    fn an_unreadable_instant_is_answered_as_a_corrupt_row() {
        let mut library = open_in_memory().unwrap();
        let note = note_in(&mut library);
        record(&mut library, &attachment("a-1", &note, "x.png", Utc::now()));
        diesel::update(attachments::table.find("a-1"))
            .set(attachments::created_at.eq("yesterday"))
            .execute(library.db())
            .unwrap();

        assert!(matches!(
            find(&mut library, "a-1"),
            Err(StorageError::CorruptRow { id, field: "createdAt" }) if id == "a-1"
        ));
    }

    #[test]
    fn a_record_is_deleted_once_and_a_second_time_is_not_found() {
        let mut library = open_in_memory().unwrap();
        let note = note_in(&mut library);
        record(&mut library, &attachment("a-1", &note, "x.png", Utc::now()));

        delete(library.db(), "a-1").unwrap();

        assert!(list(&mut library, &note).unwrap().is_empty());
        assert!(matches!(
            delete(library.db(), "a-1"),
            Err(StorageError::AttachmentNotFound(id)) if id == "a-1"
        ));
    }

    /// What an export carries, and the names its files are read under.
    #[test]
    fn the_records_of_some_notes_come_with_the_names_their_files_are_stored_under() {
        let mut library = open_in_memory().unwrap();
        let first = note_in(&mut library);
        let second = note_in(&mut library);
        let left = note_in(&mut library);
        record(
            &mut library,
            &attachment("a-1", &first, "Shot.PNG", at("2026-07-25T10:00:00.000Z")),
        );
        record(
            &mut library,
            &attachment("a-2", &second, "notes", at("2026-07-25T11:00:00.000Z")),
        );
        record(
            &mut library,
            &attachment("a-3", &left, "x.pdf", at("2026-07-25T12:00:00.000Z")),
        );
        let chosen = [first, second];

        let records = for_notes(&mut library, &chosen).unwrap();
        let mut names = stored_names_of(&mut library, &chosen).unwrap();
        names.sort();
        let mut every = all_stored_names(&mut library).unwrap();
        every.sort();

        assert_eq!(ids(&records), ["a-1", "a-2"]);
        assert_eq!(names, ["a-1.png", "a-2"]);
        assert_eq!(every, ["a-1.png", "a-2", "a-3.pdf"]);
        assert!(for_notes(&mut library, &[]).unwrap().is_empty());
        assert!(stored_names_of(&mut library, &[]).unwrap().is_empty());
    }

    /// The cascade takes the records, never the files: their names are read before a purge.
    #[test]
    fn a_purged_note_s_records_go_with_it() {
        let mut library = open_in_memory().unwrap();
        let note = note_in(&mut library);
        record(&mut library, &attachment("a-1", &note, "x.png", Utc::now()));
        let names = stored_names_of(&mut library, std::slice::from_ref(&note)).unwrap();

        crate::notes::store::trash::trash(&mut library, &note, Utc::now()).unwrap();
        crate::notes::store::trash::purge(&mut library, std::slice::from_ref(&note)).unwrap();

        assert_eq!(names, ["a-1.png"]);
        assert!(list(&mut library, &note).unwrap().is_empty());
    }

    #[test]
    fn each_note_is_counted_its_attachments_in_one_read() {
        let mut library = open_in_memory().unwrap();
        let note = note_in(&mut library);
        let other = note_in(&mut library);
        let bare = note_in(&mut library);
        for (id, owner) in [("a-1", &note), ("a-2", &note), ("a-3", &other)] {
            record(&mut library, &attachment(id, owner, "x.png", Utc::now()));
        }

        let counted = counts(library.db()).unwrap();

        assert_eq!(counted, HashMap::from([(note, 2), (other, 1)]));
        assert!(!counted.contains_key(&bare));
    }
}
