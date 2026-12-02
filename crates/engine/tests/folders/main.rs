//! A space's folders on a temporary library: what the store keeps, moves, files and hands back.

use engine::db::{Library, open_in_memory};
use engine::folders::board::{BoardFrame, default_zone_width};
use engine::folders::store::{create, list};
use engine::notes::model::{Note, NoteDraft};
use engine::notes::store::{create as create_note, get};

#[path = "../common/mod.rs"]
mod common;
use common::{snippet, space, t0, t1};

mod nesting;
mod store;

// The board's own tests, rewritten in a lot of their own.
mod board;
mod gesture;
mod nested_boards;

/// The height of a card on these boards.
const CARD: i32 = 140;

fn note_in(connection: &mut Library, space_id: &str) -> Note {
    create_note(connection, snippet(space_id), t0()).unwrap()
}

fn filed(connection: &mut Library, space_id: &str, folder_id: &str) -> String {
    let draft = NoteDraft {
        folder_id: Some(folder_id.to_string()),
        ..snippet(space_id)
    };
    create_note(connection, draft, t0()).unwrap().id
}

fn folder(connection: &mut Library, space_id: &str, parent_id: Option<&str>, name: &str) -> String {
    create(connection, space_id, parent_id, name, t0())
        .unwrap()
        .id
}

fn names(connection: &mut Library, space_id: &str) -> Vec<String> {
    let folders = list(connection, Some(space_id)).unwrap();
    folders.into_iter().map(|folder| folder.name).collect()
}

fn parent_of(connection: &mut Library, folder_id: &str) -> Option<String> {
    let folders = list(connection, None).unwrap();
    let found = folders.into_iter().find(|folder| folder.id == folder_id);
    found.unwrap().parent_id
}

/// A live note's space and folder.
fn place_of(connection: &mut Library, note_id: &str) -> (String, Option<String>) {
    let note = get(connection, note_id).unwrap();
    (note.space_id, note.folder_id)
}

/// A zone at the default width, too short for any card.
fn flat_frame() -> BoardFrame {
    BoardFrame {
        x: 0,
        y: 0,
        width: default_zone_width(),
        height: 10,
    }
}
