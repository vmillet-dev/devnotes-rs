use super::*;

// Read with the board's, to be rewritten with it.
use common::snippet as draft;
use engine::folders::model::Lineage;
use engine::folders::store::{file_many, restore_filings};
use engine::notes::kind::NoteKind;
use engine::notes::language::Language;
use engine::notes::priority::Priority;

use engine::folders::board::{self, BoardFrame, BoardPoint, BoardQuery, BoardView, PreviewLines};
use engine::folders::store::board as geometry;
use engine::notes::store::fetch;
use engine::notes::view::{Grouping, NoteFilter, NoteOrder, NotesQuery};

pub(super) fn request(space_id: &str) -> BoardQuery {
    BoardQuery {
        space_id: space_id.to_string(),
        root_id: None,
        search: String::new(),
        filter: NoteFilter::All,
        tags: Vec::new(),
        languages: Vec::new(),
        kinds: Vec::new(),
        priorities: Vec::new(),
        now: t1(),
        tz_offset_minutes: 0,
        preview_lines: PreviewLines::default(),
    }
}

/// What `board_view` does, minus the decoration passes that need a connection.
pub(super) fn view(connection: &mut Library, query: &BoardQuery) -> BoardView {
    let folders = list(connection, Some(&query.space_id)).unwrap();
    let (notes, facets) = fetch(
        connection,
        &NotesQuery {
            space_id: Some(query.space_id.clone()),
            folder_id: None,
            search: String::new(),
            filter: NoteFilter::All,
            tags: Vec::new(),
            languages: Vec::new(),
            kinds: Vec::new(),
            priorities: Vec::new(),
            order: NoteOrder::default(),
            grouping: Grouping::default(),
            ranked: false,
            now: query.now,
            tz_offset_minutes: 0,
            pinned_first: true,
        },
    )
    .unwrap();

    let lineage = Lineage::of(&folders);
    let root = query.root_id.as_deref();
    let zones: Vec<(String, bool)> = lineage
        .children(root)
        .iter()
        .map(|id| (id.clone(), !lineage.children(Some(id)).is_empty()))
        .collect();
    let (frames, positions) = geometry::geometry(
        connection,
        &query.space_id,
        &zones,
        &board::Occupancy::on(&notes, &lineage, root),
        CARD,
    )
    .unwrap();

    board::build(notes, &folders, &frames, &positions, &facets, query)
}

pub(super) fn titled(connection: &mut Library, space_id: &str, title: &str) -> Note {
    create_note(
        connection,
        NoteDraft {
            title: title.to_string(),
            ..draft(space_id)
        },
        t0(),
    )
    .unwrap()
}

#[test]
fn a_board_draws_every_folder_as_a_zone_holding_its_notes() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    // Distinct instants: `list` orders by `(created_at, id)`, so two folders made
    // in the same millisecond fall back to their UUIDs — stable across launches, which
    // is what the board needs, but not something a test can name.
    let migrations = create(&mut connection, &sql, None, "Migrations", t0()).unwrap();
    create(&mut connection, &sql, None, "Perf", t1()).unwrap();
    let filed = note_in(&mut connection, &sql);
    note_in(&mut connection, &sql);
    file_many(
        &mut connection,
        std::slice::from_ref(&filed.id),
        Some(&migrations.id),
        CARD,
    )
    .unwrap();

    let board = view(&mut connection, &request(&sql));

    assert_eq!(board.zones.len(), 2);
    assert_eq!(board.zones[0].folder.name, "Migrations");
    assert_eq!(board.zones[0].notes.len(), 1);
    assert!(board.zones[1].notes.is_empty());
    assert_eq!(board.loose.len(), 1);
}

/// A board is a list like the canvas: filed or loose, a card carries a preview.
#[test]
fn a_board_card_carries_the_head_of_a_long_body() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    // A snippet: a Note's preview is its words, not its lines.
    let long = || NoteDraft {
        language: Language::Sh,
        content: "1\n2\n3\n4\n5\n6\n7".to_string(),
        ..draft(&sql)
    };
    let filed = create_note(&mut connection, long(), t0()).unwrap();
    create_note(&mut connection, long(), t0()).unwrap();
    file_many(
        &mut connection,
        std::slice::from_ref(&filed.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    let mut board = view(&mut connection, &request(&sql));

    assert_eq!(board.notes_mut().count(), 2);
    assert!(
        board
            .notes_mut()
            .all(|note| note.truncated && note.content == "1\n2\n3\n4\n5")
    );
}

/// A filed card flows inside its zone; only a loose one carries a place of its own.
#[test]
fn a_filed_card_has_no_position_and_a_loose_one_does() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let filed = note_in(&mut connection, &sql);
    note_in(&mut connection, &sql);
    file_many(
        &mut connection,
        std::slice::from_ref(&filed.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    let board = view(&mut connection, &request(&sql));

    assert!(board.zones[0].notes[0].position.is_none());
    assert!(board.loose[0].position.is_some());
}

/// The board would look shuffled at every launch otherwise.
#[test]
fn the_first_layout_is_written_down_and_read_back_unchanged() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    create(&mut connection, &sql, None, "Migrations", t0()).unwrap();
    create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    note_in(&mut connection, &sql);

    let first = view(&mut connection, &request(&sql));
    let second = view(&mut connection, &request(&sql));

    assert_eq!(
        first
            .zones
            .iter()
            .map(|zone| zone.frame)
            .collect::<Vec<_>>(),
        second
            .zones
            .iter()
            .map(|zone| zone.frame)
            .collect::<Vec<_>>(),
    );
    assert_eq!(first.loose[0].position, second.loose[0].position);
}

/// A frame is computed once: the gesture that files a card into a full zone is the one
/// that makes room, or the card flows out of sight.
#[test]
fn filing_a_card_into_a_full_zone_makes_room_for_it() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let filled: Vec<String> = ["a", "b"]
        .iter()
        .map(|title| titled(&mut connection, &sql, title).id)
        .collect();
    file_many(&mut connection, &filled, Some(&perf.id), CARD).unwrap();
    let before = view(&mut connection, &request(&sql)).zones[0].frame;

    let extra = titled(&mut connection, &sql, "c");
    file_many(
        &mut connection,
        std::slice::from_ref(&extra.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    let after = view(&mut connection, &request(&sql)).zones[0].frame;
    assert!(
        after.height > before.height,
        "the zone stayed {}px tall for three cards",
        before.height
    );
    assert_eq!(after.width, before.width, "the width must not move");
}

/// A zone slightly narrower than nominal still flows two across, so the next card filed
/// in needs at most one more row.
#[test]
fn filing_into_a_zone_shaved_narrower_than_nominal_adds_one_row_and_not_two() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    view(&mut connection, &request(&sql));

    let shaved = BoardFrame {
        x: 0,
        y: 40,
        width: board::default_zone_width() - 14,
        height: board::zone_height(2, 2, false, CARD),
    };
    connection
        .transaction(|connection, _vault| geometry::set_frame(connection, &perf.id, shaved))
        .unwrap();

    let notes: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|title| titled(&mut connection, &sql, title).id)
        .collect();
    file_many(&mut connection, &notes, Some(&perf.id), CARD).unwrap();

    let after = view(&mut connection, &request(&sql)).zones[0].frame;
    assert_eq!(after.width, shaved.width, "the width must not move");
    assert_eq!(
        after.height,
        board::zone_height(3, 2, false, CARD),
        "three cards two across are two rows, not three"
    );
}

/// Grow only: shrinking would move the board under the pointer every time a card
/// is taken out, and a zone somebody stretched is a zone they chose the size of.
#[test]
fn a_zone_made_bigger_by_hand_keeps_its_size() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    view(&mut connection, &request(&sql));

    let stretched = BoardFrame {
        x: 40,
        y: 40,
        width: 600,
        height: 900,
    };
    connection
        .transaction(|connection, _vault| geometry::set_frame(connection, &perf.id, stretched))
        .unwrap();

    let note = titled(&mut connection, &sql, "a");
    file_many(
        &mut connection,
        std::slice::from_ref(&note.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    assert_eq!(
        view(&mut connection, &request(&sql)).zones[0].frame,
        stretched
    );
}

/// Taking a card out leaves the room it needed: the board must not move on its own.
#[test]
fn unfiling_a_card_does_not_close_the_zone_again() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let notes: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|title| titled(&mut connection, &sql, title).id)
        .collect();
    file_many(&mut connection, &notes, Some(&perf.id), CARD).unwrap();
    let grown = view(&mut connection, &request(&sql)).zones[0].frame;

    file_many(&mut connection, &notes[..1], None, CARD).unwrap();

    assert_eq!(view(&mut connection, &request(&sql)).zones[0].frame, grown);
}

/// Undoing puts notes back into a zone that may no longer be tall enough for them.
#[test]
fn undoing_a_filing_makes_room_for_what_comes_back() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let notes: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|title| titled(&mut connection, &sql, title).id)
        .collect();
    file_many(&mut connection, &notes, Some(&perf.id), CARD).unwrap();
    let grown = view(&mut connection, &request(&sql)).zones[0].frame;

    // Squashed back down behind the zone's back, as a resize would.
    connection
        .transaction(|connection, _vault| {
            geometry::set_frame(
                connection,
                &perf.id,
                BoardFrame {
                    height: 212,
                    ..grown
                },
            )
        })
        .unwrap();
    let left = file_many(&mut connection, &notes[..1], None, CARD).unwrap();
    restore_filings(&mut connection, &left, CARD).unwrap();

    assert_eq!(
        view(&mut connection, &request(&sql)).zones[0].frame.height,
        grown.height
    );
}

#[test]
fn a_stored_frame_survives_the_next_read() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    view(&mut connection, &request(&sql));

    let moved = BoardFrame {
        x: 700,
        y: 500,
        width: 300,
        height: 200,
    };
    connection
        .transaction(|connection, _vault| geometry::set_frame(connection, &perf.id, moved))
        .unwrap();

    assert_eq!(view(&mut connection, &request(&sql)).zones[0].frame, moved);
}

#[test]
fn a_folder_added_later_lands_beside_the_others_rather_than_on_top() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    create(&mut connection, &sql, None, "Migrations", t0()).unwrap();
    let first = view(&mut connection, &request(&sql)).zones[0].frame;

    create(&mut connection, &sql, None, "Perf", t1()).unwrap();
    let board = view(&mut connection, &request(&sql));

    assert_eq!(board.zones[0].frame, first);
    assert_ne!(board.zones[1].frame, first);
}

/// Dimmed, never dropped: reflowing the survivors throws away the only thing the board
/// has that the date view does not.
#[test]
fn a_search_dims_what_it_does_not_match_and_removes_nothing() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let wanted = titled(&mut connection, &sql, "Index sur orders");
    titled(&mut connection, &sql, "Dump nocturne");
    file_many(
        &mut connection,
        std::slice::from_ref(&wanted.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    let board = view(
        &mut connection,
        &BoardQuery {
            search: "orders".to_string(),
            ..request(&sql)
        },
    );

    assert_eq!(board.zones[0].notes.len(), 1);
    assert_eq!(board.loose.len(), 1);
    assert!(board.zones[0].notes[0].matches);
    assert!(!board.loose[0].matches);
    assert_eq!(board.matched, 1);
    assert!(board.is_filtering);
}

/// Accents fold both ways here too: it is `notes::view`'s own matcher, not a second one.
#[test]
fn the_board_search_folds_accents_like_the_canvas_does() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    titled(&mut connection, &sql, "Étape suivante");

    let board = view(
        &mut connection,
        &BoardQuery {
            search: "etape".to_string(),
            ..request(&sql)
        },
    );

    assert!(board.loose[0].matches);
}

#[test]
fn a_quick_filter_dims_rather_than_narrows_too() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    create_note(
        &mut connection,
        NoteDraft {
            pinned: true,
            ..draft(&sql)
        },
        t0(),
    )
    .unwrap();
    create_note(&mut connection, draft(&sql), t0()).unwrap();

    let board = view(
        &mut connection,
        &BoardQuery {
            filter: NoteFilter::Pinned,
            ..request(&sql)
        },
    );

    assert_eq!(board.loose.len(), 2);
    assert_eq!(board.matched, 1);
}

#[test]
fn a_priority_dims_rather_than_narrows_too() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    create_note(&mut connection, draft(&sql), t0()).unwrap();
    create_note(
        &mut connection,
        NoteDraft {
            priority: Priority::High,
            ..draft(&sql)
        },
        t0(),
    )
    .unwrap();

    let board = view(
        &mut connection,
        &BoardQuery {
            priorities: vec![Priority::High],
            ..request(&sql)
        },
    );

    assert_eq!(board.loose.len(), 2);
    assert_eq!(board.matched, 1);
}

#[test]
fn a_kind_dims_rather_than_narrows_too() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    create_note(&mut connection, draft(&sql), t0()).unwrap();
    create_note(
        &mut connection,
        NoteDraft {
            kind: NoteKind::Note,
            ..draft(&sql)
        },
        t0(),
    )
    .unwrap();

    let board = view(
        &mut connection,
        &BoardQuery {
            kinds: vec![NoteKind::Note],
            ..request(&sql)
        },
    );

    assert_eq!(board.loose.len(), 2);
    assert_eq!(board.matched, 1);
    assert!(board.is_filtering);
}

/// The two views answer the same question, and must not answer it differently. Tags
/// are compared as the column compares them — ASCII case only, `#` stripped — and a
/// tag that normalises to nothing asks for nothing.
#[test]
fn the_board_and_the_date_view_agree_on_what_matches() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    for (title, tags) in [
        ("accented", vec!["étape"]),
        ("capital", vec!["Étape"]),
        ("urgent", vec!["URGENT"]),
        ("plain", Vec::new()),
    ] {
        create_note(
            &mut connection,
            NoteDraft {
                title: title.to_string(),
                tags: tags.into_iter().map(ToString::to_string).collect(),
                ..draft(&sql)
            },
            t0(),
        )
        .unwrap();
    }

    for asked in [vec!["étape"], vec!["#urgent"], vec![" # "], Vec::new()] {
        let tags: Vec<String> = asked.iter().map(ToString::to_string).collect();

        let query = NotesQuery {
            space_id: Some(sql.clone()),
            folder_id: None,
            search: String::new(),
            filter: NoteFilter::All,
            tags: tags.clone(),
            languages: Vec::new(),
            kinds: Vec::new(),
            priorities: Vec::new(),
            order: NoteOrder::default(),
            grouping: Grouping::default(),
            ranked: false,
            now: t1(),
            tz_offset_minutes: 0,
            pinned_first: true,
        };
        let (notes, facets) = fetch(&mut connection, &query).unwrap();
        let dated = engine::notes::view::build(notes, facets, &query);
        let mut on_the_date_view: Vec<String> = dated
            .sections
            .iter()
            .flat_map(|section| section.cards.iter().map(|card| card.title.clone()))
            .collect();

        let board = view(
            &mut connection,
            &BoardQuery {
                tags,
                ..request(&sql)
            },
        );
        let mut lit_on_the_board: Vec<String> = board
            .loose
            .iter()
            .filter(|entry| entry.matches)
            .map(|entry| entry.note.title.clone())
            .collect();

        on_the_date_view.sort();
        lit_on_the_board.sort();
        assert_eq!(on_the_date_view, lit_on_the_board, "asked for {asked:?}");
        assert_eq!(
            dated.is_filtering, board.is_filtering,
            "asked for {asked:?}"
        );
    }
}

/// Filing a card into a zone drops the place it had on the background.
#[test]
fn filing_a_loose_note_forgets_where_it_sat() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let note = note_in(&mut connection, &sql);
    view(&mut connection, &request(&sql));

    let placed = connection
        .transaction(|connection, _vault| geometry::positions(connection, &sql))
        .unwrap();
    assert!(placed.contains_key(&note.id));

    file_many(
        &mut connection,
        std::slice::from_ref(&note.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    let after = connection
        .transaction(|connection, _vault| geometry::positions(connection, &sql))
        .unwrap();
    assert!(!after.contains_key(&note.id));
}

#[test]
fn a_stored_position_is_what_a_later_read_hands_back() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let note = note_in(&mut connection, &sql);
    view(&mut connection, &request(&sql));

    let chosen = BoardPoint { x: 640, y: 480 };
    connection
        .transaction(|connection, _vault| geometry::set_position(connection, &note.id, chosen))
        .unwrap();

    assert_eq!(
        view(&mut connection, &request(&sql)).loose[0].position,
        Some(chosen)
    );
}

/// A new note is the most recently updated, so it comes first in the list: it must not
/// be handed seat zero, where another card already sits.
#[test]
fn a_note_created_later_is_placed_beside_the_cards_rather_than_on_one() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    titled(&mut connection, &sql, "Dump nocturne");
    let already_there = view(&mut connection, &request(&sql)).loose[0].position;

    create_note(
        &mut connection,
        NoteDraft {
            title: "Collé du presse-papiers".to_string(),
            ..draft(&sql)
        },
        t1(),
    )
    .unwrap();

    let board = view(&mut connection, &request(&sql));
    let places: Vec<_> = board.loose.iter().map(|entry| entry.position).collect();

    assert_eq!(places.len(), 2);
    assert!(
        places.contains(&already_there),
        "the card already there did not move"
    );
    assert_ne!(places[0], places[1], "two cards were written to one place");
}

/// Every unplaced card in the same pass, not just the first one.
#[test]
fn a_first_read_of_several_loose_notes_gives_each_its_own_place() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    for title in ["Un", "Deux", "Trois", "Quatre", "Cinq"] {
        titled(&mut connection, &sql, title);
    }

    let board = view(&mut connection, &request(&sql));
    let mut places: Vec<_> = board
        .loose
        .iter()
        .map(|entry| entry.position.expect("a loose card is always placed"))
        .map(|at| (at.x, at.y))
        .collect();
    places.sort_unstable();
    places.dedup();

    assert_eq!(places.len(), 5);
}

#[test]
fn the_surface_grows_to_hold_whatever_is_furthest_out() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let note = note_in(&mut connection, &sql);
    view(&mut connection, &request(&sql));

    connection
        .transaction(|connection, _vault| {
            geometry::set_position(connection, &note.id, BoardPoint { x: 3000, y: 2000 })
        })
        .unwrap();

    let board = view(&mut connection, &request(&sql));
    assert!(board.width > 3000);
    assert!(board.height > 2000);
}

/// A board of one space says nothing about the next one.
#[test]
fn a_board_never_reaches_into_another_space() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let veille = space(&mut connection, "Veille");
    create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    create(&mut connection, &veille, None, "Liens", t0()).unwrap();
    note_in(&mut connection, &veille);

    let board = view(&mut connection, &request(&sql));

    assert_eq!(board.zones.len(), 1);
    assert!(board.loose.is_empty());
}
