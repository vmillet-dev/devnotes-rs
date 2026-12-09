pub mod board;
pub mod model;
pub mod store;

use chrono::Utc;

use crate::Engine;
use crate::count::saturating_u32 as count;
use crate::db::lock;
use crate::error::AppError;
use crate::index::Changed;
use crate::logged::listed;
use crate::notes::model::{HeldNotes, NotePlacement};
use crate::sensitive::Sensitive;

use board::{
    BoardArrangement, BoardQuery, BoardScope, BoardView, CardPlacement, Occupancy, PreviewLines,
    ZonePlacement,
};
use model::{Folder, FolderColour, FolderContents, FolderDraft, FolderMove, Lineage, NoteFiling};

/// The second way to look at a space, one level at a time: the root's sub-folders as zones,
/// each gathering what is under it, and what is filed in the root itself free beside them. It
/// reads the whole space and marks what matches rather than narrowing. A card names its folder
/// only when it comes from below its zone — a chip naming the zone it sits in is noise.
pub fn board_view(engine: &Engine, query: &BoardQuery) -> Result<BoardView, AppError> {
    let db = &engine.db;
    let mut connection = lock(db)?;

    let folders = store::list(&mut connection, Some(&query.space_id))?;
    let mut index = engine.index()?;
    index.ready(&mut connection)?;
    let (entries, facets) = index.select(&query.whole_space(), None);
    let notes: Vec<_> = entries.iter().map(|entry| entry.note.clone()).collect();
    let decorations = index.decorations();
    drop(index);

    let lineage = Lineage::of(&folders);
    let root = query.root_id.as_deref();
    let zones: Vec<(String, bool)> = lineage
        .children(root)
        .iter()
        .map(|id| (id.clone(), !lineage.children(Some(id)).is_empty()))
        .collect();
    let (frames, positions) = store::board::geometry(
        &mut connection,
        &query.space_id,
        &zones,
        &Occupancy::on(&notes, &lineage, root),
        query.preview_lines.card_height(),
    )?;

    drop(connection);

    let mut view = board::build(notes, &folders, &frames, &positions, &facets, query);
    decorations.apply(view.notes_mut());
    view.keep_chips_from_below();

    Ok(view)
}

/// Where the zones and the loose cards ended up, as one batch and one transaction: a gesture
/// cut short must not leave half a board. Filing is not here (see [`file_notes`]). This is
/// also the undo of [`arrange_board`], with the layout that one answered.
pub fn save_board_layout(
    engine: &Engine,
    root_id: Option<&String>,
    zones: &[ZonePlacement],
    cards: &[CardPlacement],
) -> Result<(), AppError> {
    let db = &engine.db;
    let mut connection = lock(db)?;

    store::board::save_layout(&mut connection, root_id.map(std::string::String::as_str), zones, cards)?;
    let board = root_id.map_or("the space", String::as_str);
    log::info!("board of {board} laid out: {} zones, {} cards", zones.len(), cards.len());
    Ok(())
}

/// `None` = every space, like [`crate::notes::view::NotesQuery::space_id`].
pub fn list_folders(engine: &Engine, space_id: Option<&String>) -> Result<Vec<Folder>, AppError> {
    let db = &engine.db;
    let mut connection = lock(db)?;

    Ok(store::list(&mut connection, space_id.map(std::string::String::as_str))?)
}

pub fn create_folder(engine: &Engine, draft: &FolderDraft) -> Result<Folder, AppError> {
    let folder = engine.write(|db| {
        let name = draft.validated_name()?;

        let mut connection = lock(db)?;

        let answer =
            store::create(&mut connection, &draft.space_id, draft.parent_id.as_deref(), &name, Utc::now())?;
        let changed = Changed { folders: true, ..Changed::default() };
        Ok((answer, changed))
    })?;
    let name = Sensitive(&folder.name);
    log::info!("created folder {} {name} in space {}", folder.id, folder.space_id);
    Ok(folder)
}

pub fn rename_folder(engine: &Engine, id: &str, name: &str) -> Result<Folder, AppError> {
    let folder = engine.write(|db| {
        let name = model::validated_name(name)?;

        let mut connection = lock(db)?;

        let answer = store::rename(&mut connection, id, &name)?;
        let changed = Changed { folders: true, ..Changed::default() };
        Ok((answer, changed))
    })?;
    log::info!("folder {id} renamed {}", Sensitive(&folder.name));
    Ok(folder)
}

pub fn recolour_folder(engine: &Engine, id: &str, colour: FolderColour) -> Result<Folder, AppError> {
    let folder = engine.write(|db| {
        let mut connection = lock(db)?;

        let answer = store::recolour(&mut connection, id, colour)?;
        let changed = Changed { folders: true, ..Changed::default() };
        Ok((answer, changed))
    })?;
    log::info!("folder {id} recoloured {colour}");
    Ok(folder)
}

/// Under a folder of `space_id`, `None` at its top, with everything it holds: into another
/// space its sub-tree and the notes filed in it go along. The answer is where it was: what
/// [`move_folder_back`] puts back.
pub fn move_folder(
    engine: &Engine,
    id: &str,
    (space_id, parent_id): (&str, Option<&String>),
) -> Result<FolderMove, AppError> {
    let was = engine.write(|db| {
        let mut connection = lock(db)?;

        let answer =
            store::move_to(&mut connection, id, (space_id, parent_id.map(std::string::String::as_str)))?;
        let changed = Changed { folders: true, ..Changed::notes(answer.notes.clone()) };
        Ok((answer, changed))
    })?;
    let parent = parent_id.map_or("the top", String::as_str);
    log::info!("folder {id} moved under {parent} of space {space_id}, {} notes with it", was.notes.len());
    Ok(was)
}

/// The undo of [`move_folder`]; `false` when its old parent is gone or no longer a place for it.
pub fn move_folder_back(engine: &Engine, was: &FolderMove) -> Result<bool, AppError> {
    let went = engine.write(|db| {
        let mut connection = lock(db)?;

        let went = store::move_back(&mut connection, was)?;
        let changed = Changed { folders: true, ..Changed::notes(went.clone().unwrap_or_default()) };
        Ok((went.is_some(), changed))
    })?;
    let back = if went { "moved back" } else { "left where it is, its place gone" };
    log::info!("folder {} {back}", was.folder_id);
    Ok(went)
}

/// What deleting the folder would keep or trash, counted under the lock: its live notes and its
/// sub-folders, all the way down.
pub fn count_folder_contents(engine: &Engine, id: &str) -> Result<FolderContents, AppError> {
    let db = &engine.db;
    let mut connection = lock(db)?;

    Ok(store::contents(&mut connection, id)?)
}

/// No refuge, unlike [`crate::spaces::delete_space`]: what it held goes to its parent, or loose
/// at the top of the space. With `HeldNotes::Trash` its sub-folders go with it and every note
/// under it goes to the trash, restored loose in the space. `lines` sizes the rows the parent's
/// zone grows by. Answers how many live notes it held.
pub fn delete_folder(
    engine: &Engine,
    id: &str,
    lines: PreviewLines,
    held: HeldNotes,
) -> Result<u32, AppError> {
    let held_where = match held {
        HeldNotes::Keep => "handed to its parent",
        HeldNotes::Trash => "to the trash",
    };
    let held_count = engine.write(|db| {
        let mut connection = lock(db)?;

        let trashed_at = (held == HeldNotes::Trash).then(Utc::now);
        let held = store::delete(&mut connection, id, lines.card_height(), trashed_at)?;
        let changed = Changed::everything();
        Ok((count(held), changed))
    })?;
    log::info!("folder {id} deleted, its {held_count} notes {held_where}");
    Ok(held_count)
}

/// A batch, like [`crate::notes::move_notes`]: the selection bar files a whole selection,
/// and a drop on the board is a batch of one. `folderId` absent unfiles. `lines` sizes the
/// rows a zone grows by to show what was filed into it.
pub fn file_notes(
    engine: &Engine,
    ids: &[String],
    folder_id: Option<&String>,
    lines: PreviewLines,
) -> Result<Vec<NoteFiling>, AppError> {
    let filed = engine.write(|db| {
        let mut connection = lock(db)?;

        let answer = store::file_many(
            &mut connection,
            ids,
            folder_id.map(std::string::String::as_str),
            lines.card_height(),
        )?;
        let changed = Changed::notes(ids.to_vec());
        Ok((answer, changed))
    })?;
    let folder = folder_id.map_or("no folder", String::as_str);
    log::info!("{} filed into {folder}: {}", ids.len(), listed(ids));
    Ok(filed)
}

/// Into a folder from whatever space each note is in, the folder's own becoming theirs. Undone
/// by [`crate::notes::move_notes_back`].
pub fn move_notes_into(
    engine: &Engine,
    ids: &[String],
    folder_id: &str,
    lines: PreviewLines,
) -> Result<Vec<NotePlacement>, AppError> {
    let placed = engine.write(|db| {
        let mut connection = lock(db)?;

        let answer = store::move_into(&mut connection, ids, folder_id, lines.card_height())?;
        let changed = Changed::notes(ids.to_vec());
        Ok((answer, changed))
    })?;
    log::info!("{} moved into folder {folder_id}: {}", ids.len(), listed(ids));
    Ok(placed)
}

/// The undo of [`file_notes`]: each note goes back to the folder it left, or to loose.
pub fn file_notes_back(
    engine: &Engine,
    filings: &[NoteFiling],
    lines: PreviewLines,
) -> Result<u32, AppError> {
    let count = engine.write(|db| {
        let mut connection = lock(db)?;

        let answer = count(store::restore_filings(&mut connection, filings, lines.card_height())?);
        let changed = Changed::notes(filings.iter().map(|one| one.note_id.clone()));
        Ok((answer, changed))
    })?;
    log::info!("{count} filed back: {}", listed(filings.iter().map(|one| &one.note_id)));
    Ok(count)
}

/// Puts one board back in order — the space's, or a folder's, `rootId` — as far as `scope`
/// allows, and answers the layout it replaced: the only moment the old one still exists, for an
/// undo.
pub fn arrange_board(
    engine: &Engine,
    space_id: &str,
    root_id: Option<&String>,
    scope: BoardScope,
    lines: PreviewLines,
) -> Result<BoardArrangement, AppError> {
    let db = &engine.db;
    let mut connection = lock(db)?;

    let replaced = store::board::arrange(
        &mut connection,
        space_id,
        root_id.map(std::string::String::as_str),
        scope,
        lines.card_height(),
    )?;
    let board = root_id.map_or(space_id, String::as_str);
    log::info!("board of {board} arranged");
    Ok(replaced)
}
