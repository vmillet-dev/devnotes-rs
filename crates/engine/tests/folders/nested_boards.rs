use super::board::{request, titled, view};
use super::*;

use engine::folders::board::{BoardFrame, BoardPoint, CardPlacement, ZonePlacement};
use engine::folders::model::Folder;
use engine::folders::store::board as geometry;
use engine::folders::store::file_many;

/// `SQL › Perf › Index` and `SQL › Migrations`, and `Angular` beside them.
struct Tree {
    space: String,
    sql: Folder,
    perf: Folder,
    index: Folder,
    angular: Folder,
}

fn tree(connection: &mut Library) -> Tree {
    // A millisecond apart: folders made in one instant would come back in the order of
    // their ids.
    let after = |ms: i64| t0() + chrono::TimeDelta::milliseconds(ms);
    let space = space(connection, "Découverte");
    let sql = create(connection, &space, None, "SQL", after(0)).unwrap();
    let perf = create(connection, &space, Some(&sql.id), "Perf", after(1)).unwrap();
    let index = create(connection, &space, Some(&perf.id), "Index", after(2)).unwrap();
    create(connection, &space, Some(&sql.id), "Migrations", after(3)).unwrap();
    let angular = create(connection, &space, None, "Angular", after(4)).unwrap();
    Tree {
        space,
        sql,
        perf,
        index,
        angular,
    }
}

fn filed(connection: &mut Library, tree: &Tree, title: &str, folder: &Folder) -> Note {
    let note = titled(connection, &tree.space, title);
    file_many(
        connection,
        std::slice::from_ref(&note.id),
        Some(&folder.id),
        CARD,
    )
    .unwrap();
    note
}

fn frame_of(connection: &mut Library, id: &str) -> Option<BoardFrame> {
    connection
        .transaction(|connection, _vault| geometry::frame_of(connection, id))
        .unwrap()
}

/// The space's board shows its top folders; each gathers its whole sub-tree.
#[test]
fn a_zone_gathers_the_notes_of_everything_under_it() {
    let mut connection = open_in_memory().unwrap();
    let tree = tree(&mut connection);
    filed(&mut connection, &tree, "Requête", &tree.sql);
    filed(&mut connection, &tree, "EXPLAIN", &tree.perf);
    filed(&mut connection, &tree, "Index partiel", &tree.index);
    titled(&mut connection, &tree.space, "Loose");

    let board = view(&mut connection, &request(&tree.space));

    let zones: Vec<&str> = board
        .zones
        .iter()
        .map(|zone| zone.folder.name.as_str())
        .collect();
    assert_eq!(zones, ["SQL", "Angular"]);
    assert_eq!(board.zones[0].notes.len(), 3);
    let children: Vec<(&str, u32)> = board.zones[0]
        .children
        .iter()
        .map(|child| (child.name.as_str(), child.count))
        .collect();
    assert_eq!(children, [("Migrations", 0), ("Perf", 2)]);
    assert!(board.zones[1].children.is_empty());
    assert_eq!(board.loose.len(), 1);
}

/// A folder's board: its sub-folders as zones, what is filed in it free on its ground, and
/// nothing from outside it.
#[test]
fn a_folders_board_draws_its_sub_folders_and_its_own_notes_free() {
    let mut connection = open_in_memory().unwrap();
    let tree = tree(&mut connection);
    let own = filed(&mut connection, &tree, "Requête", &tree.sql);
    filed(&mut connection, &tree, "Index partiel", &tree.index);
    filed(&mut connection, &tree, "Composant", &tree.angular);
    titled(&mut connection, &tree.space, "Loose");
    let mut inside = request(&tree.space);
    inside.root_id = Some(tree.sql.id.clone());

    let board = view(&mut connection, &inside);

    let zones: Vec<(&str, usize)> = board
        .zones
        .iter()
        .map(|zone| (zone.folder.name.as_str(), zone.notes.len()))
        .collect();
    assert_eq!(zones, [("Perf", 1), ("Migrations", 0)]);
    assert_eq!(board.loose.len(), 1);
    assert_eq!(board.loose[0].note.id, own.id);
    assert!(board.loose[0].position.is_some());
    assert_eq!(board.matched, 2);
}

/// A row of chips under the title is height the cards must not pay for.
#[test]
fn a_zone_with_sub_folders_is_taller_by_their_row() {
    let mut connection = open_in_memory().unwrap();
    let tree = tree(&mut connection);

    let board = view(&mut connection, &request(&tree.space));

    assert_eq!(
        board.zones[0].frame.height - board.zones[1].frame.height,
        engine::folders::board::ZONE_SUBFOLDERS
    );
}

/// A card's place is on its own folder's board: saved from another board, it is refused.
#[test]
fn a_place_is_kept_only_on_the_board_of_the_cards_own_folder() {
    let mut connection = open_in_memory().unwrap();
    let tree = tree(&mut connection);
    let own = filed(&mut connection, &tree, "Requête", &tree.sql);
    let deeper = filed(&mut connection, &tree, "EXPLAIN", &tree.perf);
    let place = BoardPoint { x: 640, y: 480 };
    let cards = [own.id.clone(), deeper.id.clone()].map(|note_id| CardPlacement {
        note_id,
        position: place,
    });

    geometry::save_layout(&mut connection, Some(&tree.sql.id), &[], &cards).unwrap();

    let placed = connection
        .transaction(|connection, _vault| geometry::positions(connection, &tree.space))
        .unwrap();
    assert_eq!(placed.get(&own.id), Some(&place));
    assert!(!placed.contains_key(&deeper.id));
}

#[test]
fn a_folders_board_is_tidied_on_its_own() {
    let mut connection = open_in_memory().unwrap();
    let tree = tree(&mut connection);
    let frame = BoardFrame {
        x: 2000,
        y: 2000,
        width: 600,
        height: 400,
    };
    geometry::save_layout(
        &mut connection,
        None,
        &[ZonePlacement {
            folder_id: tree.angular.id.clone(),
            frame,
        }],
        &[],
    )
    .unwrap();

    geometry::arrange(
        &mut connection,
        &tree.space,
        Some(&tree.sql.id),
        engine::folders::board::BoardScope::Everything,
        CARD,
    )
    .unwrap();

    assert_eq!(frame_of(&mut connection, &tree.angular.id), Some(frame));
    assert!(frame_of(&mut connection, &tree.perf.id).is_some());
}
