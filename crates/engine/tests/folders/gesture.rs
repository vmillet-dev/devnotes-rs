use super::*;

// Read with the board's, to be rewritten with it.
use std::collections::HashMap;

use engine::error::StorageError;
use engine::folders::store::file_many;

use engine::folders::board::{
    BoardFrame, BoardPoint, CardPlacement, MIN_ZONE_HEIGHT, MIN_ZONE_WIDTH, ZonePlacement, clamp,
    clamp_point, zone_at,
};
use engine::folders::store::board as geometry;

fn frames(connection: &mut Library, space_id: &str) -> HashMap<String, BoardFrame> {
    connection
        .transaction(|connection, _vault| geometry::frames(connection, space_id))
        .unwrap()
}

fn positions(connection: &mut Library, space_id: &str) -> HashMap<String, BoardPoint> {
    connection
        .transaction(|connection, _vault| geometry::positions(connection, space_id))
        .unwrap()
}

/// Puts a zone and a card exactly where a drag would have left them.
fn place(connection: &mut Library, zones: &[ZonePlacement], cards: &[CardPlacement]) {
    geometry::save_layout(connection, None, zones, cards).unwrap();
}

fn zone_at_frame(folder_id: &str, frame: BoardFrame) -> ZonePlacement {
    ZonePlacement {
        folder_id: folder_id.to_string(),
        frame,
    }
}

fn card_at(note_id: &str, position: BoardPoint) -> CardPlacement {
    CardPlacement {
        note_id: note_id.to_string(),
        position,
    }
}

#[test]
fn a_moved_zone_and_a_moved_card_are_written_as_one_batch() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let note = note_in(&mut connection, &sql);

    let frame = BoardFrame {
        x: 600,
        y: 320,
        width: 520,
        height: 400,
    };
    let point = BoardPoint { x: 48, y: 720 };
    geometry::save_layout(
        &mut connection,
        None,
        &[ZonePlacement {
            folder_id: perf.id.clone(),
            frame,
        }],
        &[CardPlacement {
            note_id: note.id.clone(),
            position: point,
        }],
    )
    .unwrap();

    assert_eq!(frames(&mut connection, &sql).get(&perf.id), Some(&frame));
    assert_eq!(positions(&mut connection, &sql).get(&note.id), Some(&point));
}

/// A zone nothing can be dropped into is not a zone. Clamped rather than refused:
/// answering an error mid-gesture leaves the interface holding a frame nothing stored.
#[test]
fn a_zone_squashed_to_nothing_keeps_room_for_one_card() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();

    geometry::save_layout(
        &mut connection,
        None,
        &[ZonePlacement {
            folder_id: perf.id.clone(),
            frame: BoardFrame {
                x: -50,
                y: -50,
                width: 4,
                height: 4,
            },
        }],
        &[],
    )
    .unwrap();

    let stored = frames(&mut connection, &sql);
    let frame = stored.get(&perf.id).unwrap();
    assert_eq!(frame.x, 0);
    assert_eq!(frame.y, 0);
    assert_eq!(frame.width, MIN_ZONE_WIDTH);
    assert_eq!(frame.height, MIN_ZONE_HEIGHT);
}

/// A filed card flows inside its zone. Writing a position for one would put back the
/// row `file_many` had just dropped, and the table would stop meaning "this is loose".
#[test]
fn a_card_filed_since_the_drag_is_not_given_a_position_back() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let note = note_in(&mut connection, &sql);
    file_many(
        &mut connection,
        std::slice::from_ref(&note.id),
        Some(&perf.id),
        CARD,
    )
    .unwrap();

    geometry::save_layout(
        &mut connection,
        None,
        &[],
        &[CardPlacement {
            note_id: note.id.clone(),
            position: BoardPoint { x: 10, y: 10 },
        }],
    )
    .unwrap();

    assert!(!positions(&mut connection, &sql).contains_key(&note.id));
}

/// Every zone or none: half a board is a board nobody arranged.
#[test]
fn a_batch_naming_a_folder_that_is_gone_writes_nothing_at_all() {
    let mut connection = open_in_memory().unwrap();
    let sql = space(&mut connection, "SQL");
    let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
    let note = note_in(&mut connection, &sql);

    let refused = geometry::save_layout(
        &mut connection,
        None,
        &[
            ZonePlacement {
                folder_id: perf.id.clone(),
                frame: BoardFrame {
                    x: 600,
                    y: 320,
                    width: 520,
                    height: 400,
                },
            },
            ZonePlacement {
                folder_id: "gone".to_string(),
                frame: BoardFrame {
                    x: 0,
                    y: 0,
                    width: 520,
                    height: 400,
                },
            },
        ],
        &[CardPlacement {
            note_id: note.id.clone(),
            position: BoardPoint { x: 48, y: 720 },
        }],
    );

    assert!(matches!(refused, Err(StorageError::FolderNotFound(_))));
    assert!(frames(&mut connection, &sql).is_empty());
    assert!(positions(&mut connection, &sql).is_empty());
}

#[test]
fn an_empty_batch_is_not_an_error() {
    let mut connection = open_in_memory().unwrap();

    assert!(geometry::save_layout(&mut connection, None, &[], &[]).is_ok());
}

/// Membership comes from the drop, and from nothing else.
#[test]
fn a_point_names_the_zone_it_falls_in() {
    let zones = vec![
        (
            "a".to_string(),
            BoardFrame {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        ),
        (
            "b".to_string(),
            BoardFrame {
                x: 200,
                y: 0,
                width: 100,
                height: 100,
            },
        ),
    ];

    assert_eq!(
        zone_at(&zones, BoardPoint { x: 50, y: 50 }),
        Some("a".into())
    );
    assert_eq!(
        zone_at(&zones, BoardPoint { x: 250, y: 50 }),
        Some("b".into())
    );
}

/// The free background is a legitimate answer: dropping there unfiles the note.
#[test]
fn a_point_on_the_background_names_no_zone() {
    let zones = vec![(
        "a".to_string(),
        BoardFrame {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        },
    )];

    assert_eq!(zone_at(&zones, BoardPoint { x: 150, y: 50 }), None);
    // The far edges belong to the next zone along, not to this one.
    assert_eq!(zone_at(&zones, BoardPoint { x: 100, y: 50 }), None);
    assert_eq!(zone_at(&zones, BoardPoint { x: 0, y: 0 }), Some("a".into()));
}

/// Drawn later means drawn on top, so it is what a drop lands in.
#[test]
fn overlapping_zones_hand_the_drop_to_the_topmost() {
    let zones = vec![
        (
            "under".to_string(),
            BoardFrame {
                x: 0,
                y: 0,
                width: 200,
                height: 200,
            },
        ),
        (
            "over".to_string(),
            BoardFrame {
                x: 50,
                y: 50,
                width: 100,
                height: 100,
            },
        ),
    ];

    assert_eq!(
        zone_at(&zones, BoardPoint { x: 100, y: 100 }),
        Some("over".into())
    );
}

#[test]
fn a_runaway_drag_cannot_put_anything_off_the_board() {
    assert_eq!(clamp_point(BoardPoint { x: -40, y: -40 }).x, 0);
    assert_eq!(
        clamp(BoardFrame {
            x: 10,
            y: 10,
            width: 1_000_000,
            height: 10
        })
        .width,
        engine::folders::board::MAX_SIDE
    );
}

/// The one board gesture that cannot be walked back by dragging: it moves everything at
/// once and overwrites sizes chosen by hand.
mod tidy_up {
    use super::*;

    use engine::folders::board::{BoardScope, default_zone_height, default_zone_width};

    const DRAGGED: BoardFrame = BoardFrame {
        x: 900,
        y: 640,
        width: 900,
        height: 700,
    };

    #[test]
    fn a_zone_dragged_away_comes_back_to_its_seat() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        place(&mut connection, &[zone_at_frame(&perf.id, DRAGGED)], &[]);

        geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        let frame = *frames(&mut connection, &sql).get(&perf.id).unwrap();
        assert_eq!(frame.x, 16);
        assert_eq!(frame.y, 16);
        assert_eq!(frame.width, default_zone_width());
        assert_eq!(frame.height, default_zone_height(0, false, CARD));
    }

    /// The half that makes it a tidy-up: a zone too small for what it holds is reopened.
    #[test]
    fn a_zone_is_resized_to_what_it_actually_holds() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        let notes: Vec<String> = (0..5).map(|_| note_in(&mut connection, &sql).id).collect();
        file_many(&mut connection, &notes, Some(&perf.id), CARD).unwrap();

        geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        let frame = *frames(&mut connection, &sql).get(&perf.id).unwrap();
        assert_eq!(frame.height, default_zone_height(5, false, CARD));
    }

    #[test]
    fn the_loose_cards_flow_under_the_zones() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        let filed = note_in(&mut connection, &sql).id;
        file_many(&mut connection, &[filed], Some(&perf.id), CARD).unwrap();
        let loose = note_in(&mut connection, &sql).id;

        geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        let zone = *frames(&mut connection, &sql).get(&perf.id).unwrap();
        let at = *positions(&mut connection, &sql).get(&loose).unwrap();
        assert!(at.y > zone.y + zone.height);
    }

    /// What the undo reads. Restoring the answer has to put the board back exactly as
    /// it was, or the tidy-up is a one-way gesture.
    #[test]
    fn it_answers_the_layout_it_replaced() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        let note = note_in(&mut connection, &sql);
        let seat = BoardPoint { x: 96, y: 900 };
        place(
            &mut connection,
            &[zone_at_frame(&perf.id, DRAGGED)],
            &[card_at(&note.id, seat)],
        );

        let before = geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD)
            .unwrap()
            .previous;
        place(&mut connection, &before.zones, &before.cards);

        assert_eq!(frames(&mut connection, &sql).get(&perf.id), Some(&DRAGGED));
        assert_eq!(positions(&mut connection, &sql).get(&note.id), Some(&seat));
    }

    /// A folder the board has never drawn had no place to go back to, and inventing
    /// one on the undo would leave it somewhere nobody chose.
    #[test]
    fn a_zone_that_never_had_a_place_is_not_offered_back() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        note_in(&mut connection, &sql);

        let before =
            geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        assert!(before.previous.zones.is_empty());
        assert!(before.previous.cards.is_empty());
    }

    /// The half worth a single click: what goes to pieces is the cards outside the
    /// zones, and a zone somebody sized by hand is the only manual work the board holds.
    #[test]
    fn aligning_the_loose_cards_leaves_every_zone_exactly_where_it_was() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        let note = note_in(&mut connection, &sql);
        place(
            &mut connection,
            &[zone_at_frame(&perf.id, DRAGGED)],
            &[card_at(&note.id, BoardPoint { x: 640, y: 1200 })],
        );

        let done =
            geometry::arrange(&mut connection, &sql, None, BoardScope::LooseCards, CARD).unwrap();

        assert_eq!(frames(&mut connection, &sql).get(&perf.id), Some(&DRAGGED));
        assert!(done.previous.zones.is_empty());
        assert_eq!(done.moved, 1);
    }

    /// The cards flow under the zones **as they stand**, not under where a full
    /// reorganisation would have put them.
    #[test]
    fn the_aligned_cards_clear_the_zones_where_they_actually_are() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        let note = note_in(&mut connection, &sql);
        place(&mut connection, &[zone_at_frame(&perf.id, DRAGGED)], &[]);

        geometry::arrange(&mut connection, &sql, None, BoardScope::LooseCards, CARD).unwrap();

        let at = *positions(&mut connection, &sql).get(&note.id).unwrap();
        assert!(at.y > DRAGGED.y + DRAGGED.height);
    }

    /// What the undo bar reads. A board nobody disturbed must open no undo window,
    /// or the bar offers to put back an arrangement that never changed.
    #[test]
    fn a_board_already_in_order_reports_nothing_moved() {
        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        note_in(&mut connection, &sql);
        geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        let again =
            geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        assert_eq!(again.moved, 0);
    }

    #[test]
    fn a_trashed_note_takes_no_room_in_the_zone_it_was_in() {
        use engine::notes::store::trash::trash_many;

        let mut connection = open_in_memory().unwrap();
        let sql = space(&mut connection, "SQL");
        let perf = create(&mut connection, &sql, None, "Perf", t0()).unwrap();
        let notes: Vec<String> = (0..4).map(|_| note_in(&mut connection, &sql).id).collect();
        file_many(&mut connection, &notes, Some(&perf.id), CARD).unwrap();
        trash_many(&mut connection, &notes[..3], t1()).unwrap();

        geometry::arrange(&mut connection, &sql, None, BoardScope::Everything, CARD).unwrap();

        let frame = *frames(&mut connection, &sql).get(&perf.id).unwrap();
        assert_eq!(frame.height, default_zone_height(1, false, CARD));
    }
}
