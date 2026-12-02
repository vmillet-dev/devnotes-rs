use super::*;

fn snippet_with_fields(connection: &mut Library) -> String {
    let space_id = space(connection, "Work");
    create(connection, templated(&space_id), t0()).unwrap().id
}

#[test]
fn a_note_s_values_read_back_by_name_as_typed() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    let typed = values(&[("host", "db.internal"), ("Host", "other")]);

    let written = set_placeholder_values(&mut connection, &id, &typed).unwrap();

    assert_eq!(written.placeholder_values, typed);
    assert_eq!(get(&mut connection, &id).unwrap().placeholder_values, typed);
}

#[test]
fn values_written_again_replace_the_ones_before_whole() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    set_placeholder_values(
        &mut connection,
        &id,
        &values(&[("host", "a"), ("port", "1")]),
    )
    .unwrap();

    set_placeholder_values(&mut connection, &id, &values(&[("port", "2")])).unwrap();

    assert_eq!(
        get(&mut connection, &id).unwrap().placeholder_values,
        values(&[("port", "2")])
    );
}

/// Filling a field is not editing the note, and the canvas sorts on that column.
#[test]
fn writing_values_leaves_the_date_of_the_last_edit() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);

    set_placeholder_values(&mut connection, &id, &values(&[("host", "db")])).unwrap();

    assert_eq!(get(&mut connection, &id).unwrap().updated_at, t0());
}

#[test]
fn values_for_a_note_that_is_not_there_fail_by_name() {
    let mut connection = open_in_memory().unwrap();

    assert!(matches!(
        set_placeholder_values(&mut connection, "missing", &values(&[("host", "db")])),
        Err(StorageError::NoteNotFound(id)) if id == "missing"
    ));
}

#[test]
fn a_value_is_sealed_and_its_name_is_not() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    set_placeholder_values(
        &mut connection,
        &id,
        &values(&[("host", "secret.internal")]),
    )
    .unwrap();

    let rows: Vec<(String, String)> = note_placeholders::table
        .select((note_placeholders::name, note_placeholders::value))
        .load(connection.db())
        .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "host");
    assert!(!rows[0].1.contains("secret"));
}

#[test]
fn a_list_of_notes_carries_each_note_s_own_values() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let first = create(&mut connection, templated(&space_id), t0())
        .unwrap()
        .id;
    let second = create(&mut connection, templated(&space_id), t1())
        .unwrap()
        .id;
    set_placeholder_values(&mut connection, &first, &values(&[("host", "one")])).unwrap();
    set_placeholder_values(&mut connection, &second, &values(&[("host", "two")])).unwrap();

    let read: Vec<_> = list(&mut connection)
        .unwrap()
        .into_iter()
        .map(|note| note.placeholder_values)
        .collect();

    assert_eq!(
        read,
        [values(&[("host", "two")]), values(&[("host", "one")])]
    );
}

#[test]
fn global_values_are_replaced_whole_and_read_by_name() {
    let mut connection = open_in_memory().unwrap();

    replace_global_placeholder_values(&mut connection, &values(&[("port", "1"), ("host", "a")]))
        .unwrap();
    replace_global_placeholder_values(&mut connection, &values(&[("user", "ada"), ("host", "b")]))
        .unwrap();

    assert_eq!(
        global_placeholder_values(&mut connection).unwrap(),
        values(&[("host", "b"), ("user", "ada")])
    );
}

#[test]
fn global_values_emptied_hold_nothing_and_are_sealed_while_held() {
    let mut connection = open_in_memory().unwrap();
    replace_global_placeholder_values(&mut connection, &values(&[("host", "secret")])).unwrap();
    let sealed: Vec<String> = engine::db::schema::global_placeholders::table
        .select(engine::db::schema::global_placeholders::value)
        .load(connection.db())
        .unwrap();

    replace_global_placeholder_values(&mut connection, &BTreeMap::new()).unwrap();

    assert!(!sealed[0].contains("secret"));
    assert!(
        global_placeholder_values(&mut connection)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_trashed_note_s_values_cannot_be_written() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    trash(&mut connection, &id, t1()).unwrap();

    assert!(matches!(
        set_placeholder_values(&mut connection, &id, &values(&[("host", "db")])),
        Err(StorageError::NoteNotFound(_))
    ));
}

/// The text says which fields exist: a value whose token was renamed waits for it to return.
#[test]
fn a_value_whose_token_left_the_text_stays_stored_but_out_of_the_fields() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    set_placeholder_values(&mut connection, &id, &values(&[("host", "db")])).unwrap();
    let renamed = NotePatch {
        content: Some("psql -h {{hostname}}".to_string()),
        ..NotePatch::default()
    };

    let edited = update(&mut connection, &id, &renamed, t1()).unwrap();

    assert_eq!(edited.placeholder_values, values(&[("host", "db")]));
    let fields = engine::notes::model::decorate(edited, t1()).placeholders;
    assert_eq!(fields.len(), 1);
    assert_eq!(
        (fields[0].name.as_str(), fields[0].value.as_str()),
        ("hostname", "")
    );
}

#[test]
fn a_global_value_belongs_to_no_note_and_outlives_a_purge() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    set_placeholder_values(&mut connection, &id, &values(&[("port", "1")])).unwrap();
    replace_global_placeholder_values(&mut connection, &values(&[("host", "db")])).unwrap();
    trash(&mut connection, &id, t1()).unwrap();

    purge(&mut connection, std::slice::from_ref(&id)).unwrap();

    assert_eq!(
        global_placeholder_values(&mut connection).unwrap(),
        values(&[("host", "db")])
    );
    let left: i64 = note_placeholders::table
        .count()
        .get_result(connection.db())
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn a_global_value_reaches_a_card_as_its_field_s_suggestion() {
    let mut connection = open_in_memory().unwrap();
    let id = snippet_with_fields(&mut connection);
    replace_global_placeholder_values(&mut connection, &values(&[("host", "db.internal")]))
        .unwrap();
    let mut shown = engine::notes::model::decorate(get(&mut connection, &id).unwrap(), t1());

    engine::notes::store::decorations(&mut connection)
        .unwrap()
        .apply([&mut shown]);

    let host = shown
        .placeholders
        .iter()
        .find(|field| field.name == "host")
        .unwrap();
    assert_eq!(
        (host.default_value.as_str(), host.value.as_str()),
        ("db.internal", "")
    );
}
