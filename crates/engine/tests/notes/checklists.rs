use super::*;

fn items(connection: &mut Library, id: &str, written: Vec<ChecklistItem>) -> Vec<ChecklistItem> {
    let patch = NotePatch {
        items: Some(written),
        ..NotePatch::default()
    };
    update(connection, id, &patch, t1()).unwrap();
    get(connection, id).unwrap().items
}

fn todo_list(connection: &mut Library, written: Vec<ChecklistItem>) -> String {
    let space_id = space(connection, "Work");
    create(connection, checklist(&space_id, written), t0())
        .unwrap()
        .id
}

#[test]
fn a_todo_list_reads_back_its_items_in_order_with_their_state() {
    let mut connection = open_in_memory().unwrap();
    let written = vec![item("b", true), item("a", false), item("b", true)];

    let id = todo_list(&mut connection, written.clone());

    assert_eq!(get(&mut connection, &id).unwrap().items, written);
}

#[test]
fn a_list_written_again_replaces_the_one_before_whole() {
    let mut connection = open_in_memory().unwrap();
    let id = todo_list(
        &mut connection,
        vec![item("a", false), item("b", false), item("c", false)],
    );

    let shorter = items(
        &mut connection,
        &id,
        vec![item("c", true), item("a", false)],
    );

    assert_eq!(shorter, [item("c", true), item("a", false)]);
    let rows: i64 = note_items::table
        .count()
        .get_result(connection.db())
        .unwrap();
    assert_eq!(rows, 2);
}

#[test]
fn a_list_emptied_holds_nothing() {
    let mut connection = open_in_memory().unwrap();
    let id = todo_list(&mut connection, vec![item("a", false)]);

    assert!(items(&mut connection, &id, Vec::new()).is_empty());
}

#[test]
fn blank_items_are_left_out_and_the_others_trimmed() {
    let mut connection = open_in_memory().unwrap();
    let id = todo_list(
        &mut connection,
        vec![item("  a  ", false), item("   ", true)],
    );

    assert_eq!(get(&mut connection, &id).unwrap().items, [item("a", false)]);
}

#[test]
fn an_item_s_text_is_sealed_in_its_column() {
    let mut connection = open_in_memory().unwrap();
    todo_list(&mut connection, vec![item("secret task", false)]);

    let texts: Vec<String> = note_items::table
        .select(note_items::text)
        .load(connection.db())
        .unwrap();

    assert_eq!(texts.len(), 1);
    assert!(!texts[0].contains("secret"));
}

#[test]
fn a_list_of_notes_carries_each_note_s_own_items() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    create(
        &mut connection,
        checklist(&space_id, vec![item("first", false)]),
        t0(),
    )
    .unwrap();
    create(
        &mut connection,
        checklist(&space_id, vec![item("second", true)]),
        t1(),
    )
    .unwrap();

    let read: Vec<Vec<ChecklistItem>> = list(&mut connection)
        .unwrap()
        .into_iter()
        .map(|note| note.items)
        .collect();

    assert_eq!(
        read,
        [vec![item("second", true)], vec![item("first", false)]]
    );
}
