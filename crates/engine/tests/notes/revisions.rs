use super::*;
use engine::notes::revision::{KEEP, Revision};
use engine::notes::store::revisions::{compare, content_of, discard_from, list};
use engine::notes::store::{convert, restore_revision, write_formatted};

fn body(content: &str) -> NotePatch {
    NotePatch { content: Some(content.to_string()), ..NotePatch::default() }
}

fn written(connection: &mut Library, content: &str) -> String {
    let draft = NoteDraft {
        content: content.to_string(),
        ..snippet(&space(connection, &format!("Space of {content}")))
    };
    create(connection, draft, t0()).unwrap().id
}

fn kept(connection: &mut Library, id: &str) -> Vec<Revision> {
    let (connection, vault) = connection.split();
    list(connection, vault, id).unwrap()
}

/// The kept bodies of `id`, newest first, opened.
fn bodies(connection: &mut Library, id: &str) -> Vec<String> {
    kept(connection, id)
        .into_iter()
        .map(|revision| {
            let (connection, vault) = connection.split();
            content_of(connection, vault, id, &revision.id).unwrap().unwrap()
        })
        .collect()
}

fn edit(connection: &mut Library, id: &str, contents: &[&str]) {
    for content in contents {
        update(connection, id, &body(content), t1()).unwrap();
    }
}

#[test]
fn an_edit_of_the_body_keeps_the_body_it_replaced() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "select 1");

    update(&mut connection, &id, &body("select 2"), t1()).unwrap();

    let revisions = kept(&mut connection, &id);
    assert_eq!(revisions.len(), 1);
    assert_eq!(revisions[0].taken_at, t1());
    assert_eq!(revisions[0].characters, 8);
    assert_eq!(bodies(&mut connection, &id), ["select 1"]);
}

/// Written in part as its typing rests, an edit keeps the body it started from and no other.
#[test]
fn an_edit_written_in_several_times_keeps_one_version() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "select 1");

    edit(&mut connection, &id, &["select 1 from"]);
    for more in ["select 1 from a", "select 1 from a_table"] {
        let patch = NotePatch { same_edit: true, ..body(more) };
        update(&mut connection, &id, &patch, t1()).unwrap();
    }
    assert_eq!(bodies(&mut connection, &id), ["select 1"]);

    edit(&mut connection, &id, &["select 2"]);
    assert_eq!(bodies(&mut connection, &id), ["select 1 from a_table", "select 1"]);
}

/// A step of the edit that wrote the body: no version is kept of it, and no date moves.
#[test]
fn a_body_formatted_takes_the_place_of_the_one_typed() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "select 1");
    update(&mut connection, &id, &body("select  2"), t1()).unwrap();

    write_formatted(&mut connection, &id, "select  2", "select 2").unwrap().unwrap();

    let note = get(&mut connection, &id).unwrap();
    assert_eq!((note.content.as_str(), note.updated_at), ("select 2", t1()));
    assert_eq!(bodies(&mut connection, &id), ["select 1"]);
}

/// Formatting answers late: what was typed or deleted meanwhile stays so.
#[test]
fn a_body_changed_since_or_a_note_gone_is_not_formatted_over() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "select  1");
    update(&mut connection, &id, &body("select  2"), t1()).unwrap();

    assert!(
        write_formatted(&mut connection, &id, "select  1", "select 1")
            .unwrap()
            .is_none()
    );
    assert_eq!(get(&mut connection, &id).unwrap().content, "select  2");

    trash(&mut connection, &id, t1());
    assert!(
        write_formatted(&mut connection, &id, "select  2", "select 2")
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_edit_that_leaves_the_body_as_it_was_keeps_nothing() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "select 1");
    let title = NotePatch { title: Some("Renamed".to_string()), ..NotePatch::default() };

    update(&mut connection, &id, &title, t1()).unwrap();
    update(&mut connection, &id, &body("select 1"), t1()).unwrap();

    assert!(kept(&mut connection, &id).is_empty());
}

#[test]
fn the_first_body_of_an_empty_note_keeps_nothing() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "");

    update(&mut connection, &id, &body("select 1"), t1()).unwrap();

    assert!(kept(&mut connection, &id).is_empty());
}

/// A checklist's items and a drawing's scene are no body to compare: both kinds keep nothing.
#[test]
fn a_checklist_or_a_drawing_keeps_nothing() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let list_id = create(&mut connection, checklist(&space_id, vec![item("a", false)]), t0())
        .unwrap()
        .id;
    let drawing = NoteDraft {
        kind: NoteKind::Drawing,
        content: r#"{"scene":{"objects":[]}}"#.to_string(),
        ..snippet(&space_id)
    };
    let drawing_id = create(&mut connection, drawing, t0()).unwrap().id;

    let items = NotePatch { items: Some(vec![item("b", true)]), ..NotePatch::default() };
    update(&mut connection, &list_id, &items, t1()).unwrap();
    edit(&mut connection, &drawing_id, &[r#"{"scene":{"objects":[{}]}}"#]);

    assert!(kept(&mut connection, &list_id).is_empty());
    assert!(kept(&mut connection, &drawing_id).is_empty());
}

#[test]
fn a_change_of_kind_keeps_the_body_it_rewrites() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "- a\n- b");

    convert(&mut connection, &id, NoteKind::Checklist, t1()).unwrap();

    assert_eq!(bodies(&mut connection, &id), ["- a\n- b"]);
}

/// A conversion undone, then made again, would push the same body twice and rotate a
/// different version out of the cap.
#[test]
fn a_body_already_the_newest_kept_is_not_kept_twice() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "- a\n- b");
    let undo = NotePatch {
        kind: Some(NoteKind::Snippet),
        content: Some("- a\n- b".to_string()),
        items: Some(Vec::new()),
        ..NotePatch::default()
    };

    convert(&mut connection, &id, NoteKind::Checklist, t1()).unwrap();
    update(&mut connection, &id, &undo, t1()).unwrap();
    convert(&mut connection, &id, NoteKind::Checklist, t1()).unwrap();

    assert_eq!(bodies(&mut connection, &id), ["- a\n- b"]);
}

#[test]
fn the_history_keeps_the_newest_bodies_up_to_its_cap() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "v0");
    let versions: Vec<String> = (1..=KEEP + 5).map(|n| format!("v{n}")).collect();
    let typed: Vec<&str> = versions.iter().map(String::as_str).collect();

    edit(&mut connection, &id, &typed);

    let history = bodies(&mut connection, &id);
    assert_eq!(history.len(), KEEP);
    assert_eq!(history.first().map(String::as_str), Some(format!("v{}", KEEP + 4).as_str()));
    assert_eq!(history.last().map(String::as_str), Some("v5"));
}

/// The editor commits title, source and body back to back: two revisions can share a
/// millisecond, and the newest must still come first.
#[test]
fn bodies_kept_in_the_same_millisecond_list_newest_first() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "first");

    edit(&mut connection, &id, &["second", "third", "fourth"]);

    assert_eq!(bodies(&mut connection, &id), ["third", "second", "first"]);
}

#[test]
fn a_kept_body_is_not_readable_in_the_column_it_sits_in() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "secret token");
    edit(&mut connection, &id, &["rotated"]);

    let raw: Vec<String> = note_revisions::table
        .select(note_revisions::content)
        .load(connection.db())
        .unwrap();

    assert_eq!(raw.len(), 1);
    assert!(!raw[0].contains("secret"));
}

#[test]
fn a_kept_body_is_reached_through_its_own_note_only() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "mine");
    let other = written(&mut connection, "theirs");
    edit(&mut connection, &id, &["mine, edited"]);
    let revision = kept(&mut connection, &id)[0].id.clone();

    let (db, vault) = connection.split();
    assert_eq!(content_of(db, vault, &other, &revision).unwrap(), None);
    assert_eq!(compare(db, vault, &other, &revision).unwrap(), None);
    assert_eq!(content_of(db, vault, &id, "missing").unwrap(), None);
}

#[test]
fn a_kept_body_is_compared_with_the_current_one() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "before");
    edit(&mut connection, &id, &["after"]);
    let revision = kept(&mut connection, &id)[0].id.clone();

    let (db, vault) = connection.split();

    assert_eq!(
        compare(db, vault, &id, &revision).unwrap(),
        Some(("after".to_string(), "before".to_string()))
    );
}

#[test]
fn a_trashed_note_has_nothing_to_compare() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "before");
    edit(&mut connection, &id, &["after"]);
    let revision = kept(&mut connection, &id)[0].id.clone();
    trash(&mut connection, &id, t1());

    let (db, vault) = connection.split();

    assert_eq!(compare(db, vault, &id, &revision).unwrap(), None);
}

#[test]
fn restoring_puts_a_body_back_and_forgets_it_and_every_newer_one() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "A");
    edit(&mut connection, &id, &["B", "C", "D"]);
    let revisions = kept(&mut connection, &id);
    let b = revisions[1].id.clone();

    let restored = restore_revision(&mut connection, &id, &b).unwrap();

    assert_eq!(restored.content, "B");
    assert_eq!(get(&mut connection, &id).unwrap().content, "B");
    assert_eq!(bodies(&mut connection, &id), ["A"]);
}

/// Putting something back is not editing it, and the canvas sorts on that column.
#[test]
fn restoring_leaves_the_date_of_the_last_edit() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "A");
    edit(&mut connection, &id, &["B"]);
    let revision = kept(&mut connection, &id)[0].id.clone();

    restore_revision(&mut connection, &id, &revision).unwrap();

    assert_eq!(get(&mut connection, &id).unwrap().updated_at, t1());
}

#[test]
fn restoring_what_is_not_kept_fails_by_name() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "A");

    assert!(matches!(
        restore_revision(&mut connection, &id, "missing"),
        Err(StorageError::RevisionNotFound(revision)) if revision == "missing"
    ));
    assert!(matches!(
        restore_revision(&mut connection, "gone", "missing"),
        Err(StorageError::NoteNotFound(note)) if note == "gone"
    ));
}

#[test]
fn forgetting_from_a_body_not_kept_forgets_nothing() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "A");
    edit(&mut connection, &id, &["B"]);

    discard_from(connection.db(), &id, "missing").unwrap();

    assert_eq!(bodies(&mut connection, &id), ["A"]);
}

#[test]
fn a_purged_note_takes_its_history_with_it() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "A");
    edit(&mut connection, &id, &["B"]);

    trash(&mut connection, &id, t1());
    purge(&mut connection, std::slice::from_ref(&id)).unwrap();

    let left: i64 = note_revisions::table.count().get_result(connection.db()).unwrap();
    assert_eq!(left, 0);
}

#[test]
fn a_kept_body_with_an_unreadable_date_fails_the_listing_by_its_field() {
    let mut connection = open_in_memory().unwrap();
    let id = written(&mut connection, "A");
    edit(&mut connection, &id, &["B"]);
    diesel::update(note_revisions::table)
        .set(note_revisions::taken_at.eq("not a date"))
        .execute(connection.db())
        .unwrap();

    let (db, vault) = connection.split();

    assert!(matches!(list(db, vault, &id), Err(StorageError::CorruptRow { field: "takenAt", .. })));
}

#[test]
fn a_note_s_prose_is_kept_as_a_snippet_s_body_is() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let prose =
        NoteDraft { kind: NoteKind::Note, content: "**First** draft".to_string(), ..snippet(&space_id) };
    let id = create(&mut connection, prose, t0()).unwrap().id;

    edit(&mut connection, &id, &["Second draft"]);

    assert_eq!(bodies(&mut connection, &id), ["**First** draft"]);
}
