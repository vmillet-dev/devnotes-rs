use super::*;

/// A note as an export file carries it: its own id and dates, its side tables.
fn exported(space_id: &str, id: &str, created: &str) -> Note {
    Note {
        id: id.to_string(),
        space_id: space_id.to_string(),
        folder_id: None,
        title: id.to_string(),
        language: Language::Sql,
        content: "select {{n}}".to_string(),
        source: "from a file".to_string(),
        tags: vec!["imported".to_string()],
        pinned: true,
        created_at: at(created),
        updated_at: at(created),
        lifecycle: NoteLifecycle::Expires { at: t1() },
        kind: NoteKind::Snippet,
        priority: Priority::High,
        items: Vec::new(),
        placeholder_values: values(&[("n", "1")]),
    }
}

#[test]
fn an_imported_note_is_written_as_it_came() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let note = exported(&space_id, "n-1", "2020-01-01T00:00:00.000Z");

    assert!(insert_imported(&mut connection, &note).unwrap());

    assert_eq!(get(&mut connection, "n-1").unwrap(), note);
}

#[test]
fn an_import_whose_id_is_taken_writes_nothing() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let first = exported(&space_id, "n-1", "2020-01-01T00:00:00.000Z");
    insert_imported(&mut connection, &first).unwrap();
    let again = Note {
        title: "other".to_string(),
        ..first.clone()
    };

    assert!(!insert_imported(&mut connection, &again).unwrap());
    assert_eq!(get(&mut connection, "n-1").unwrap(), first);
}

/// An id in the trash is taken too: the note there can still come back.
#[test]
fn an_import_whose_id_waits_in_the_trash_writes_nothing() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let first = exported(&space_id, "n-1", "2020-01-01T00:00:00.000Z");
    insert_imported(&mut connection, &first).unwrap();
    trash(&mut connection, "n-1", t1()).unwrap();

    assert!(!insert_imported(&mut connection, &first).unwrap());
}

#[test]
fn an_export_takes_the_live_notes_oldest_first_of_a_space_or_all() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    for (space_id, id, created) in [
        (&work, "w-new", "2021-01-01T00:00:00.000Z"),
        (&work, "w-old", "2020-01-01T00:00:00.000Z"),
        (&home, "h", "2020-06-01T00:00:00.000Z"),
        (&work, "w-gone", "2019-01-01T00:00:00.000Z"),
    ] {
        insert_imported(&mut connection, &exported(space_id, id, created)).unwrap();
    }
    trash(&mut connection, "w-gone", t1()).unwrap();
    let ids = |notes: Vec<Note>| notes.into_iter().map(|note| note.id).collect::<Vec<_>>();

    assert_eq!(
        ids(all(&mut connection, Some(&work)).unwrap()),
        ["w-old", "w-new"]
    );
    assert_eq!(
        ids(all(&mut connection, None).unwrap()),
        ["w-old", "h", "w-new"]
    );
    assert_eq!(
        all(&mut connection, Some(&work)).unwrap()[0].tags,
        ["imported"]
    );
}

#[test]
fn notes_chosen_by_id_come_oldest_first_and_only_out_of_the_trash() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    for (id, created) in [
        ("b", "2021-01-01T00:00:00.000Z"),
        ("a", "2020-01-01T00:00:00.000Z"),
        ("gone", "2019-01-01T00:00:00.000Z"),
    ] {
        insert_imported(&mut connection, &exported(&work, id, created)).unwrap();
    }
    trash(&mut connection, "gone", t1()).unwrap();
    let asked = ["b", "gone", "a", "missing"].map(String::from);

    let chosen: Vec<String> = by_ids(&mut connection, &asked)
        .unwrap()
        .into_iter()
        .map(|note| note.id)
        .collect();

    assert_eq!(chosen, ["a", "b"]);
    assert!(by_ids(&mut connection, &[]).unwrap().is_empty());
}
