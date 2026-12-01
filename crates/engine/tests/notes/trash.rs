use super::*;
use engine::notes::store::trash::{trash_many, trashed_ids};
use engine::notes::trash::RETENTION;

fn notes(connection: &mut Library, count: usize) -> Vec<String> {
    let space_id = space(connection, "Work");
    (0..count)
        .map(|_| create(connection, draft(&space_id), t0()).unwrap().id)
        .collect()
}

fn ids_of(trashed: &[(Note, chrono::DateTime<chrono::Utc>)]) -> Vec<String> {
    trashed.iter().map(|(note, _)| note.id.clone()).collect()
}

#[test]
fn a_trashed_note_leaves_every_read_and_waits_in_the_trash() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 2);

    trash(&mut connection, &ids[0], t1()).unwrap();

    assert!(matches!(
        get(&mut connection, &ids[0]),
        Err(StorageError::NoteNotFound(_))
    ));
    assert_eq!(
        list(&mut connection)
            .unwrap()
            .iter()
            .map(|note| note.id.clone())
            .collect::<Vec<_>>(),
        [ids[1].clone()]
    );
    let trashed = list_trashed(&mut connection).unwrap();
    assert_eq!(ids_of(&trashed), [ids[0].clone()]);
    assert_eq!(trashed[0].1, t1());
    let mut tags = trashed[0].0.tags.clone();
    tags.sort();
    assert_eq!(tags, ["api", "auth"]);
}

#[test]
fn trashing_what_is_gone_or_trashed_already_fails_by_name() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 1);
    trash(&mut connection, &ids[0], t1()).unwrap();

    for id in [ids[0].as_str(), "missing"] {
        assert!(matches!(
            trash(&mut connection, id, t1()),
            Err(StorageError::NoteNotFound(found)) if found == id
        ));
    }
}

#[test]
fn trashing_many_answers_what_moved_and_skips_what_could_not() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 2);
    trash(&mut connection, &ids[0], t0()).unwrap();
    let asked = vec![ids[0].clone(), ids[1].clone(), "missing".to_string()];

    assert_eq!(trash_many(&mut connection, &asked, t1()).unwrap(), 1);
    assert_eq!(trash_many(&mut connection, &[], t1()).unwrap(), 0);
    let trashed = list_trashed(&mut connection).unwrap();
    assert_eq!(
        trashed.iter().map(|(_, at)| *at).collect::<Vec<_>>(),
        [t1(), t0()]
    );
}

#[test]
fn restoring_brings_a_note_back_as_it_was_and_counts_only_what_came_back() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 2);
    trash(&mut connection, &ids[0], t1()).unwrap();
    let asked = vec![ids[0].clone(), ids[1].clone()];

    assert_eq!(restore_many(&mut connection, &asked).unwrap(), 1);
    assert_eq!(restore_many(&mut connection, &[]).unwrap(), 0);
    let back = get(&mut connection, &ids[0]).unwrap();
    assert_eq!(back.updated_at, t0());
    assert!(list_trashed(&mut connection).unwrap().is_empty());
}

#[test]
fn the_trash_lists_the_latest_deletion_first_then_by_id() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 3);
    trash(&mut connection, &ids[0], t0()).unwrap();
    trash(&mut connection, &ids[1], t1()).unwrap();
    trash(&mut connection, &ids[2], t1()).unwrap();
    let mut latest = vec![ids[1].clone(), ids[2].clone()];
    latest.sort();
    latest.push(ids[0].clone());

    assert_eq!(ids_of(&list_trashed(&mut connection).unwrap()), latest);
    let mut every = trashed_ids(&mut connection).unwrap();
    every.sort();
    let mut expected = ids.clone();
    expected.sort();
    assert_eq!(every, expected);
}

#[test]
fn a_note_expires_thirty_days_after_its_deletion_to_the_millisecond() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 3);
    let edge = t0() - RETENTION;
    trash(&mut connection, &ids[0], edge).unwrap();
    trash(
        &mut connection,
        &ids[1],
        edge + chrono::TimeDelta::milliseconds(1),
    )
    .unwrap();

    assert_eq!(
        expired_ids(&mut connection, t0()).unwrap(),
        [ids[0].clone()]
    );
}

#[test]
fn a_purge_erases_only_trashed_notes_with_their_tags_items_and_fields() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let list_id = create(
        &mut connection,
        checklist(&space_id, vec![item("a", false)]),
        t0(),
    )
    .unwrap()
    .id;
    let live = create(&mut connection, templated(&space_id), t0())
        .unwrap()
        .id;
    set_placeholder_values(&mut connection, &live, &values(&[("host", "db")])).unwrap();
    trash(&mut connection, &list_id, t1()).unwrap();

    let purged = purge(&mut connection, &[list_id.clone(), live.clone()]).unwrap();

    assert_eq!(purged, 1);
    assert_eq!(purge(&mut connection, &[]).unwrap(), 0);
    assert!(list_trashed(&mut connection).unwrap().is_empty());
    let items: i64 = note_items::table
        .count()
        .get_result(connection.db())
        .unwrap();
    let tags: Vec<String> = note_tags::table
        .select(note_tags::note_id)
        .load(connection.db())
        .unwrap();
    assert_eq!(items, 0);
    assert!(tags.iter().all(|note_id| *note_id == live));
    assert_eq!(get(&mut connection, &live).unwrap().id, live);
}

#[test]
fn a_trashed_note_with_an_unreadable_deletion_date_fails_the_trash_by_its_field() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 1);
    trash(&mut connection, &ids[0], t1()).unwrap();
    diesel::update(notes_table::table)
        .set(notes_table::deleted_at.eq("not a date"))
        .execute(connection.db())
        .unwrap();

    assert!(matches!(
        list_trashed(&mut connection),
        Err(StorageError::CorruptRow {
            field: "deletedAt",
            ..
        })
    ));
}

#[test]
fn a_trashed_note_can_no_longer_be_edited() {
    let mut connection = open_in_memory().unwrap();
    let ids = notes(&mut connection, 1);
    trash(&mut connection, &ids[0], t1()).unwrap();

    assert!(matches!(
        update(&mut connection, &ids[0], &NotePatch::default(), t1()),
        Err(StorageError::NoteNotFound(_))
    ));
}
