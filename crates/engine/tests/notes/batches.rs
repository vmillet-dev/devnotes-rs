use super::*;
use engine::notes::model::{NotePlacement, NoteTag};
use engine::notes::store::{remove_tag, restore_tags, set_pinned_many};

struct Desk {
    connection: Library,
    work: String,
    home: String,
}

fn desk() -> Desk {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    Desk {
        connection,
        work,
        home,
    }
}

impl Desk {
    fn note(&mut self, draft: NoteDraft) -> String {
        create(&mut self.connection, draft, t0()).unwrap().id
    }

    fn folder(&mut self, space_id: &str, name: &str) -> String {
        engine::folders::store::create(&mut self.connection, space_id, None, name, t0())
            .unwrap()
            .id
    }

    fn read(&mut self, id: &str) -> Note {
        get(&mut self.connection, id).unwrap()
    }
}

fn pair(note_id: &str, tag: &str) -> NoteTag {
    NoteTag {
        note_id: note_id.to_string(),
        tag: tag.to_string(),
    }
}

fn pairs(found: &[NoteTag]) -> Vec<(String, String)> {
    let mut found: Vec<_> = found
        .iter()
        .map(|each| (each.note_id.clone(), each.tag.clone()))
        .collect();
    found.sort();
    found
}

// --- Moving.

#[test]
fn a_move_answers_where_each_note_it_moved_came_from() {
    let mut desk = desk();
    let work = desk.work.clone();
    let folder = desk.folder(&work, "Infra");
    let filed = desk.note(NoteDraft {
        folder_id: Some(folder.clone()),
        ..draft(&work)
    });
    let loose = desk.note(draft(&work));
    let home = desk.home.clone();
    let already_there = desk.note(draft(&home));

    let moved = move_many(
        &mut desk.connection,
        &[
            filed.clone(),
            loose.clone(),
            already_there.clone(),
            "missing".to_string(),
        ],
        &home,
    )
    .unwrap();

    let mut from: Vec<_> = moved
        .iter()
        .map(|placement| (placement.note_id.clone(), placement.folder_id.clone()))
        .collect();
    from.sort();
    let mut expected = vec![(filed.clone(), Some(folder)), (loose.clone(), None)];
    expected.sort();
    assert_eq!(from, expected);
    assert!(moved.iter().all(|placement| placement.space_id == work));
    for id in [&filed, &loose] {
        let read = desk.read(id);
        assert_eq!(
            (read.space_id.as_str(), read.folder_id.as_deref()),
            (home.as_str(), None)
        );
        assert_eq!(read.updated_at, t0());
    }
}

/// Out of its folder, in its own space too.
#[test]
fn a_move_into_a_note_s_own_space_takes_it_out_of_its_folder() {
    let mut desk = desk();
    let work = desk.work.clone();
    let folder = desk.folder(&work, "Infra");
    let filed = desk.note(NoteDraft {
        folder_id: Some(folder),
        ..draft(&work)
    });

    let moved = move_many(&mut desk.connection, std::slice::from_ref(&filed), &work).unwrap();

    assert_eq!(moved.len(), 1);
    assert_eq!(desk.read(&filed).folder_id, None);
}

#[test]
fn a_move_to_a_space_that_does_not_exist_moves_nothing() {
    let mut desk = desk();
    let work = desk.work.clone();
    let id = desk.note(draft(&work));

    assert!(matches!(
        move_many(&mut desk.connection, std::slice::from_ref(&id), "nowhere"),
        Err(StorageError::SpaceNotFound(_))
    ));
    assert_eq!(desk.read(&id).space_id, work);
    assert!(
        move_many(&mut desk.connection, &[], "nowhere")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_trashed_note_is_not_moved() {
    let mut desk = desk();
    let work = desk.work.clone();
    let home = desk.home.clone();
    let id = desk.note(draft(&work));
    trash(&mut desk.connection, &id, t1()).unwrap();

    assert!(
        move_many(&mut desk.connection, &[id], &home)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_move_undone_puts_each_note_back_in_its_space_and_folder() {
    let mut desk = desk();
    let work = desk.work.clone();
    let home = desk.home.clone();
    let folder = desk.folder(&work, "Infra");
    let filed = desk.note(NoteDraft {
        folder_id: Some(folder.clone()),
        ..draft(&work)
    });
    let loose = desk.note(draft(&work));
    let moved = move_many(&mut desk.connection, &[filed.clone(), loose.clone()], &home).unwrap();

    let restored = restore_placements(&mut desk.connection, &moved).unwrap();

    assert_eq!(restored, 2);
    let back = desk.read(&filed);
    assert_eq!(
        (back.space_id.as_str(), back.folder_id.as_deref()),
        (work.as_str(), Some(folder.as_str()))
    );
    assert_eq!(desk.read(&loose).space_id, work);
    assert_eq!(restore_placements(&mut desk.connection, &[]).unwrap(), 0);
}

/// A folder deleted since leaves the note loose, as deleting the folder would have.
#[test]
fn a_move_undone_into_a_folder_gone_since_leaves_the_note_loose() {
    let mut desk = desk();
    let work = desk.work.clone();
    let home = desk.home.clone();
    let placement = |note_id: &str, folder: &str| NotePlacement {
        note_id: note_id.to_string(),
        space_id: work.clone(),
        folder_id: Some(folder.to_string()),
    };
    let id = desk.note(draft(&home));

    restore_placements(&mut desk.connection, &[placement(&id, "gone")]).unwrap();

    let back = desk.read(&id);
    assert_eq!(
        (back.space_id.as_str(), back.folder_id),
        (work.as_str(), None)
    );
}

/// A space dropped since is no error: the rest still goes back.
#[test]
fn a_move_undone_skips_a_space_gone_since_and_a_trashed_note() {
    let mut desk = desk();
    let home = desk.home.clone();
    let work = desk.work.clone();
    let kept = desk.note(draft(&home));
    let trashed = desk.note(draft(&home));
    trash(&mut desk.connection, &trashed, t1()).unwrap();
    let placements = [
        NotePlacement {
            note_id: kept.clone(),
            space_id: "gone".to_string(),
            folder_id: None,
        },
        NotePlacement {
            note_id: trashed.clone(),
            space_id: work.clone(),
            folder_id: None,
        },
    ];

    assert_eq!(
        restore_placements(&mut desk.connection, &placements).unwrap(),
        0
    );
    assert_eq!(desk.read(&kept).space_id, home);
}

// --- Tagging.

#[test]
fn tagging_adds_to_what_each_note_carries_and_answers_only_the_pairs_it_added() {
    let mut desk = desk();
    let work = desk.work.clone();
    let carrying = desk.note(tagged(&work, &["OPS"]));
    let bare = desk.note(tagged(&work, &[]));
    let trashed = desk.note(tagged(&work, &[]));
    trash(&mut desk.connection, &trashed, t1()).unwrap();
    let ids = [
        carrying.clone(),
        bare.clone(),
        trashed,
        "missing".to_string(),
    ];

    let added = tag_many(
        &mut desk.connection,
        &ids,
        &["ops".to_string(), "ci".to_string()],
    )
    .unwrap();

    let mut expected = vec![
        (carrying.clone(), "ci".to_string()),
        (bare.clone(), "ci".to_string()),
        (bare.clone(), "ops".to_string()),
    ];
    expected.sort();
    assert_eq!(pairs(&added), expected);
    assert_eq!(desk.read(&carrying).tags, ["ci", "OPS"]);
    assert_eq!(desk.read(&bare).updated_at, t0());
}

#[test]
fn tagging_nothing_or_with_nothing_adds_nothing() {
    let mut desk = desk();
    let work = desk.work.clone();
    let id = desk.note(draft(&work));

    assert!(
        tag_many(&mut desk.connection, &[], &["x".to_string()])
            .unwrap()
            .is_empty()
    );
    assert!(
        tag_many(&mut desk.connection, &[id], &[])
            .unwrap()
            .is_empty()
    );
}

/// The undo strips exactly what was added, never a tag the note already carried.
#[test]
fn tagging_undone_takes_off_exactly_the_pairs_it_added() {
    let mut desk = desk();
    let work = desk.work.clone();
    let carrying = desk.note(tagged(&work, &["ops"]));
    let bare = desk.note(tagged(&work, &[]));
    let added = tag_many(
        &mut desk.connection,
        &[carrying.clone(), bare.clone()],
        &["ops".to_string()],
    )
    .unwrap();

    let removed = untag_many(&mut desk.connection, &added).unwrap();

    assert_eq!(removed, 1);
    assert_eq!(desk.read(&carrying).tags, ["ops"]);
    assert!(desk.read(&bare).tags.is_empty());
    assert_eq!(untag_many(&mut desk.connection, &[]).unwrap(), 0);
}

#[test]
fn a_tag_taken_off_answers_the_pairs_as_each_note_spelled_them() {
    let mut desk = desk();
    let work = desk.work.clone();
    let upper = desk.note(tagged(&work, &["OPS", "keep"]));
    let lower = desk.note(tagged(&work, &["ops"]));
    let bare = desk.note(tagged(&work, &[]));
    let trashed = desk.note(tagged(&work, &["ops"]));
    trash(&mut desk.connection, &trashed, t1()).unwrap();
    let ids = [upper.clone(), lower.clone(), bare, trashed.clone()];

    let removed = remove_tag(&mut desk.connection, &ids, "ops").unwrap();

    let mut expected = vec![
        (upper.clone(), "OPS".to_string()),
        (lower.clone(), "ops".to_string()),
    ];
    expected.sort();
    assert_eq!(pairs(&removed), expected);
    assert_eq!(desk.read(&upper).tags, ["keep"]);
    assert_eq!(desk.read(&upper).updated_at, t0());
    assert!(
        remove_tag(&mut desk.connection, &[], "ops")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_tag_taken_off_and_undone_comes_back_on_the_live_notes_alone() {
    let mut desk = desk();
    let work = desk.work.clone();
    let live = desk.note(tagged(&work, &["ops"]));
    let trashed = desk.note(tagged(&work, &[]));
    trash(&mut desk.connection, &trashed, t1()).unwrap();
    let removed = remove_tag(&mut desk.connection, std::slice::from_ref(&live), "ops").unwrap();

    let back = restore_tags(
        &mut desk.connection,
        &[removed[0].clone(), pair(&trashed, "ops")],
    )
    .unwrap();

    assert_eq!(back, 1);
    assert_eq!(desk.read(&live).tags, ["ops"]);
    assert_eq!(restore_tags(&mut desk.connection, &[]).unwrap(), 0);
    assert_eq!(
        restore_tags(&mut desk.connection, &[pair(&trashed, "x")]).unwrap(),
        0
    );
}

// --- Pins and priorities: triage, never an edit.

#[test]
fn a_pin_answers_the_notes_whose_pin_changed_and_dates_none() {
    let mut desk = desk();
    let work = desk.work.clone();
    let pinned = desk.note(NoteDraft {
        pinned: true,
        ..draft(&work)
    });
    let loose = desk.note(draft(&work));

    let changed =
        set_pinned_many(&mut desk.connection, &[pinned.clone(), loose.clone()], true).unwrap();

    assert_eq!(changed, std::slice::from_ref(&loose));
    assert!(desk.read(&loose).pinned);
    assert_eq!(desk.read(&loose).updated_at, t0());
    assert!(
        set_pinned_many(&mut desk.connection, &[], true)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_priority_answers_what_each_note_had_and_its_undo_gives_each_its_own_back() {
    let mut desk = desk();
    let work = desk.work.clone();
    let low = desk.note(NoteDraft {
        priority: Priority::Low,
        ..draft(&work)
    });
    let high = desk.note(NoteDraft {
        priority: Priority::High,
        ..draft(&work)
    });
    let urgent = desk.note(NoteDraft {
        priority: Priority::Urgent,
        ..draft(&work)
    });

    let previous = set_priority_many(
        &mut desk.connection,
        &[low.clone(), high.clone(), urgent.clone()],
        Priority::Urgent,
    )
    .unwrap();

    let mut had: Vec<_> = previous
        .iter()
        .map(|change| (change.note_id.clone(), change.priority))
        .collect();
    had.sort();
    let mut expected = vec![(low.clone(), Priority::Low), (high.clone(), Priority::High)];
    expected.sort();
    assert_eq!(had, expected);
    assert_eq!(desk.read(&low).priority, Priority::Urgent);
    assert_eq!(desk.read(&low).updated_at, t0());

    assert_eq!(
        restore_priorities(&mut desk.connection, &previous).unwrap(),
        2
    );
    assert_eq!(desk.read(&low).priority, Priority::Low);
    assert_eq!(desk.read(&high).priority, Priority::High);
}

#[test]
fn a_priority_skips_the_trash_and_nothing_given_does_nothing() {
    let mut desk = desk();
    let work = desk.work.clone();
    let trashed = desk.note(draft(&work));
    trash(&mut desk.connection, &trashed, t1()).unwrap();
    let previous = [NotePriority {
        note_id: trashed.clone(),
        priority: Priority::High,
    }];

    assert!(
        set_priority_many(
            &mut desk.connection,
            std::slice::from_ref(&trashed),
            Priority::High
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        restore_priorities(&mut desk.connection, &previous).unwrap(),
        0
    );
    assert!(
        set_priority_many(&mut desk.connection, &[], Priority::High)
            .unwrap()
            .is_empty()
    );
    assert_eq!(restore_priorities(&mut desk.connection, &[]).unwrap(), 0);
}
