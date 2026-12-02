use super::*;
use diesel::sql_query;

fn note(connection: &mut Library) -> String {
    let space_id = space(connection, "Work");
    let secret = NoteDraft {
        title: "secret title".to_string(),
        content: "secret body".to_string(),
        source: "secret source".to_string(),
        ..tagged(&space_id, &["visible"])
    };
    create(connection, secret, t0()).unwrap().id
}

fn set_column(connection: &mut Library, column: &str, value: &str) {
    sql_query(format!("UPDATE notes SET {column} = '{value}'"))
        .execute(connection.db())
        .unwrap();
}

fn column(connection: &mut Library, column: &str) -> String {
    #[derive(QueryableByName)]
    struct Value {
        #[diesel(sql_type = diesel::sql_types::Text)]
        value: String,
    }

    sql_query(format!("SELECT {column} AS value FROM notes"))
        .get_result::<Value>(connection.db())
        .unwrap()
        .value
}

#[test]
fn what_a_reader_would_want_is_sealed_and_what_sql_sorts_on_is_not() {
    let mut connection = open_in_memory().unwrap();
    note(&mut connection);

    for sealed in ["title", "content", "source"] {
        assert!(
            !column(&mut connection, sealed).contains("secret"),
            "{sealed}"
        );
    }
    assert_eq!(column(&mut connection, "language"), "txt");
    assert_eq!(column(&mut connection, "kind"), "snippet");
    assert_eq!(column(&mut connection, "priority"), "none");
    let pinned: bool = notes_table::table
        .select(notes_table::pinned)
        .first(connection.db())
        .unwrap();
    assert!(!pinned);
    let tags: Vec<String> = note_tags::table
        .select(note_tags::tag)
        .load(connection.db())
        .unwrap();
    assert_eq!(tags, ["visible"]);
}

#[test]
fn a_value_a_newer_version_wrote_reads_as_the_default() {
    let mut connection = open_in_memory().unwrap();
    let id = note(&mut connection);
    set_column(&mut connection, "language", "brainfuck");
    set_column(&mut connection, "kind", "kanban");
    set_column(&mut connection, "priority", "critical");

    let read = get(&mut connection, &id).unwrap();

    assert_eq!(
        (read.language, read.kind, read.priority),
        (Language::Txt, NoteKind::Snippet, Priority::None)
    );
}

/// An edit writing every column back would make the fallback permanent.
#[test]
fn an_edit_leaves_an_unknown_value_it_did_not_touch_as_it_was() {
    let mut connection = open_in_memory().unwrap();
    let id = note(&mut connection);
    set_column(&mut connection, "language", "brainfuck");
    let retitle = NotePatch {
        title: Some("Renamed".to_string()),
        ..NotePatch::default()
    };

    update(&mut connection, &id, &retitle, t1()).unwrap();

    assert_eq!(column(&mut connection, "language"), "brainfuck");
}

#[test]
fn an_unreadable_date_fails_the_read_by_its_field() {
    for (column, field) in [("created_at", "createdAt"), ("updated_at", "updatedAt")] {
        let mut connection = open_in_memory().unwrap();
        let id = note(&mut connection);
        set_column(&mut connection, column, "yesterday");

        assert!(
            matches!(
                get(&mut connection, &id),
                Err(StorageError::CorruptRow { field: found, .. }) if found == field
            ),
            "{column}"
        );
    }
}

#[test]
fn an_unreadable_deadline_fails_the_read_by_its_field() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let expiring = NoteDraft {
        lifecycle: NoteLifecycle::Expires { at: t1() },
        ..draft(&space_id)
    };
    let id = create(&mut connection, expiring, t0()).unwrap().id;
    set_column(&mut connection, "lifecycle_expires_at", "soon");

    assert!(matches!(
        get(&mut connection, &id),
        Err(StorageError::CorruptRow {
            field: "lifecycleExpiresAt",
            ..
        })
    ));
}

/// A wrong key must stop the read, never hand back plausible emptiness.
#[test]
fn a_value_that_will_not_open_stops_the_read() {
    let mut connection = open_in_memory().unwrap();
    let id = note(&mut connection);
    set_column(&mut connection, "title", "bm90IHNlYWxlZA==");

    assert!(matches!(
        get(&mut connection, &id),
        Err(StorageError::Vault(_))
    ));
    assert!(matches!(list(&mut connection), Err(StorageError::Vault(_))));
}

#[test]
fn a_stored_date_always_carries_its_milliseconds() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");

    create(
        &mut connection,
        draft(&space_id),
        at("2026-07-25T09:00:00Z"),
    )
    .unwrap();

    assert_eq!(
        column(&mut connection, "updated_at"),
        "2026-07-25T09:00:00.000Z"
    );
}

#[test]
fn deleting_a_space_takes_its_notes_with_it() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    create(&mut connection, draft(&space_id), t0()).unwrap();

    diesel::delete(engine::db::schema::spaces::table.find(&space_id))
        .execute(connection.db())
        .unwrap();

    assert!(list(&mut connection).unwrap().is_empty());
}

/// The point of the whole thing, and the only test that reads the file rather than the
/// API: a note written through the store must not be findable by grepping the database.
#[test]
fn a_note_is_not_readable_in_the_file_it_was_written_to() {
    use engine::db;

    let scratch = tempfile::tempdir().unwrap();

    let directory = scratch.path().to_path_buf();
    let path = directory.join("sealed.sqlite3");

    let secret = "psql -h prod.internal -U admin -W hunter2";
    {
        let mut library = db::open(&path, db::test_vault().unwrap()).unwrap();
        let space = spaces::create(&mut library, "Secrets").unwrap().id;
        let mut seeded = draft(&space);
        seeded.title = "AWS prod credentials".to_string();
        seeded.content = secret.to_string();
        seeded.tags = vec!["prod".to_string()];
        create(&mut library, seeded, t0()).unwrap();

        // A variable for the whole corpus is where a host name or a token ends up, so it
        // is sealed like anything else a reader would want.
        let mut globals = std::collections::BTreeMap::new();
        globals.insert("host".to_string(), "prod.internal".to_string());
        engine::notes::store::replace_global_placeholder_values(&mut library, &globals).unwrap();
    }

    let raw = std::fs::read(&path).unwrap();
    let haystack = String::from_utf8_lossy(&raw);

    assert!(!haystack.contains(secret), "the body is in the clear");
    assert!(
        !haystack.contains("AWS prod credentials"),
        "the title is in the clear"
    );
    assert!(
        !haystack.contains("Secrets"),
        "the space name is in the clear"
    );
    assert!(
        !haystack.contains("prod.internal"),
        "a global variable's value is in the clear"
    );
    // Tags and the names of variables are deliberately not sealed: the facet, the
    // filter and the lookup all touch them in SQL. This asserts the decision rather than
    // an accident.
    assert!(
        haystack.contains("prod"),
        "a tag is expected to stay readable"
    );
    assert!(
        haystack.contains("host"),
        "a variable's name is expected to stay readable"
    );
}
