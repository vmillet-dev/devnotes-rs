//! The side tables a note owns, keyed on `note_id` and rewritten whole: the row set is the
//! value.

use std::collections::{BTreeMap, HashMap};

use diesel::prelude::*;

use super::notes_of_space;
use crate::db::schema::{note_items, note_placeholders, note_tags, notes};
use crate::error::StorageError;
use crate::notes::checklist::ChecklistItem;
use crate::notes::model::Note;
use crate::vault::key::Vault;

/// Up to this many notes, their side tables are read by id; past it, by their space.
pub(crate) const BIND_AT_MOST: usize = 500;

/// Which notes a side-table read covers: bound ids for a few, the space's subquery for many,
/// since one parameter per note is slower than reading the table whole past a few thousand.
/// Reading a superset is harmless: `attach_related` only looks up the notes it holds.
enum Scope<'a> {
    Notes(&'a [String]),
    Space(Option<&'a str>),
}

impl<'a> Scope<'a> {
    fn of(ids: &'a [String], space_id: Option<&'a str>) -> Self {
        if ids.len() <= BIND_AT_MOST {
            Self::Notes(ids)
        } else {
            Self::Space(space_id)
        }
    }
}

fn all_tags(
    connection: &mut SqliteConnection,
    scope: &Scope<'_>,
) -> Result<HashMap<String, Vec<String>>, StorageError> {
    let mut query = note_tags::table
        .select((note_tags::note_id, note_tags::tag))
        .order(note_tags::tag.asc())
        .into_boxed();

    match scope {
        Scope::Notes(ids) => query = query.filter(note_tags::note_id.eq_any(*ids)),
        Scope::Space(Some(space_id)) => {
            query = query.filter(note_tags::note_id.eq_any(notes_of_space(space_id)));
        }
        Scope::Space(None) => {}
    }

    let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
    for (note_id, tag) in query.load::<(String, String)>(connection)? {
        grouped.entry(note_id).or_default().push(tag);
    }

    Ok(grouped)
}

/// The tags of the notes in the trash, and of no other note.
pub fn trashed_tags(
    connection: &mut SqliteConnection,
) -> Result<HashMap<String, Vec<String>>, StorageError> {
    let trashed = notes::table
        .filter(notes::deleted_at.is_not_null())
        .select(notes::id);
    let rows = note_tags::table
        .filter(note_tags::note_id.eq_any(trashed))
        .select((note_tags::note_id, note_tags::tag))
        .order(note_tags::tag.asc())
        .load::<(String, String)>(connection)?;

    let mut grouped: HashMap<String, Vec<String>> = HashMap::new();
    for (note_id, tag) in rows {
        grouped.entry(note_id).or_default().push(tag);
    }

    Ok(grouped)
}

pub fn tags_of(
    connection: &mut SqliteConnection,
    note_id: &str,
) -> Result<Vec<String>, StorageError> {
    Ok(note_tags::table
        .filter(note_tags::note_id.eq(note_id))
        .select(note_tags::tag)
        .order(note_tags::tag.asc())
        .load::<String>(connection)?)
}

/// ⚠️ Re-read rather than sorted: `note_tags.tag` is `COLLATE NOCASE`, and a read orders in
/// that collation, which a byte-wise `sort()` does not reproduce.
pub fn replace_tags(
    connection: &mut SqliteConnection,
    note_id: &str,
    tags: &[String],
) -> Result<Vec<String>, StorageError> {
    diesel::delete(note_tags::table.filter(note_tags::note_id.eq(note_id))).execute(connection)?;

    if !tags.is_empty() {
        let rows: Vec<_> = tags
            .iter()
            .map(|tag| (note_tags::note_id.eq(note_id), note_tags::tag.eq(tag)))
            .collect();
        diesel::insert_or_ignore_into(note_tags::table)
            .values(rows)
            .execute(connection)?;
    }

    tags_of(connection, note_id)
}

fn all_items(
    connection: &mut SqliteConnection,
    vault: &Vault,
    scope: &Scope<'_>,
) -> Result<HashMap<String, Vec<ChecklistItem>>, StorageError> {
    let mut query = note_items::table
        .select((note_items::note_id, note_items::text, note_items::done))
        .order((note_items::note_id.asc(), note_items::position.asc()))
        .into_boxed();

    match scope {
        Scope::Notes(ids) => query = query.filter(note_items::note_id.eq_any(*ids)),
        Scope::Space(Some(space_id)) => {
            query = query.filter(note_items::note_id.eq_any(notes_of_space(space_id)));
        }
        Scope::Space(None) => {}
    }

    let mut grouped: HashMap<String, Vec<ChecklistItem>> = HashMap::new();
    for (note_id, text, done) in query.load::<(String, String, bool)>(connection)? {
        grouped.entry(note_id).or_default().push(ChecklistItem {
            text: vault.open(&text)?,
            done,
        });
    }

    Ok(grouped)
}

pub fn items_of(
    connection: &mut SqliteConnection,
    vault: &Vault,
    note_id: &str,
) -> Result<Vec<ChecklistItem>, StorageError> {
    note_items::table
        .filter(note_items::note_id.eq(note_id))
        .select((note_items::text, note_items::done))
        .order(note_items::position.asc())
        .load::<(String, bool)>(connection)?
        .into_iter()
        .map(|(text, done)| {
            Ok(ChecklistItem {
                text: vault.open(&text)?,
                done,
            })
        })
        .collect()
}

/// Wiped then reinserted: the position is part of the key, which refuses duplicates halfway
/// through a reorder.
pub fn replace_items(
    connection: &mut SqliteConnection,
    vault: &Vault,
    note_id: &str,
    items: &[ChecklistItem],
) -> Result<(), StorageError> {
    diesel::delete(note_items::table.filter(note_items::note_id.eq(note_id)))
        .execute(connection)?;

    if !items.is_empty() {
        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(position, item)| {
                Ok((
                    note_items::note_id.eq(note_id),
                    note_items::position.eq(i32::try_from(position).unwrap_or(i32::MAX)),
                    note_items::text.eq(vault.seal(&item.text)?),
                    note_items::done.eq(item.done),
                ))
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        diesel::insert_into(note_items::table)
            .values(rows)
            .execute(connection)?;
    }

    Ok(())
}
pub fn attach_related(
    connection: &mut SqliteConnection,
    vault: &Vault,
    notes: &mut [Note],
    space_id: Option<&str>,
) -> Result<(), StorageError> {
    if notes.is_empty() {
        return Ok(());
    }

    let ids: Vec<String> = notes.iter().map(|note| note.id.clone()).collect();
    let scope = Scope::of(&ids, space_id);
    let mut tags = all_tags(connection, &scope)?;
    let mut items = all_items(connection, vault, &scope)?;
    let mut values = all_placeholder_values(connection, vault, &scope)?;

    for note in notes {
        note.tags = tags.remove(&note.id).unwrap_or_default();
        note.items = items.remove(&note.id).unwrap_or_default();
        note.placeholder_values = values.remove(&note.id).unwrap_or_default();
    }

    Ok(())
}

fn all_placeholder_values(
    connection: &mut SqliteConnection,
    vault: &Vault,
    scope: &Scope<'_>,
) -> Result<HashMap<String, BTreeMap<String, String>>, StorageError> {
    let mut query = note_placeholders::table
        .select((
            note_placeholders::note_id,
            note_placeholders::name,
            note_placeholders::value,
        ))
        .into_boxed();

    match scope {
        Scope::Notes(ids) => query = query.filter(note_placeholders::note_id.eq_any(*ids)),
        Scope::Space(Some(space_id)) => {
            query = query.filter(note_placeholders::note_id.eq_any(notes_of_space(space_id)));
        }
        Scope::Space(None) => {}
    }

    let mut grouped: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    for (note_id, name, value) in query.load::<(String, String, String)>(connection)? {
        grouped
            .entry(note_id)
            .or_default()
            .insert(name, vault.open(&value)?);
    }

    Ok(grouped)
}

pub fn placeholder_values_of(
    connection: &mut SqliteConnection,
    vault: &Vault,
    note_id: &str,
) -> Result<BTreeMap<String, String>, StorageError> {
    note_placeholders::table
        .filter(note_placeholders::note_id.eq(note_id))
        .select((note_placeholders::name, note_placeholders::value))
        .load::<(String, String)>(connection)?
        .into_iter()
        .map(|(name, value)| Ok((name, vault.open(&value)?)))
        .collect::<Result<BTreeMap<_, _>, StorageError>>()
}

pub fn replace_placeholder_values(
    connection: &mut SqliteConnection,
    vault: &Vault,
    note_id: &str,
    values: &BTreeMap<String, String>,
) -> Result<(), StorageError> {
    diesel::delete(note_placeholders::table.filter(note_placeholders::note_id.eq(note_id)))
        .execute(connection)?;

    if !values.is_empty() {
        let rows: Vec<_> = values
            .iter()
            .map(|(name, value)| {
                Ok((
                    note_placeholders::note_id.eq(note_id),
                    note_placeholders::name.eq(name),
                    note_placeholders::value.eq(vault.seal(value)?),
                ))
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        diesel::insert_into(note_placeholders::table)
            .values(rows)
            .execute(connection)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Library, open_in_memory};
    use crate::notes::fixtures::{NOW, at};
    use crate::notes::kind::NoteKind;
    use crate::notes::language::Language;
    use crate::notes::model::{NoteDraft, NoteLifecycle};
    use crate::notes::priority::Priority;
    use crate::notes::store;

    fn draft(space: &str, tag: &str) -> NoteDraft {
        NoteDraft {
            space_id: space.into(),
            folder_id: None,
            title: tag.into(),
            language: Language::Txt,
            content: String::new(),
            source: String::new(),
            tags: vec![tag.into()],
            pinned: false,
            lifecycle: NoteLifecycle::Permanent,
            kind: NoteKind::Checklist,
            priority: Priority::None,
            items: vec![ChecklistItem {
                text: format!("do {tag}"),
                done: false,
            }],
        }
    }

    fn written(library: &mut Library, space: &str, count: usize) -> Vec<Note> {
        (0..count)
            .map(|n| store::create(library, draft(space, &format!("t{n}")), at(NOW)).unwrap())
            .collect()
    }

    fn emptied(notes: &[Note]) -> Vec<Note> {
        notes
            .iter()
            .map(|note| Note {
                tags: Vec::new(),
                items: Vec::new(),
                ..note.clone()
            })
            .collect()
    }

    #[test]
    fn a_few_notes_get_their_own_side_tables_back() {
        let mut library = open_in_memory().unwrap();
        let space = crate::spaces::store::create(&mut library, "Work")
            .unwrap()
            .id;
        let notes = written(&mut library, &space, 3);
        let mut read = emptied(&notes);

        let (db, vault) = library.split();
        attach_related(db, vault, &mut read, Some(&space)).unwrap();

        assert_eq!(read, notes);
    }

    /// Past the bind limit the side tables are read by space, a superset the notes pick from.
    #[test]
    fn more_notes_than_can_be_bound_get_theirs_back_too() {
        let mut library = open_in_memory().unwrap();
        let space = crate::spaces::store::create(&mut library, "Work")
            .unwrap()
            .id;
        let other = crate::spaces::store::create(&mut library, "Home")
            .unwrap()
            .id;
        let notes = written(&mut library, &space, BIND_AT_MOST + 1);
        written(&mut library, &other, 2);

        for scope in [Some(space.as_str()), None] {
            let mut read = emptied(&notes);
            let (db, vault) = library.split();
            attach_related(db, vault, &mut read, scope).unwrap();

            assert_eq!(read, notes, "{scope:?}");
        }
    }

    #[test]
    fn no_note_reads_nothing() {
        let mut library = open_in_memory().unwrap();
        let (db, vault) = library.split();

        attach_related(db, vault, &mut [], None).unwrap();
    }

    #[test]
    fn tags_written_again_read_back_in_the_column_s_collation_once_each() {
        let mut library = open_in_memory().unwrap();
        let space = crate::spaces::store::create(&mut library, "Work")
            .unwrap()
            .id;
        let id = written(&mut library, &space, 1)[0].id.clone();
        let tags: Vec<String> = ["b", "A", "c", "a"].map(String::from).to_vec();

        let read = replace_tags(library.db(), &id, &tags).unwrap();

        assert_eq!(read, ["A", "b", "c"]);
        assert!(replace_tags(library.db(), &id, &[]).unwrap().is_empty());
    }

    #[test]
    fn the_trash_s_tags_are_its_notes_alone() {
        let mut library = open_in_memory().unwrap();
        let space = crate::spaces::store::create(&mut library, "Work")
            .unwrap()
            .id;
        let notes = written(&mut library, &space, 2);
        store::trash::trash(&mut library, &notes[0].id, at(NOW)).unwrap();

        let tags = trashed_tags(library.db()).unwrap();

        assert_eq!(tags.len(), 1);
        assert_eq!(tags[&notes[0].id], ["t0"]);
    }
}
