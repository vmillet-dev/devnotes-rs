use super::*;

use std::collections::HashMap;

use engine::error::StorageError;
use engine::folders::board::{
    BoardPoint, BoardScope, CARD_WIDTH, CardPlacement, MAX_SIDE, MIN_ZONE_HEIGHT, MIN_ZONE_WIDTH,
    Occupancy, ZoneContents, ZonePlacement, arrange_everything, arrange_loose, arrange_zones,
    columns_in, free_slot, loose_top, zone_height,
};
use engine::folders::store::board::{
    arrange, forget_positions, frame_of, frames, geometry, grow_to_fit, positions, save_layout,
    set_frame, set_position,
};
use engine::notes::store::trash::trash;

fn frame(x: i32, y: i32, width: i32, height: i32) -> BoardFrame {
    BoardFrame {
        x,
        y,
        width,
        height,
    }
}

fn point(x: i32, y: i32) -> BoardPoint {
    BoardPoint { x, y }
}

fn zone(folder_id: &str, frame: BoardFrame) -> ZonePlacement {
    ZonePlacement {
        folder_id: folder_id.to_string(),
        frame,
    }
}

fn card(note_id: &str, position: BoardPoint) -> CardPlacement {
    CardPlacement {
        note_id: note_id.to_string(),
        position,
    }
}

/// Work: Infra ─ Perf, and Docs beside it, a millisecond apart so the order is theirs.
struct Space {
    id: String,
    infra: String,
    perf: String,
    docs: String,
}

fn space_with_folders(connection: &mut Library) -> Space {
    let id = space(connection, "Work");
    let after = |ms: i64| t0() + chrono::TimeDelta::milliseconds(ms);
    let infra = create(connection, &id, None, "Infra", after(0)).unwrap().id;
    let perf = create(connection, &id, Some(&infra), "Perf", after(1))
        .unwrap()
        .id;
    let docs = create(connection, &id, None, "Docs", after(2)).unwrap().id;
    Space {
        id,
        infra,
        perf,
        docs,
    }
}

fn frame_now(connection: &mut Library, folder_id: &str) -> Option<BoardFrame> {
    frame_of(connection.db(), folder_id).unwrap()
}

fn places(connection: &mut Library, space_id: &str) -> HashMap<String, BoardPoint> {
    positions(connection.db(), space_id).unwrap()
}

#[test]
fn a_frame_is_stored_whole_and_a_folder_never_laid_out_has_none() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let home = space(&mut connection, "Home");
    let garden = folder(&mut connection, &home, None, "Garden");
    let laid = frame(40, 60, 600, 400);
    set_frame(connection.db(), &work.infra, laid).unwrap();
    set_frame(connection.db(), &garden, laid).unwrap();

    assert_eq!(frame_now(&mut connection, &work.infra), Some(laid));
    assert_eq!(frame_now(&mut connection, &work.docs), None);
    assert_eq!(frame_now(&mut connection, "missing"), None);
    let stored = frames(connection.db(), &work.id).unwrap();
    assert_eq!(stored, HashMap::from([(work.infra, laid)]));
}

/// Shrinking would move the board under the pointer; a zone made too small is reopened.
#[test]
fn a_zone_grows_to_fit_its_notes_at_its_own_width_and_never_shrinks() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let wide = default_zone_width() + CARD_WIDTH + 12;
    set_frame(connection.db(), &work.infra, frame(0, 0, wide, 10)).unwrap();
    set_frame(connection.db(), &work.perf, frame(0, 0, wide, 5_000)).unwrap();

    for folder_id in [&work.infra, &work.perf, &work.docs] {
        grow_to_fit(connection.db(), folder_id, (6, true), CARD).unwrap();
    }

    assert_eq!(columns_in(wide), 3);
    let needed = zone_height(6, 3, true, CARD);
    assert_eq!(
        frame_now(&mut connection, &work.infra).unwrap().height,
        needed
    );
    assert_eq!(
        frame_now(&mut connection, &work.perf).unwrap().height,
        5_000
    );
    assert_eq!(frame_now(&mut connection, &work.docs), None);
}

#[test]
fn a_card_s_place_is_stored_replaced_and_forgotten_note_by_note() {
    let mut connection = open_in_memory().unwrap();
    let work = space(&mut connection, "Work");
    let home = space(&mut connection, "Home");
    let kept = note_in(&mut connection, &work).id;
    let forgotten = note_in(&mut connection, &work).id;
    let elsewhere = note_in(&mut connection, &home).id;
    for id in [&kept, &forgotten, &elsewhere] {
        set_position(connection.db(), id, point(1, 1)).unwrap();
    }

    set_position(connection.db(), &kept, point(40, 60)).unwrap();
    forget_positions(connection.db(), std::slice::from_ref(&forgotten)).unwrap();
    forget_positions(connection.db(), &[]).unwrap();

    assert_eq!(
        places(&mut connection, &work),
        HashMap::from([(kept, point(40, 60))])
    );
    assert_eq!(places(&mut connection, &home).len(), 1);
}

/// Clamped rather than refused: an error mid-gesture would leave the screen holding a frame
/// the library refused.
#[test]
fn a_gesture_saves_its_zones_and_its_cards_kept_on_the_board() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let loose = note_in(&mut connection, &work.id).id;

    save_layout(
        &mut connection,
        None,
        &[zone(&work.infra, frame(-5, 20, 10, 10))],
        &[card(&loose, point(-1, MAX_SIDE + 1))],
    )
    .unwrap();

    assert_eq!(
        frame_now(&mut connection, &work.infra),
        Some(frame(0, 20, MIN_ZONE_WIDTH, MIN_ZONE_HEIGHT))
    );
    assert_eq!(
        places(&mut connection, &work.id)[&loose],
        point(0, MAX_SIDE)
    );
}

/// One filed elsewhere between the drag and the save would get back the place filing dropped.
#[test]
fn a_gesture_places_only_the_cards_filed_in_the_root_of_its_board() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let loose = note_in(&mut connection, &work.id).id;
    let in_infra = filed(&mut connection, &work.id, &work.infra);
    let in_perf = filed(&mut connection, &work.id, &work.perf);
    let cards = [&loose, &in_infra, &in_perf].map(|id| card(id, point(40, 40)));

    save_layout(&mut connection, Some(&work.infra), &[], &cards).unwrap();

    let placed = places(&mut connection, &work.id);
    assert_eq!(placed.keys().collect::<Vec<_>>(), [&in_infra]);
}

/// A board half written is a board nobody arranged.
#[test]
fn a_gesture_naming_a_folder_gone_saves_nothing() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let zones = [
        zone(&work.infra, frame(40, 40, 600, 400)),
        zone("missing", frame(0, 0, 600, 400)),
    ];

    assert!(matches!(
        save_layout(&mut connection, None, &zones, &[]),
        Err(StorageError::FolderNotFound(id)) if id == "missing"
    ));
    assert_eq!(frame_now(&mut connection, &work.infra), None);
    assert!(save_layout(&mut connection, None, &[], &[]).is_ok());
}

/// A read that writes, once: the first drag must not land among cards that have no place. A
/// zone added later takes its slot in reading order, not the first zone's.
#[test]
fn reading_a_board_lays_out_what_never_was_keeps_what_was_and_writes_once() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let placed = note_in(&mut connection, &work.id).id;
    let first_new = note_in(&mut connection, &work.id).id;
    let second_new = note_in(&mut connection, &work.id).id;
    let infra = frame(2_000, 40, 600, 400);
    set_frame(connection.db(), &work.infra, infra).unwrap();
    set_position(connection.db(), &placed, point(16, 3_000)).unwrap();
    let zones = [(work.infra.clone(), true), (work.docs.clone(), false)];
    let occupancy = Occupancy {
        per_folder: HashMap::from([(work.docs.clone(), 3)]),
        loose: vec![placed.clone(), first_new.clone(), second_new.clone()],
    };

    let (laid, seats) = geometry(&mut connection, &work.id, &zones, &occupancy, CARD).unwrap();

    let arranged = arrange_zones(
        &[
            ZoneContents {
                notes: 0,
                nested: true,
            },
            ZoneContents {
                notes: 3,
                nested: false,
            },
        ],
        CARD,
    );
    let docs = arranged[1];
    assert_eq!(
        laid,
        HashMap::from([(work.infra.clone(), infra), (work.docs.clone(), docs)])
    );
    let standing = [infra, docs];
    let top = loose_top(&standing);
    let first = free_slot(top, &[point(16, 3_000)], &standing, CARD);
    let second = free_slot(top, &[point(16, 3_000), first], &standing, CARD);
    assert_ne!(first, second);
    assert_eq!(
        (seats[&placed], seats[&first_new], seats[&second_new]),
        (point(16, 3_000), first, second)
    );
    assert_eq!(frame_now(&mut connection, &work.docs), Some(docs));
    let again = geometry(&mut connection, &work.id, &zones, &occupancy, CARD).unwrap();
    assert_eq!(again, (laid, seats));
}

/// Another board's geometry must not take a seat on this one.
#[test]
fn a_board_answers_only_its_own_zones_and_its_own_free_cards() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let in_infra = filed(&mut connection, &work.id, &work.infra);
    set_frame(connection.db(), &work.perf, frame(40, 40, 600, 400)).unwrap();
    set_position(connection.db(), &in_infra, point(40, 40)).unwrap();
    let zones = [(work.infra.clone(), true), (work.docs.clone(), false)];
    let nothing = Occupancy::default();

    let (laid, seats) = geometry(&mut connection, &work.id, &zones, &nothing, CARD).unwrap();

    assert!(!laid.contains_key(&work.perf));
    assert!(seats.is_empty());
}

/// Zones in creation order sized to their whole sub-tree, the cards flowed under them; the
/// answer is what had a place, for the undo.
#[test]
fn tidying_everything_lays_the_zones_out_again_and_the_free_cards_under_them() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    filed(&mut connection, &work.id, &work.perf);
    // In the trash, they take no room in the zone they were in.
    for _ in 0..3 {
        let trashed = filed(&mut connection, &work.id, &work.docs);
        trash(&mut connection, &trashed, t1()).unwrap();
    }
    let loose = note_in(&mut connection, &work.id).id;
    let by_hand = frame(3_000, 3_000, 900, 900);
    set_frame(connection.db(), &work.infra, by_hand).unwrap();
    set_position(connection.db(), &loose, point(5_000, 5_000)).unwrap();

    let done = arrange(
        &mut connection,
        &work.id,
        None,
        BoardScope::Everything,
        CARD,
    )
    .unwrap();

    let expected = arrange_everything(
        &[
            (
                work.infra.clone(),
                ZoneContents {
                    notes: 1,
                    nested: true,
                },
            ),
            (work.docs.clone(), ZoneContents::default()),
        ],
        std::slice::from_ref(&loose),
        CARD,
    );
    assert_eq!(
        frame_now(&mut connection, &work.infra),
        Some(expected.zones[0].frame)
    );
    assert_eq!(
        frame_now(&mut connection, &work.docs),
        Some(expected.zones[1].frame)
    );
    assert_eq!(
        places(&mut connection, &work.id)[&loose],
        expected.cards[0].position
    );
    assert_eq!(done.moved, 2);
    assert_eq!(done.previous.zones, [zone(&work.infra, by_hand)]);
    assert_eq!(done.previous.cards, [card(&loose, point(5_000, 5_000))]);
}

/// A board already in order moves nothing, and opens no undo.
#[test]
fn a_board_tidied_twice_moves_nothing_the_second_time() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    note_in(&mut connection, &work.id);
    arrange(
        &mut connection,
        &work.id,
        None,
        BoardScope::Everything,
        CARD,
    )
    .unwrap();

    let again = arrange(
        &mut connection,
        &work.id,
        None,
        BoardScope::Everything,
        CARD,
    )
    .unwrap();

    assert_eq!(again.moved, 0);
}

/// The only manual work the board holds is a zone placed and sized by hand.
#[test]
fn tidying_the_free_cards_flows_them_under_the_zones_as_they_stand() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let by_hand = frame(40, 40, 600, 900);
    set_frame(connection.db(), &work.infra, by_hand).unwrap();
    let older = note_in(&mut connection, &work.id).id;
    let pinned = NoteDraft {
        pinned: true,
        ..snippet(&work.id)
    };
    let pinned = create_note(&mut connection, pinned, t0()).unwrap().id;

    let done = arrange(
        &mut connection,
        &work.id,
        None,
        BoardScope::LooseCards,
        CARD,
    )
    .unwrap();

    let seats = arrange_loose(2, loose_top(&[by_hand]), CARD);
    let placed = places(&mut connection, &work.id);
    assert_eq!((placed[&pinned], placed[&older]), (seats[0], seats[1]));
    assert_eq!(frame_now(&mut connection, &work.infra), Some(by_hand));
    assert!(done.previous.zones.is_empty());
    assert!(done.previous.cards.is_empty());
}

/// A folder's board is its sub-folders and what is filed in it: the space's zones stay put.
#[test]
fn a_folder_s_board_is_tidied_on_its_own() {
    let mut connection = open_in_memory().unwrap();
    let work = space_with_folders(&mut connection);
    let docs = frame(2_000, 2_000, 600, 400);
    set_frame(connection.db(), &work.docs, docs).unwrap();
    let in_infra = filed(&mut connection, &work.id, &work.infra);
    let loose = note_in(&mut connection, &work.id).id;

    let root = Some(work.infra.as_str());
    arrange(
        &mut connection,
        &work.id,
        root,
        BoardScope::Everything,
        CARD,
    )
    .unwrap();

    let expected = arrange_everything(
        &[(work.perf.clone(), ZoneContents::default())],
        std::slice::from_ref(&in_infra),
        CARD,
    );
    assert_eq!(
        frame_now(&mut connection, &work.perf),
        Some(expected.zones[0].frame)
    );
    assert_eq!(frame_now(&mut connection, &work.docs), Some(docs));
    assert_eq!(frame_now(&mut connection, &work.infra), None);
    let placed = places(&mut connection, &work.id);
    assert_eq!(placed[&in_infra], expected.cards[0].position);
    assert!(!placed.contains_key(&loose));
}
