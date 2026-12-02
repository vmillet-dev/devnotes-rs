use super::*;
use engine::notes::model::PREVIEW_LINES;
use engine::notes::view::FacetCount;

fn fetched(connection: &mut Library, request: &NotesQuery) -> Vec<String> {
    fetch(connection, request)
        .unwrap()
        .0
        .into_iter()
        .map(|note| note.title)
        .collect()
}

fn titled(space_id: &str, title: &str) -> NoteDraft {
    NoteDraft {
        title: title.to_string(),
        ..draft(space_id)
    }
}

fn written(connection: &mut Library, draft: NoteDraft, at_: &str) -> String {
    create(connection, draft, at(at_)).unwrap().id
}

fn in_space(space_id: &str) -> NotesQuery {
    NotesQuery {
        space_id: Some(space_id.to_string()),
        ..all_notes()
    }
}

#[test]
fn a_query_reads_the_live_notes_edited_last_first() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    written(
        &mut connection,
        titled(&space_id, "old"),
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        titled(&space_id, "new"),
        "2026-07-20T00:00:00.000Z",
    );
    let gone = written(
        &mut connection,
        titled(&space_id, "gone"),
        "2026-07-24T00:00:00.000Z",
    );
    trash(&mut connection, &gone, t1()).unwrap();

    assert_eq!(fetched(&mut connection, &all_notes()), ["new", "old"]);
}

#[test]
fn notes_edited_in_the_same_instant_come_by_id() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let mut ids: Vec<String> = (0..4)
        .map(|n| {
            written(
                &mut connection,
                titled(&space_id, &n.to_string()),
                "2026-07-20T00:00:00.000Z",
            )
        })
        .collect();
    ids.sort();

    let read: Vec<String> = fetch(&mut connection, &all_notes())
        .unwrap()
        .0
        .into_iter()
        .map(|note| note.id)
        .collect();

    assert_eq!(read, ids);
}

#[test]
fn a_space_keeps_its_own_notes_and_none_keeps_every_space_s() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    written(
        &mut connection,
        titled(&work, "work"),
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        titled(&home, "home"),
        "2026-07-02T00:00:00.000Z",
    );

    assert_eq!(fetched(&mut connection, &in_space(&work)), ["work"]);
    assert_eq!(fetched(&mut connection, &all_notes()), ["home", "work"]);
}

#[test]
fn an_opened_folder_keeps_the_notes_filed_under_it_at_any_depth() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let top = engine::folders::store::create(&mut connection, &space_id, None, "Top", t0())
        .unwrap()
        .id;
    let below =
        engine::folders::store::create(&mut connection, &space_id, Some(&top), "Below", t0())
            .unwrap()
            .id;
    let beside = engine::folders::store::create(&mut connection, &space_id, None, "Beside", t0())
        .unwrap()
        .id;
    for (folder, title, instant) in [
        (Some(&top), "top", "2026-07-03T00:00:00.000Z"),
        (Some(&below), "below", "2026-07-02T00:00:00.000Z"),
        (Some(&beside), "beside", "2026-07-01T00:00:00.000Z"),
        (None, "loose", "2026-07-04T00:00:00.000Z"),
    ] {
        let filed = NoteDraft {
            folder_id: folder.cloned(),
            ..titled(&space_id, title)
        };
        written(&mut connection, filed, instant);
    }
    let opened = NotesQuery {
        folder_id: Some(top),
        ..in_space(&space_id)
    };

    assert_eq!(fetched(&mut connection, &opened), ["top", "below"]);
}

/// Past the bind limit the sub-tree is kept after the read rather than bound.
#[test]
fn a_folder_with_more_sub_folders_than_can_be_bound_still_keeps_its_notes() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let top = engine::folders::store::create(&mut connection, &space_id, None, "Top", t0())
        .unwrap()
        .id;
    let mut last = top.clone();
    for n in 0..500 {
        last = engine::folders::store::create(
            &mut connection,
            &space_id,
            Some(&top),
            &format!("f{n}"),
            t0(),
        )
        .unwrap()
        .id;
    }
    let deep = NoteDraft {
        folder_id: Some(last),
        ..titled(&space_id, "deep")
    };
    written(&mut connection, deep, "2026-07-02T00:00:00.000Z");
    written(
        &mut connection,
        titled(&space_id, "loose"),
        "2026-07-03T00:00:00.000Z",
    );
    let opened = NotesQuery {
        folder_id: Some(top),
        ..in_space(&space_id)
    };

    assert_eq!(fetched(&mut connection, &opened), ["deep"]);
}

#[test]
fn the_quick_filter_keeps_the_pinned_or_the_notes_with_a_deadline() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let pinned = NoteDraft {
        pinned: true,
        ..titled(&space_id, "pinned")
    };
    let expiring = NoteDraft {
        lifecycle: NoteLifecycle::Expires { at: t1() },
        ..titled(&space_id, "expiring")
    };
    written(&mut connection, pinned, "2026-07-01T00:00:00.000Z");
    written(&mut connection, expiring, "2026-07-02T00:00:00.000Z");
    written(
        &mut connection,
        titled(&space_id, "plain"),
        "2026-07-03T00:00:00.000Z",
    );

    for (filter, kept) in [
        (NoteFilter::Pinned, "pinned"),
        (NoteFilter::Untriaged, "expiring"),
    ] {
        let request = NotesQuery {
            filter,
            ..all_notes()
        };
        assert_eq!(fetched(&mut connection, &request), [kept], "{filter:?}");
    }
}

#[test]
fn the_rails_keep_the_snippets_of_a_language_and_the_notes_of_a_kind_or_priority() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    written(
        &mut connection,
        NoteDraft {
            title: "sql".into(),
            ..written_in(&space_id, Language::Sql)
        },
        "2026-07-01T00:00:00.000Z",
    );
    let prose = NoteDraft {
        kind: NoteKind::Note,
        priority: Priority::High,
        ..titled(&space_id, "prose")
    };
    written(&mut connection, prose, "2026-07-02T00:00:00.000Z");
    let rails = [
        NotesQuery {
            languages: vec![Language::Sql, Language::Txt],
            ..all_notes()
        },
        NotesQuery {
            kinds: vec![NoteKind::Note],
            ..all_notes()
        },
        NotesQuery {
            priorities: vec![Priority::High, Priority::Urgent],
            ..all_notes()
        },
    ];

    let kept: Vec<Vec<String>> = rails
        .iter()
        .map(|request| fetched(&mut connection, request))
        .collect();

    assert_eq!(kept, [vec!["sql"], vec!["prose"], vec!["prose"]]);
}

#[test]
fn a_tag_rail_keeps_a_note_carrying_any_of_its_tags_as_written_or_typed() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    written(
        &mut connection,
        NoteDraft {
            title: "ops".into(),
            ..tagged(&space_id, &["Ops"])
        },
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        NoteDraft {
            title: "ci".into(),
            ..tagged(&space_id, &["ci"])
        },
        "2026-07-02T00:00:00.000Z",
    );
    written(
        &mut connection,
        NoteDraft {
            title: "none".into(),
            ..tagged(&space_id, &[])
        },
        "2026-07-03T00:00:00.000Z",
    );
    let request = NotesQuery {
        tags: vec!["#OPS".to_string(), "ci".to_string()],
        ..all_notes()
    };

    assert_eq!(fetched(&mut connection, &request), ["ci", "ops"]);
}

#[test]
fn facets_count_the_live_notes_of_the_space() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    written(
        &mut connection,
        NoteDraft {
            kind: NoteKind::Note,
            ..tagged(&work, &["ops"])
        },
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        NoteDraft {
            priority: Priority::Low,
            ..written_in(&work, Language::Sql)
        },
        "2026-07-02T00:00:00.000Z",
    );
    written(
        &mut connection,
        tagged(&home, &["home"]),
        "2026-07-03T00:00:00.000Z",
    );
    let gone = written(
        &mut connection,
        tagged(&work, &["gone"]),
        "2026-07-04T00:00:00.000Z",
    );
    trash(&mut connection, &gone, t1()).unwrap();

    let facets = fetch(&mut connection, &in_space(&work)).unwrap().1;

    let tags: Vec<_> = facets
        .tags
        .iter()
        .map(|tag| (tag.value.as_str(), tag.count))
        .collect();
    assert_eq!(tags, [("api", 1), ("auth", 1), ("ops", 1)]);
    assert_eq!(
        facets.languages,
        [FacetCount {
            value: Language::Sql,
            count: 1
        }]
    );
    assert_eq!(
        facets.kinds[0],
        FacetCount {
            value: NoteKind::Snippet,
            count: 1
        }
    );
    assert_eq!(
        facets.kinds[1],
        FacetCount {
            value: NoteKind::Note,
            count: 1
        }
    );
    assert_eq!(
        facets.priorities[1],
        FacetCount {
            value: Priority::Low,
            count: 1
        }
    );
    assert_eq!(
        fetch(&mut connection, &all_notes()).unwrap().1.tags.len(),
        4
    );
}

/// Tags that differ in case only are one, as the column compares them.
#[test]
fn facets_count_tags_alike_but_for_case_as_one() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    written(
        &mut connection,
        tagged(&space_id, &["Ops"]),
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        tagged(&space_id, &["ops"]),
        "2026-07-02T00:00:00.000Z",
    );

    let facets = fetch(&mut connection, &in_space(&space_id)).unwrap().1;

    let ops: Vec<_> = facets
        .tags
        .iter()
        .filter(|tag| tag.value.eq_ignore_ascii_case("ops"))
        .map(|tag| tag.count)
        .collect();
    assert_eq!(ops, [2]);
}

/// The path the index replaced, end to end: what SQL keeps, then the view built on it.
#[test]
fn a_search_reads_through_the_store_and_the_view() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    written(
        &mut connection,
        NoteDraft {
            content: "psql -h db".into(),
            ..titled(&space_id, "connect")
        },
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        titled(&space_id, "other"),
        "2026-07-02T00:00:00.000Z",
    );
    let request = NotesQuery {
        search: "PSQL".to_string(),
        ..in_space(&space_id)
    };

    let view = query(&mut connection, &request).unwrap();

    assert_eq!(view.matched, 1);
    let card = view.cards().next().unwrap();
    assert_eq!(card.title, "connect");
    assert_eq!(card.hit.as_ref().unwrap().excerpt, "psql -h db");
}

#[test]
fn the_criteria_combine_rather_than_replace_each_other() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let both = NoteDraft {
        title: "both".into(),
        tags: vec!["ops".into()],
        ..written_in(&space_id, Language::Sql)
    };
    written(&mut connection, both, "2026-07-01T00:00:00.000Z");
    written(
        &mut connection,
        NoteDraft {
            title: "tag only".into(),
            ..tagged(&space_id, &["ops"])
        },
        "2026-07-02T00:00:00.000Z",
    );
    written(
        &mut connection,
        NoteDraft {
            title: "sql only".into(),
            ..written_in(&space_id, Language::Sql)
        },
        "2026-07-03T00:00:00.000Z",
    );
    let request = NotesQuery {
        tags: vec!["ops".to_string()],
        languages: vec![Language::Sql],
        ..in_space(&space_id)
    };

    assert_eq!(fetched(&mut connection, &request), ["both"]);
}

/// Counted from the selection, a chip would read 0 the moment another one is pressed.
#[test]
fn facets_are_the_space_s_whatever_the_selection_or_the_search() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    written(
        &mut connection,
        tagged(&space_id, &["ops"]),
        "2026-07-01T00:00:00.000Z",
    );
    written(
        &mut connection,
        written_in(&space_id, Language::Sql),
        "2026-07-02T00:00:00.000Z",
    );
    let narrowed = NotesQuery {
        tags: vec!["ops".to_string()],
        search: "nothing matches this".to_string(),
        priorities: vec![Priority::Urgent],
        ..in_space(&space_id)
    };

    let plain = fetch(&mut connection, &in_space(&space_id)).unwrap().1;
    let selected = fetch(&mut connection, &narrowed).unwrap().1;

    assert_eq!(selected.tags, plain.tags);
    assert_eq!(selected.languages, plain.languages);
    assert_eq!(selected.kinds, plain.kinds);
}

/// A list sends previews; the editor reads the body whole, by id.
#[test]
fn a_list_sends_the_head_of_a_long_body_and_opening_reads_all_of_it() {
    let mut connection = open_in_memory().unwrap();
    let space_id = space(&mut connection, "Work");
    let body: String = (1..=PREVIEW_LINES + 3)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let long = NoteDraft {
        content: body.clone(),
        ..titled(&space_id, "long")
    };
    let id = written(&mut connection, long, "2026-07-01T00:00:00.000Z");
    let request = NotesQuery {
        search: format!("line {}", PREVIEW_LINES + 3),
        ..in_space(&space_id)
    };

    let view = query(&mut connection, &request).unwrap();

    let card = view.cards().next().unwrap();
    let shown = view.display(card);
    assert!(shown.truncated);
    assert_eq!(shown.content.lines().count(), PREVIEW_LINES);
    assert_eq!(
        shown.search_hit.as_ref().unwrap().excerpt,
        format!("line {}", PREVIEW_LINES + 3)
    );
    assert_eq!(get(&mut connection, &id).unwrap().content, body);
}
