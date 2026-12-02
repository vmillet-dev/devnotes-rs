use std::collections::BTreeMap;

use engine::notes::checklist::ChecklistItem;
use engine::notes::drawing::{DrawingPictures, uri_of};
use engine::notes::kind::NoteKind;
use engine::notes::model::{NoteDraft, NotePatch, SampleNote};
use engine::notes::revision::DiffLine;
use engine::notes::view::{Grouping, NoteFilter, NoteOrder, NotesQuery};
use engine::notes::{
    convert_note, count_notes_tagged, create_note, delete_note, delete_notes, delete_tags,
    drawing_picture, drawing_thumbnail, duplicate_note, empty_trash, fill_placeholders, get_note,
    list_drawings, list_global_placeholders, list_revisions, list_tags, list_trash, purge_notes,
    query_notes, remove_tag, rename_tags, restore_notes, restore_revision, restore_trash,
    revision_diff, seed_samples, set_global_placeholders, set_placeholder_values, tag_notes,
    update_note,
};

use super::common::snippet;
use super::{Session, code};
use engine::error::ErrorCode;

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect()
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn titled(space_id: &str, title: &str, content: &str) -> NoteDraft {
    NoteDraft {
        title: title.to_string(),
        content: content.to_string(),
        ..snippet(space_id)
    }
}

fn written(session: &Session, draft: NoteDraft) -> String {
    session.call(|e| create_note(e, draft)).unwrap().note.id
}

fn everything() -> NotesQuery {
    NotesQuery {
        space_id: None,
        folder_id: None,
        search: String::new(),
        filter: NoteFilter::All,
        tags: Vec::new(),
        languages: Vec::new(),
        kinds: Vec::new(),
        priorities: Vec::new(),
        order: NoteOrder::default(),
        grouping: Grouping::None,
        ranked: false,
        now: chrono::Utc::now(),
        tz_offset_minutes: 0,
        pinned_first: false,
    }
}

fn listed(session: &Session) -> Vec<String> {
    let view = session.call(|e| query_notes(e, &everything())).unwrap();
    let mut titles: Vec<String> = view.cards().map(|card| card.title.clone()).collect();
    titles.sort();
    titles
}

fn body(content: &str) -> NotePatch {
    NotePatch {
        content: Some(content.to_string()),
        ..NotePatch::default()
    }
}

/// A PNG's eight signature bytes and one of its own, as a data URI.
fn png(mark: u8) -> String {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.push(mark);
    uri_of(&bytes)
}

#[test]
fn nothing_answers_before_a_library_is_open() {
    let session = Session::locked();

    let codes = [
        code(session.call(|e| get_note(e, "n"))),
        code(session.call(|e| create_note(e, snippet("s")))),
        code(session.call(|e| update_note(e, "n", &body("x")))),
        code(session.call(|e| delete_note(e, "n"))),
        code(session.call(|e| query_notes(e, &everything()))),
        code(session.call(|e| list_trash(e, ""))),
        code(session.call(list_tags)),
        code(session.call(|e| fill_placeholders(e, "{{a}}", &BTreeMap::new()))),
        code(session.call(|e| list_revisions(e, "n"))),
        code(session.call(list_drawings)),
    ];

    assert!(
        codes.iter().all(|found| *found == ErrorCode::Locked),
        "{codes:?}"
    );
}

#[test]
fn a_note_created_is_answered_decorated_and_listed() {
    let session = Session::open();
    let space = session.space("Work");

    let created = session
        .call(|e| create_note(e, titled(&space, "First", "psql -h {{host}}")))
        .unwrap();

    assert_eq!(created.placeholders[0].name, "host");
    assert_eq!(listed(&session), ["First"]);
    assert_eq!(
        session
            .call(|e| get_note(e, &created.note.id))
            .unwrap()
            .title,
        "First"
    );
}

#[test]
fn a_note_that_is_not_there_is_answered_by_its_code() {
    let session = Session::open();

    assert_eq!(
        code(session.call(|e| get_note(e, "missing"))),
        ErrorCode::NoteNotFound
    );
    assert_eq!(
        code(session.call(|e| update_note(e, "missing", &body("x")))),
        ErrorCode::NoteNotFound
    );
    assert_eq!(
        code(session.call(|e| delete_note(e, "missing"))),
        ErrorCode::NoteNotFound
    );
}

/// Read before anything is locked: a picture that is no PNG is refused as input.
#[test]
fn a_drawing_s_pictures_are_checked_before_the_library_is_asked() {
    let session = Session::locked();
    let patch = NotePatch {
        pictures: Some(DrawingPictures {
            thumbnail: "data:image/svg+xml;base64,PHN2Zz4=".to_string(),
            picture: png(2),
        }),
        ..NotePatch::default()
    };

    assert_eq!(
        code(session.call(|e| update_note(e, "n", &patch))),
        ErrorCode::InvalidInput
    );
}

#[test]
fn a_drawing_saved_with_its_pictures_shows_each_and_is_listed_to_embed() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(
        &session,
        NoteDraft {
            kind: NoteKind::Drawing,
            title: "Plan".to_string(),
            content: r#"{"scene":{"objects":[]}}"#.to_string(),
            ..snippet(&space)
        },
    );
    let saved = NotePatch {
        pictures: Some(DrawingPictures {
            thumbnail: png(1),
            picture: png(2),
        }),
        ..NotePatch::default()
    };

    session.call(|e| update_note(e, &id, &saved)).unwrap();

    assert_eq!(
        session.call(|e| drawing_thumbnail(e, &id)).unwrap(),
        Some(png(1))
    );
    assert_eq!(
        session.call(|e| drawing_picture(e, &id)).unwrap(),
        Some(png(2))
    );
    let drawings = session.call(list_drawings).unwrap();
    assert_eq!(drawings.len(), 1);
    assert_eq!(drawings[0].title, "Plan");
}

#[test]
fn a_change_of_kind_answers_the_body_it_had_for_its_undo() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(&session, titled(&space, "List", "- a\n- [x] b"));

    let converted = session
        .call(|e| convert_note(e, &id, NoteKind::Checklist))
        .unwrap();

    assert_eq!(converted.previous.content, "- a\n- [x] b");
    assert_eq!(
        converted.note.items,
        [
            ChecklistItem {
                text: "a".to_string(),
                done: false
            },
            ChecklistItem {
                text: "b".to_string(),
                done: true
            }
        ]
    );
}

#[test]
fn a_duplicate_is_answered_and_listed_beside_its_original() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(&session, titled(&space, "Original", "body"));

    let copy = session
        .call(|e| duplicate_note(e, &id, "Copy".to_string()))
        .unwrap();

    assert_ne!(copy.note.id, id);
    assert_eq!(listed(&session), ["Copy", "Original"]);
}

#[test]
fn a_kept_body_is_listed_compared_and_gone_back_to() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(&session, titled(&space, "Query", "select 1"));
    session
        .call(|e| update_note(e, &id, &body("select 2")))
        .unwrap();
    let kept = session.call(|e| list_revisions(e, &id)).unwrap();

    let diff = session
        .call(|e| revision_diff(e, &id, kept[0].id.clone()))
        .unwrap();
    let restored = session
        .call(|e| restore_revision(e, &id, &kept[0].id))
        .unwrap();

    assert_eq!(
        diff,
        [
            DiffLine::Dropped {
                text: "select 2".to_string()
            },
            DiffLine::Restored {
                text: "select 1".to_string()
            }
        ]
    );
    assert_eq!(restored.content, "select 1");
    assert!(session.call(|e| list_revisions(e, &id)).unwrap().is_empty());
}

#[test]
fn a_revision_that_is_not_kept_is_answered_by_its_code() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(&session, titled(&space, "Query", "select 1"));

    assert_eq!(
        code(session.call(|e| revision_diff(e, &id, "missing".to_string()))),
        ErrorCode::RevisionNotFound
    );
    assert_eq!(
        code(session.call(|e| restore_revision(e, &id, "missing"))),
        ErrorCode::RevisionNotFound
    );
}

// --- The trash.

#[test]
fn deleted_notes_wait_in_the_trash_and_come_back() {
    let session = Session::open();
    let space = session.space("Work");
    let first = written(&session, titled(&space, "First", "a"));
    let second = written(&session, titled(&space, "Second", "b"));

    session.call(|e| delete_note(e, &first)).unwrap();
    let deleted = session
        .call(|e| delete_notes(e, &[second.clone(), "missing".to_string()]))
        .unwrap();

    assert_eq!(deleted, 1);
    assert!(listed(&session).is_empty());
    assert_eq!(session.call(|e| list_trash(e, "")).unwrap().len(), 2);
    assert_eq!(
        session
            .call(|e| restore_notes(e, std::slice::from_ref(&first)))
            .unwrap(),
        1
    );
    assert_eq!(listed(&session), ["First"]);
}

#[test]
fn the_trash_is_searched_and_restored_by_what_it_shows() {
    let session = Session::open();
    let space = session.space("Work");
    let deploy = written(&session, titled(&space, "Déploiement", "kubectl apply"));
    let other = written(&session, titled(&space, "Other", "nothing"));
    session.call(|e| delete_notes(e, &[deploy, other])).unwrap();

    let found = session.call(|e| list_trash(e, "  DEPLOIEMENT ")).unwrap();
    let restored = session.call(|e| restore_trash(e, "kubectl")).unwrap();

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].preview, "kubectl apply");
    assert_eq!(restored, 1);
    assert_eq!(listed(&session), ["Déploiement"]);
}

#[test]
fn notes_purged_or_the_trash_emptied_are_gone_for_good() {
    let session = Session::open();
    let space = session.space("Work");
    let ids: Vec<String> = (0..3)
        .map(|n| written(&session, titled(&space, &n.to_string(), "x")))
        .collect();
    session.call(|e| delete_notes(e, &ids)).unwrap();

    assert_eq!(session.call(|e| purge_notes(e, &ids[..1])).unwrap(), 1);
    assert_eq!(session.call(empty_trash).unwrap(), 2);
    assert!(session.call(|e| list_trash(e, "")).unwrap().is_empty());
    assert_eq!(session.call(|e| restore_notes(e, &ids)).unwrap(), 0);
}

// --- Tags.

#[test]
fn a_tag_typed_with_its_hash_joins_the_stored_one() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(
        &session,
        NoteDraft {
            tags: strings(&["ops"]),
            ..titled(&space, "a", "x")
        },
    );
    let other = written(&session, titled(&space, "b", "x"));

    let added = session
        .call(|e| tag_notes(e, &[id.clone(), other.clone()], &strings(&["#OPS"])))
        .unwrap();
    let removed = session
        .call(|e| remove_tag(e, &[id.clone(), other], "#ops".to_string()))
        .unwrap();

    assert_eq!(added.len(), 1);
    assert_eq!(removed.len(), 2);
    assert!(
        session
            .call(|e| remove_tag(e, &[id], " # ".to_string()))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_tags_in_use_are_counted_and_renamed_by_the_count_they_announce() {
    let session = Session::open();
    let space = session.space("Work");
    written(
        &session,
        NoteDraft {
            tags: strings(&["auth", "api"]),
            ..titled(&space, "a", "x")
        },
    );
    written(
        &session,
        NoteDraft {
            tags: strings(&["auth"]),
            ..titled(&space, "b", "x")
        },
    );
    let gone = written(
        &session,
        NoteDraft {
            tags: strings(&["api"]),
            ..titled(&space, "c", "x")
        },
    );
    session.call(|e| delete_note(e, &gone)).unwrap();

    let usage: Vec<_> = session
        .call(list_tags)
        .unwrap()
        .into_iter()
        .map(|tag| (tag.tag, tag.note_count))
        .collect();
    let announced = session
        .call(|e| count_notes_tagged(e, &strings(&["#auth", "api"])))
        .unwrap();
    let renamed = session
        .call(|e| rename_tags(e, &strings(&["auth", "api"]), "#security"))
        .unwrap();

    assert_eq!(usage, [("api".to_string(), 1), ("auth".to_string(), 2)]);
    assert_eq!((announced, renamed), (3, 3));
    let usage = session.call(list_tags).unwrap();
    assert_eq!(usage[0].tag, "security");
}

#[test]
fn a_rename_onto_nothing_readable_is_refused_as_input() {
    let session = Session::open();

    assert_eq!(
        code(session.call(|e| rename_tags(e, &strings(&["auth"]), " # "))),
        ErrorCode::InvalidInput
    );
}

#[test]
fn deleting_tags_answers_the_notes_that_carried_them() {
    let session = Session::open();
    let space = session.space("Work");
    written(
        &session,
        NoteDraft {
            tags: strings(&["a", "b"]),
            ..titled(&space, "1", "x")
        },
    );
    written(
        &session,
        NoteDraft {
            tags: strings(&["b"]),
            ..titled(&space, "2", "x")
        },
    );

    assert_eq!(
        session
            .call(|e| delete_tags(e, &strings(&["#a", "B"])))
            .unwrap(),
        2
    );
    assert!(session.call(list_tags).unwrap().is_empty());
}

// --- Fields.

#[test]
fn a_note_s_values_are_kept_only_for_names_of_fields_with_something_typed() {
    let session = Session::open();
    let space = session.space("Work");
    let id = written(
        &session,
        titled(&space, "psql", "psql -h {{host}} -p {{port=5432}}"),
    );

    let shown = session
        .call(|e| {
            set_placeholder_values(
                e,
                &id,
                values(&[("host", "db"), ("port", ""), ("a b", "x")]),
            )
        })
        .unwrap();

    assert_eq!(shown.note.placeholder_values, values(&[("host", "db")]));
    assert_eq!(shown.placeholders[1].default_value, "5432");
}

#[test]
fn global_values_are_kept_the_same_way_and_suggested_under_a_note_s_own() {
    let session = Session::open();

    let kept = session
        .call(|e| {
            set_global_placeholders(
                e,
                values(&[("host", "global"), ("port", "6543"), ("empty", "")]),
            )
        })
        .unwrap();
    let filled = session
        .call(|e| {
            fill_placeholders(
                e,
                "{{host}}:{{port=5432}}/{{db=main}}",
                &values(&[("host", "mine")]),
            )
        })
        .unwrap();

    assert_eq!(kept, values(&[("host", "global"), ("port", "6543")]));
    assert_eq!(session.call(list_global_placeholders).unwrap(), kept);
    assert_eq!(filled, "mine:6543/main");
}

// --- The first launch.

#[test]
fn the_first_launch_writes_its_samples_and_answers_their_space() {
    let session = Session::open();
    let samples = vec![SampleNote {
        folder: Some(0),
        draft: titled("ignored", "Welcome", "Hello"),
    }];

    let space = session
        .call(|e| seed_samples(e, "Discover".to_string(), &strings(&["Start"]), samples))
        .unwrap();

    assert_eq!(space.name, "Discover");
    assert_eq!(listed(&session), ["Welcome"]);
}

#[test]
fn the_first_launch_refuses_a_name_it_cannot_write_before_writing_anything() {
    let session = Session::open();
    let sample = || {
        vec![SampleNote {
            folder: None,
            draft: titled("ignored", "Welcome", "Hello"),
        }]
    };

    assert_eq!(
        code(session.call(|e| seed_samples(e, "   ".to_string(), &[], sample()))),
        ErrorCode::InvalidInput
    );
    assert_eq!(
        code(session.call(|e| seed_samples(
            e,
            "Discover".to_string(),
            &strings(&["  "]),
            sample()
        ))),
        ErrorCode::InvalidInput
    );
    assert!(session.spaces().is_empty());
}
