use super::*;

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

/// Notes tagged as given, in one space; the last one trashed when `trash_last`.
fn corpus(connection: &mut Library, tags: &[&[&str]], trash_last: bool) -> Vec<String> {
    let space_id = space(connection, "Work");
    let ids: Vec<String> = tags
        .iter()
        .map(|carried| {
            create(connection, tagged(&space_id, carried), t0())
                .unwrap()
                .id
        })
        .collect();
    if trash_last {
        trash(connection, ids.last().unwrap(), t1()).unwrap();
    }
    ids
}

fn tags_of(connection: &mut Library, id: &str) -> Vec<String> {
    note_tags::table
        .filter(note_tags::note_id.eq(id))
        .select(note_tags::tag)
        .order(note_tags::tag.asc())
        .load(connection.db())
        .unwrap()
}

#[test]
fn the_tags_in_use_are_counted_over_the_live_notes_in_the_column_s_order() {
    let mut connection = open_in_memory().unwrap();
    corpus(
        &mut connection,
        &[&["ops", "Ci"], &["ops"], &["ops", "gone"]],
        true,
    );

    assert_eq!(
        tag_usage(&mut connection).unwrap(),
        [("Ci".to_string(), 1), ("ops".to_string(), 2)]
    );
}

/// A note carrying two of the tags is one note; the trash counts, as the rename touches it.
#[test]
fn the_notes_tagged_are_counted_once_each_the_trash_included() {
    let mut connection = open_in_memory().unwrap();
    corpus(
        &mut connection,
        &[&["a", "b"], &["b"], &["c"], &["a"]],
        true,
    );

    assert_eq!(
        count_notes_tagged(&mut connection, &strings(&["a", "b"])).unwrap(),
        3
    );
    assert_eq!(
        count_notes_tagged(&mut connection, &strings(&["none"])).unwrap(),
        0
    );
    assert_eq!(count_notes_tagged(&mut connection, &[]).unwrap(), 0);
}

#[test]
fn a_rename_moves_every_note_onto_the_new_tag_and_answers_how_many_it_touched() {
    let mut connection = open_in_memory().unwrap();
    let ids = corpus(
        &mut connection,
        &[&["auth"], &["authentication", "auth"], &["ops"]],
        false,
    );

    let renamed = retag(
        &mut connection,
        &strings(&["auth", "authentication"]),
        "security",
    )
    .unwrap();

    assert_eq!(renamed, 2);
    assert_eq!(tags_of(&mut connection, &ids[0]), ["security"]);
    assert_eq!(tags_of(&mut connection, &ids[1]), ["security"]);
    assert_eq!(tags_of(&mut connection, &ids[2]), ["ops"]);
}

/// The database cannot carry one tag twice on a note: renaming onto one in use merges.
#[test]
fn a_rename_onto_a_tag_in_use_merges_the_two() {
    let mut connection = open_in_memory().unwrap();
    let ids = corpus(
        &mut connection,
        &[&["auth", "security"], &["security"]],
        false,
    );

    retag(&mut connection, &strings(&["auth"]), "security").unwrap();

    assert_eq!(tags_of(&mut connection, &ids[0]), ["security"]);
    assert_eq!(
        tag_usage(&mut connection).unwrap(),
        [("security".to_string(), 2)]
    );
}

/// The key folds ASCII case: without sweeping the target along, `auth` → `Auth` would change
/// nothing.
#[test]
fn a_rename_that_corrects_the_case_alone_takes_effect() {
    let mut connection = open_in_memory().unwrap();
    let ids = corpus(&mut connection, &[&["auth"]], false);

    retag(&mut connection, &strings(&["auth"]), "Auth").unwrap();

    assert_eq!(tags_of(&mut connection, &ids[0]), ["Auth"]);
}

#[test]
fn a_rename_reaches_the_trash_and_leaves_every_date() {
    let mut connection = open_in_memory().unwrap();
    let ids = corpus(&mut connection, &[&["auth"], &["auth"]], true);

    let renamed = retag(&mut connection, &strings(&["auth"]), "security").unwrap();

    assert_eq!(renamed, 2);
    assert_eq!(tags_of(&mut connection, &ids[1]), ["security"]);
    assert_eq!(get(&mut connection, &ids[0]).unwrap().updated_at, t0());
    assert_eq!(retag(&mut connection, &[], "x").unwrap(), 0);
}

/// The rename answers the count its confirmation announced.
#[test]
fn a_rename_and_its_confirmation_count_the_same_notes() {
    let mut connection = open_in_memory().unwrap();
    corpus(&mut connection, &[&["a", "b"], &["b"], &["a"]], true);
    let sources = strings(&["a", "b"]);

    let announced = count_notes_tagged(&mut connection, &sources).unwrap();

    assert_eq!(retag(&mut connection, &sources, "c").unwrap(), announced);
}

#[test]
fn dropping_tags_takes_them_off_every_note_and_answers_how_many_carried_them() {
    let mut connection = open_in_memory().unwrap();
    let ids = corpus(
        &mut connection,
        &[&["a", "b", "keep"], &["b"], &["a"]],
        true,
    );
    let dropped = strings(&["a", "b"]);
    let announced = count_notes_tagged(&mut connection, &dropped).unwrap();

    let answered = drop_tags(&mut connection, &dropped).unwrap();

    assert_eq!((answered, announced), (3, 3));
    assert_eq!(tags_of(&mut connection, &ids[0]), ["keep"]);
    assert!(tags_of(&mut connection, &ids[2]).is_empty());
    assert_eq!(get(&mut connection, &ids[0]).unwrap().updated_at, t0());
    assert_eq!(drop_tags(&mut connection, &[]).unwrap(), 0);
}
