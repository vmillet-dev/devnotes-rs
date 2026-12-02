use super::*;

fn retitled(title: &str) -> NotePatch {
    NotePatch {
        title: Some(title.to_string()),
        ..NotePatch::default()
    }
}

#[test]
fn a_created_note_reads_back_as_it_was_written() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");

    let created = create(&mut connection, draft(&space_id), t0()).unwrap();

    assert_eq!(get(&mut connection, &created.id).unwrap(), created);
    assert_eq!((created.created_at, created.updated_at), (t0(), t0()));
    assert_eq!(created.source, "API Gateway / Auth");
}

#[test]
fn each_note_is_given_an_id_of_its_own() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");

    let first = create(&mut connection, draft(&space_id), t0()).unwrap();
    let second = create(&mut connection, draft(&space_id), t0()).unwrap();

    assert_ne!(first.id, second.id);
}

#[test]
fn a_note_is_created_only_in_a_space_that_exists() {
    let mut connection = open_in_memory().unwrap();

    assert!(matches!(
        create(&mut connection, draft("nowhere"), t0()),
        Err(StorageError::SpaceNotFound(space)) if space == "nowhere"
    ));
    assert!(list(&mut connection).unwrap().is_empty());
}

#[test]
fn a_note_s_tags_read_back_in_the_column_s_order_folding_ascii_case() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");

    let created = create(&mut connection, tagged(&space_id, &["b", "A", "c"]), t0()).unwrap();

    assert_eq!(created.tags, ["A", "b", "c"]);
    assert_eq!(
        get(&mut connection, &created.id).unwrap().tags,
        ["A", "b", "c"]
    );
}

#[test]
fn an_edit_writes_what_it_carries_and_dates_the_note() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let id = create(&mut connection, draft(&space_id), t0()).unwrap().id;
    let patch = NotePatch {
        title: Some("Renamed".to_string()),
        content: Some("Body".to_string()),
        source: Some("Elsewhere".to_string()),
        pinned: Some(true),
        tags: Some(vec!["ops".to_string()]),
        lifecycle: Some(NoteLifecycle::Expires { at: t1() }),
        ..NotePatch::default()
    };

    let edited = update(&mut connection, &id, &patch, t1()).unwrap();

    let read = get(&mut connection, &id).unwrap();
    assert_eq!(read, edited);
    assert_eq!(
        (
            read.title.as_str(),
            read.content.as_str(),
            read.source.as_str()
        ),
        ("Renamed", "Body", "Elsewhere")
    );
    assert!(read.pinned);
    assert_eq!(read.tags, ["ops"]);
    assert_eq!(read.lifecycle, NoteLifecycle::Expires { at: t1() });
    assert_eq!((read.created_at, read.updated_at), (t0(), t1()));
}

#[test]
fn an_edit_that_changes_nothing_leaves_the_date() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let created = create(&mut connection, draft(&space_id), t0()).unwrap();

    update(
        &mut connection,
        &created.id,
        &retitled(&created.title),
        t1(),
    )
    .unwrap();

    assert_eq!(get(&mut connection, &created.id).unwrap().updated_at, t0());
}

#[test]
fn a_deadline_taken_away_makes_the_note_permanent_again() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let expiring = NoteDraft {
        lifecycle: NoteLifecycle::Expires { at: t1() },
        ..draft(&space_id)
    };
    let id = create(&mut connection, expiring, t0()).unwrap().id;
    let permanent = NotePatch {
        lifecycle: Some(NoteLifecycle::Permanent),
        ..NotePatch::default()
    };

    update(&mut connection, &id, &permanent, t1()).unwrap();

    assert_eq!(
        get(&mut connection, &id).unwrap().lifecycle,
        NoteLifecycle::Permanent
    );
}

#[test]
fn editing_a_note_that_is_not_there_fails_by_name() {
    let mut connection = open_in_memory().unwrap();

    assert!(matches!(
        update(&mut connection, "missing", &retitled("x"), t1()),
        Err(StorageError::NoteNotFound(id)) if id == "missing"
    ));
}

#[test]
fn a_move_to_a_space_that_does_not_exist_fails_and_changes_nothing() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let id = create(&mut connection, draft(&space_id), t0()).unwrap().id;
    let patch = NotePatch {
        space_id: Some("nowhere".to_string()),
        title: Some("Renamed".to_string()),
        ..NotePatch::default()
    };

    assert!(matches!(
        update(&mut connection, &id, &patch, t1()),
        Err(StorageError::SpaceNotFound(space)) if space == "nowhere"
    ));
    let read = get(&mut connection, &id).unwrap();
    assert_eq!(
        (read.space_id.as_str(), read.title.as_str()),
        (space_id.as_str(), "Titre")
    );
}

#[test]
fn a_move_to_another_space_leaves_its_folder_behind() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let other = space(&mut connection, "Home");
    let folder = engine::folders::store::create(&mut connection, &space_id, None, "Infra", t0())
        .unwrap()
        .id;
    let filed = NoteDraft {
        folder_id: Some(folder),
        ..draft(&space_id)
    };
    let id = create(&mut connection, filed, t0()).unwrap().id;
    let moving = NotePatch {
        space_id: Some(other.clone()),
        ..NotePatch::default()
    };

    update(&mut connection, &id, &moving, t1()).unwrap();

    let read = get(&mut connection, &id).unwrap();
    assert_eq!(read.space_id, other);
    assert_eq!(read.folder_id, None);
}

#[test]
fn the_first_body_of_an_empty_plain_snippet_is_read_for_its_language() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let empty = NoteDraft {
        content: String::new(),
        ..draft(&space_id)
    };
    let id = create(&mut connection, empty, t0()).unwrap().id;
    let body = NotePatch {
        content: Some("#!/usr/bin/env python\nprint(1)".to_string()),
        ..NotePatch::default()
    };

    update(&mut connection, &id, &body, t1()).unwrap();

    assert_eq!(get(&mut connection, &id).unwrap().language, Language::Py);
}

#[test]
fn a_trashed_or_missing_note_cannot_be_read() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let id = create(&mut connection, draft(&space_id), t0()).unwrap().id;
    trash(&mut connection, &id, t1()).unwrap();

    for wanted in [id.as_str(), "missing"] {
        assert!(matches!(
            get(&mut connection, wanted),
            Err(StorageError::NoteNotFound(found)) if found == wanted
        ));
    }
}

#[test]
fn a_kind_written_by_an_edit_reads_back() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let id = create(&mut connection, written_in(&space_id, Language::Sh), t0())
        .unwrap()
        .id;
    let calc = NotePatch {
        kind: Some(NoteKind::Calc),
        content: Some("2 + 2".to_string()),
        ..NotePatch::default()
    };

    update(&mut connection, &id, &calc, t1()).unwrap();

    let read = get(&mut connection, &id).unwrap();
    assert_eq!((read.kind, read.language), (NoteKind::Calc, Language::Txt));
}
