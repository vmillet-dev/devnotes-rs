//! The board: a second way to look at one space, where a folder is a region drawn on a
//! free canvas and its notes sit inside it.
//!
//! A query of its own rather than a bent [`crate::notes::view::NotesQuery`]: it answers
//! folders and positions, and `build_sections` must never learn about a folder. Diesel is not
//! imported here, so the layout rules are tested without a database.

use std::collections::HashMap;

use chrono::{DateTime, Utc};

use super::model::{Folder, FolderColour, Lineage, Seat};
use crate::closed_enum::closed_enum;
use crate::count::saturating_u32;
use crate::notes::kind::NoteKind;
use crate::notes::language::Language;
use crate::notes::model::{self, DisplayNote, Note};
use crate::notes::priority::Priority;
use crate::notes::view::{Criteria, Facets, Grouping, NoteFilter, NoteOrder, NotesQuery};

/// The same card as on the canvas, full size: the board is large, and pans.
pub const CARD_WIDTH: i32 = 240;
/// The shortest card, three lines: what a zone must hold one of.
pub const MIN_CARD_HEIGHT: i32 = 120;
pub const GAP: i32 = 12;
pub const ZONE_PADDING: i32 = 12;
/// The zone's own hairline, inside the width: `box-sizing` is `border-box`.
pub const ZONE_BORDER: i32 = 1;
/// The title, the count and the ⋯ trigger.
pub const ZONE_HEADER: i32 = 38;
/// The row of a zone's sub-folders under its title, when it has any: one line, never wrapped.
pub const ZONE_SUBFOLDERS: i32 = 30;
/// How many cards a freshly drawn zone is wide.
pub const ZONE_COLUMNS: i32 = 2;
/// A zone with no note is still a target to drop one into.
pub const MIN_ZONE_ROWS: i32 = 1;
/// How many zones sit side by side before the first layout wraps.
pub const BOARD_COLUMNS: usize = 3;
pub const BOARD_MARGIN: i32 = 16;
/// How many loose cards sit side by side under the zones.
pub const LOOSE_COLUMNS: usize = 4;
/// The room a zone keeps beyond its cards, so that two cards' width never wraps the second.
/// Added to [`default_zone_width`] only, never taken off a count.
pub const SCROLLBAR: i32 = 18;

closed_enum! {
    /// How many lines a card shows of its note: the library's choice
    /// (`devnotes.notes.previewLines`), since the board's loose cards are stored there in pixels.
    pub enum PreviewLines {
        Three = "3",
        #[default]
        Four = "4",
        Five = "5",
    }
}

impl PreviewLines {
    pub fn count(self) -> usize {
        match self {
            Self::Three => 3,
            Self::Four => 4,
            Self::Five => 5,
        }
    }

    /// 120, 140 or 160: always a whole number of the board's 20 px grid. Nominal: only a first
    /// frame is computed from it; a resized zone keeps its stored size.
    pub fn card_height(self) -> i32 {
        match self {
            Self::Three => 120,
            Self::Four => 140,
            Self::Five => 160,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BoardQuery {
    /// Required, unlike `NotesQuery::space_id`: a board across every space has no zones.
    pub space_id: String,
    /// The folder whose board this is, `None` for the space's: its sub-folders are the zones.
    pub root_id: Option<String>,
    pub search: String,
    pub filter: NoteFilter,
    pub tags: Vec<String>,
    pub languages: Vec<Language>,
    pub kinds: Vec<NoteKind>,
    pub priorities: Vec<Priority>,
    pub now: DateTime<Utc>,
    /// Minutes from local time to UTC, as the list's: a sheet's `aujourd'hui` is the local day.
    pub tz_offset_minutes: i32,
    /// Sizes the first layout of zones and loose cards.
    pub preview_lines: PreviewLines,
}

impl BoardQuery {
    /// Everything neutral but the space: the board dims rather than narrows.
    pub fn whole_space(&self) -> NotesQuery {
        NotesQuery {
            space_id: Some(self.space_id.clone()),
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
            now: self.now,
            tz_offset_minutes: self.tz_offset_minutes,
            pinned_first: true,
        }
    }
}

/// What one board holds, by the zone each note shows in and the cards free on its ground:
/// what a first layout is sized from.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Occupancy {
    pub per_folder: HashMap<String, usize>,
    pub loose: Vec<String>,
}

impl Occupancy {
    pub fn on(notes: &[Note], lineage: &Lineage, root: Option<&str>) -> Self {
        let mut occupancy = Self::default();
        for note in notes {
            match lineage.seat(root, note.folder_id.as_deref()) {
                Seat::Zone(id) => *occupancy.per_folder.entry(id).or_default() += 1,
                Seat::Free => occupancy.loose.push(note.id.clone()),
                Seat::Elsewhere => {}
            }
        }

        occupancy
    }
}

/// What a zone is sized from: its notes, and whether it shows a row of sub-folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZoneContents {
    pub notes: usize,
    pub nested: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardFrame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardPoint {
    pub x: i32,
    pub y: i32,
}

/// `flatten`: the front end draws this with the same card component the canvas uses.
#[derive(Debug, Clone)]
pub struct BoardNote {
    pub note: DisplayNote,
    /// Dimmed in place rather than reflowed: spatial memory is what the board has that the
    /// list view does not.
    pub matches: bool,
    /// `None` inside a zone, where a card flows; `Some` only on the free background.
    pub position: Option<BoardPoint>,
}

/// A sub-folder named under a zone's title, opened by a click: the board draws one level.
#[derive(Debug, Clone)]
pub struct BoardChild {
    pub id: String,
    pub name: String,
    pub colour: FolderColour,
    /// What its whole sub-tree holds.
    pub count: u32,
}

#[derive(Debug, Clone)]
pub struct BoardZone {
    pub folder: Folder,
    pub frame: BoardFrame,
    /// Every note of its sub-tree: a zone gathers what is under it.
    pub notes: Vec<BoardNote>,
    pub children: Vec<BoardChild>,
}

#[derive(Debug, Clone)]
pub struct BoardView {
    pub zones: Vec<BoardZone>,
    pub loose: Vec<BoardNote>,
    /// The space's, like `NotesView`'s: facets drawn from filtered notes would empty the
    /// rails on the first selection.
    pub available_tags: Vec<String>,
    pub available_languages: Vec<Language>,
    pub is_filtering: bool,
    pub matched: u32,
    /// The surface to pan over, sized from what is on it.
    pub width: i32,
    pub height: i32,
}

impl BoardView {
    /// A card names its folder only when it comes from below the zone it sits in, and never on
    /// the root's own ground: the zone or the breadcrumb says the rest.
    pub fn keep_chips_from_below(&mut self) {
        for zone in &mut self.zones {
            for entry in &mut zone.notes {
                if entry.note.folder_id.as_deref() == Some(zone.folder.id.as_str()) {
                    entry.note.folder = None;
                }
            }
        }
        for entry in &mut self.loose {
            entry.note.folder = None;
        }
    }

    pub fn notes_mut(&mut self) -> impl Iterator<Item = &mut DisplayNote> {
        self.zones
            .iter_mut()
            .flat_map(|zone| &mut zone.notes)
            .chain(&mut self.loose)
            .map(|entry| &mut entry.note)
    }
}

/// One zone that moved. A batch of these is what a gesture eventually writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZonePlacement {
    pub folder_id: String,
    pub frame: BoardFrame,
}

/// One loose card that moved. Filing is not here: it goes through `file_notes`, whose answer
/// the undo puts back. A position has no undo of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPlacement {
    pub note_id: String,
    pub position: BoardPoint,
}

/// A count as a multiplier of pixels, saturated.
fn px(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// Refuses a frame nothing could be dropped into, and keeps a zone on the board.
///
/// Clamped rather than rejected: an error mid-gesture would leave the interface holding a
/// frame the database refused.
#[must_use]
pub fn clamp(frame: BoardFrame) -> BoardFrame {
    BoardFrame {
        x: frame.x.max(0),
        y: frame.y.max(0),
        width: frame.width.clamp(MIN_ZONE_WIDTH, MAX_SIDE),
        height: frame.height.clamp(MIN_ZONE_HEIGHT, MAX_SIDE),
    }
}

#[must_use]
pub fn clamp_point(point: BoardPoint) -> BoardPoint {
    BoardPoint {
        x: point.x.clamp(0, MAX_SIDE),
        y: point.y.clamp(0, MAX_SIDE),
    }
}

/// Big enough for the header and one card, or nothing can be dropped in.
pub const MIN_ZONE_WIDTH: i32 = ZONE_BORDER * 2 + ZONE_PADDING * 2 + CARD_WIDTH;
pub const MIN_ZONE_HEIGHT: i32 = ZONE_BORDER * 2 + ZONE_HEADER + ZONE_PADDING * 2 + MIN_CARD_HEIGHT;
/// Far enough for any board, near enough that a runaway drag leaves it usable.
pub const MAX_SIDE: i32 = 100_000;

/// Which zone a point falls in, topmost first; `None` is the free background, where a drop
/// unfiles. Membership comes from the drop alone: owning whatever a frame overlaps would
/// refile notes the day a frame is stretched.
#[must_use]
pub fn zone_at(frames: &[(String, BoardFrame)], point: BoardPoint) -> Option<String> {
    frames
        .iter()
        .rev()
        .find(|(_, frame)| {
            point.x >= frame.x
                && point.x < frame.x + frame.width
                && point.y >= frame.y
                && point.y < frame.y + frame.height
        })
        .map(|(id, _)| id.clone())
}

/// A first layout's width: [`ZONE_COLUMNS`] cards, the gaps, and the [`SCROLLBAR`] allowance.
#[must_use]
pub fn default_zone_width() -> i32 {
    ZONE_PADDING * 2 + ZONE_COLUMNS * CARD_WIDTH + (ZONE_COLUMNS - 1) * GAP + SCROLLBAR
}

/// How many cards fit across a zone of this width, one at least.
///
/// Exactly what `.zone-body` does: the hairlines and the padding come off, the
/// [`SCROLLBAR`] allowance does not. Taken off here, a zone slightly narrower than nominal
/// counted one card across while the flow still laid two, and sized itself a row too tall.
#[must_use]
pub fn columns_in(width: i32) -> i32 {
    let inner = width - ZONE_BORDER * 2 - ZONE_PADDING * 2;
    ((inner + GAP) / (CARD_WIDTH + GAP)).max(1)
}

/// Tall enough for that many notes that many across, and never shorter than one row.
///
/// ⚠️ The hairlines count here too, and so does the row of sub-folders: one pixel short of its
/// cards, `.zone-body` shows a vertical scrollbar, which takes a slice of the row and wraps two
/// cards into one column.
#[must_use]
pub fn zone_height(note_count: usize, columns: i32, nested: bool, card: i32) -> i32 {
    let columns = columns.max(1);
    let notes = px(note_count);
    let rows = notes.div_euclid(columns) + i32::from(notes.rem_euclid(columns) != 0);

    let rows = rows.max(MIN_ZONE_ROWS);
    ZONE_BORDER * 2
        + ZONE_HEADER
        + if nested { ZONE_SUBFOLDERS } else { 0 }
        + ZONE_PADDING
        + rows * card
        + (rows - 1) * GAP
        + ZONE_PADDING
}

/// The height a zone gets on its first layout, at [`ZONE_COLUMNS`] cards across.
#[must_use]
pub fn default_zone_height(note_count: usize, nested: bool, card: i32) -> i32 {
    zone_height(note_count, ZONE_COLUMNS, nested, card)
}

/// Lays zones out in reading order, wrapping every [`BOARD_COLUMNS`].
///
/// Deterministic, and driven only by the order it is handed: the caller reads folders in
/// `created_at` order so the board does not look shuffled at every launch.
#[must_use]
pub fn arrange_zones(contents: &[ZoneContents], card: i32) -> Vec<BoardFrame> {
    let width = default_zone_width();

    let mut frames: Vec<BoardFrame> = Vec::with_capacity(contents.len());
    let mut row_top = BOARD_MARGIN;
    let mut row_height = 0;

    for (index, zone) in contents.iter().enumerate() {
        let column = index % BOARD_COLUMNS;
        if column == 0 && index > 0 {
            row_top += row_height + GAP;
            row_height = 0;
        }

        let height = default_zone_height(zone.notes, zone.nested, card);
        row_height = row_height.max(height);

        frames.push(BoardFrame {
            x: BOARD_MARGIN + px(column) * (width + GAP),
            y: row_top,
            width,
            height,
        });
    }

    frames
}

/// Where the loose cards start: clear of the lowest zone.
///
#[must_use]
pub fn loose_top(frames: &[BoardFrame]) -> i32 {
    frames
        .iter()
        .map(|frame| frame.y + frame.height)
        .max()
        .map_or(BOARD_MARGIN, |bottom| bottom + GAP * 2)
}

/// The `index`-th seat of the flow grid, left to right, wrapping every [`LOOSE_COLUMNS`].
fn slot(index: usize, top: i32, card: i32) -> BoardPoint {
    BoardPoint {
        x: BOARD_MARGIN + px(index % LOOSE_COLUMNS) * (CARD_WIDTH + GAP),
        y: top + px(index / LOOSE_COLUMNS) * (card + GAP),
    }
}

/// Flows loose cards left to right under the zones, wrapping every [`LOOSE_COLUMNS`].
#[must_use]
pub fn arrange_loose(count: usize, top: i32, card: i32) -> Vec<BoardPoint> {
    (0..count).map(|index| slot(index, top, card)).collect()
}

fn overlaps(at: BoardPoint, card: i32, frame: BoardFrame) -> bool {
    at.x < frame.x + frame.width
        && frame.x < at.x + CARD_WIDTH
        && at.y < frame.y + frame.height
        && frame.y < at.y + card
}

fn card_frame(at: BoardPoint, card: i32) -> BoardFrame {
    BoardFrame {
        x: at.x,
        y: at.y,
        width: CARD_WIDTH,
        height: card,
    }
}

/// Below everything already on the board — where a seat goes when the grid has none free.
fn under_everything(taken: &[BoardPoint], zones: &[BoardFrame], card: i32) -> BoardPoint {
    let bottom = taken
        .iter()
        .map(|at| at.y + card)
        .chain(zones.iter().map(|frame| frame.y + frame.height))
        .max()
        .unwrap_or(BOARD_MARGIN);

    BoardPoint {
        x: BOARD_MARGIN,
        y: bottom + GAP,
    }
}

/// Where a card that has never been placed goes: the first seat of the flow grid nothing
/// is standing on, neither a card that already has a place nor a zone.
///
/// ⚠️ Not the seat of its index: a new note is the most recently updated, arrives at index 0,
/// and would land on whichever card sits on seat 0. A rectangle test, because a card dragged
/// by hand half covers the seats it straddles.
#[must_use]
pub fn free_slot(top: i32, taken: &[BoardPoint], zones: &[BoardFrame], card: i32) -> BoardPoint {
    free_slot_from(0, top, (taken, zones), card).1
}

/// As [`free_slot`], with the seat it stopped on: a run of cards seated one after the other
/// starts each from there, as a seat given stays taken. From zero, 5,000 cards take nine seconds.
#[must_use]
pub fn free_slot_from(
    first: usize,
    top: i32,
    (taken, zones): (&[BoardPoint], &[BoardFrame]),
    card: i32,
) -> (usize, BoardPoint) {
    // Each occupant blocks at most the four seats its box straddles; past that, under it all.
    let limit = (taken.len() + zones.len()) * 4;

    (first..=limit)
        .map(|index| (index, slot(index, top, card)))
        .find(|(_, at)| {
            !taken
                .iter()
                .any(|other| overlaps(*at, card, card_frame(*other, card)))
                && !zones.iter().any(|frame| overlaps(*at, card, *frame))
        })
        .unwrap_or_else(|| (first, under_everything(taken, zones, card)))
}

/// The surface to pan over: the furthest zone or card plus a margin, and never smaller than
/// a screen, so one small zone still sits on a canvas.
#[must_use]
pub fn surface(zones: &[BoardZone], loose: &[BoardNote], card: i32) -> (i32, i32) {
    const MIN_WIDTH: i32 = 960;
    const MIN_HEIGHT: i32 = 540;

    let mut right = MIN_WIDTH;
    let mut bottom = MIN_HEIGHT;

    for zone in zones {
        right = right.max(zone.frame.x + zone.frame.width);
        bottom = bottom.max(zone.frame.y + zone.frame.height);
    }
    for note in loose {
        if let Some(position) = note.position {
            right = right.max(position.x + CARD_WIDTH);
            bottom = bottom.max(position.y + card);
        }
    }

    (right + BOARD_MARGIN, bottom + BOARD_MARGIN)
}

/// Pinned first, then by last change: the canvas's order, so a note sits the same way in both.
fn in_zone_order(notes: &mut [BoardNote]) {
    notes.sort_by_key(|entry| !entry.note.pinned);
}

/// A zone's sub-folders by name, each with what its whole sub-tree holds.
fn children_of(
    lineage: &Lineage,
    by_id: &HashMap<&str, &Folder>,
    held: &HashMap<String, usize>,
    id: &str,
) -> Vec<BoardChild> {
    let mut children: Vec<BoardChild> = lineage
        .children(Some(id))
        .iter()
        .filter_map(|child| by_id.get(child.as_str()))
        .map(|child| BoardChild {
            id: child.id.clone(),
            name: child.name.clone(),
            colour: child.colour,
            count: saturating_u32(
                lineage
                    .subtree(&child.id)
                    .iter()
                    .map(|below| held.get(below).copied().unwrap_or(0))
                    .sum::<usize>(),
            ),
        })
        .collect();
    children.sort_by_key(|child| child.name.to_lowercase());
    children
}

/// Assembles what the command read. Reads no database: the geometry arrives already
/// resolved, and so does the decoration that needs a connection. `folders` is the whole
/// space's, in creation order: the zones are the root's children, each gathering what is
/// under it, and what is filed in the root itself is free on its ground.
#[must_use]
pub fn build<S: std::hash::BuildHasher>(
    notes: Vec<Note>,
    folders: &[Folder],
    frames: &HashMap<String, BoardFrame, S>,
    positions: &HashMap<String, BoardPoint, S>,
    facets: &Facets,
    request: &BoardQuery,
) -> BoardView {
    // Nothing is dropped: every criterion decides what is dimmed, never what is drawn.
    let criteria = Criteria::new(
        &request.search,
        request.filter,
        &request.tags,
        &request.languages,
        &request.kinds,
        &request.priorities,
    );

    let lineage = Lineage::of(folders);
    let root = request.root_id.as_deref();
    let card = request.preview_lines.card_height();

    let mut held: HashMap<String, usize> = HashMap::new();
    for note in &notes {
        if let Some(folder_id) = &note.folder_id {
            *held.entry(folder_id.clone()).or_default() += 1;
        }
    }

    let mut by_folder: HashMap<String, Vec<BoardNote>> = HashMap::new();
    let mut loose: Vec<BoardNote> = Vec::new();
    let mut matched = 0usize;

    for note in notes {
        let seat = lineage.seat(root, note.folder_id.as_deref());
        if seat == Seat::Elsewhere {
            continue;
        }

        let hit = criteria.passes(&note);
        matched += usize::from(hit);

        let entry = BoardNote {
            note: model::decorate(note, request.now),
            matches: hit,
            position: None,
        };

        match seat {
            Seat::Zone(id) => by_folder.entry(id).or_default().push(entry),
            Seat::Free | Seat::Elsewhere => loose.push(entry),
        }
    }

    for entry in &mut loose {
        entry.position = positions.get(&entry.note.id).copied();
    }

    let by_id: HashMap<&str, &Folder> = folders
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect();
    let zones: Vec<BoardZone> = lineage
        .children(root)
        .iter()
        .filter_map(|id| by_id.get(id.as_str()))
        .map(|folder| {
            let mut notes = by_folder.remove(&folder.id).unwrap_or_default();
            in_zone_order(&mut notes);
            let children = children_of(&lineage, &by_id, &held, &folder.id);

            let frame = frames.get(&folder.id).copied().unwrap_or(BoardFrame {
                x: BOARD_MARGIN,
                y: BOARD_MARGIN,
                width: default_zone_width(),
                height: default_zone_height(notes.len(), !children.is_empty(), card),
            });

            BoardZone {
                folder: (*folder).clone(),
                frame,
                notes,
                children,
            }
        })
        .collect();

    let placed: Vec<BoardFrame> = zones.iter().map(|zone| zone.frame).collect();
    let fallback_top = loose_top(&placed);

    // A loose note with no stored place has not been through the geometry pass yet: it goes
    // on free ground, by the same rule `store::board::geometry` writes down.
    let mut standing: Vec<BoardPoint> = loose.iter().filter_map(|entry| entry.position).collect();
    let mut seat = 0;
    for entry in &mut loose {
        if entry.position.is_none() {
            let (reached, at) = free_slot_from(seat, fallback_top, (&standing, &placed), card);
            seat = reached;
            entry.position = Some(at);
            standing.push(at);
        }
    }

    // The quick filter counts on the board, which dims on it; the list view keeps its sections.
    let is_filtering = criteria.narrows() || request.filter != NoteFilter::All;

    let (width, height) = surface(&zones, &loose, card);

    let mut view = BoardView {
        zones,
        loose,
        available_tags: facets.tag_names(),
        available_languages: facets.language_names(),
        is_filtering,
        matched: saturating_u32(matched),
        width,
        height,
    };
    let offset = crate::notes::view::offset_from_minutes(request.tz_offset_minutes);
    let today = request.now.with_timezone(&offset).date_naive();
    view.notes_mut().for_each(|note| note.cut_to_preview(today));

    view
}

/// A whole board's geometry: every zone's frame and every loose card's place. What a tidy-up
/// writes, and, read back first, what its undo puts back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardLayout {
    pub zones: Vec<ZonePlacement>,
    pub cards: Vec<CardPlacement>,
}

/// How much of a board a tidy-up is allowed to move.
///
/// Two scopes rather than one with a warning: what goes to pieces is the loose cards, and a
/// zone placed and sized by hand is the only manual work the board holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardScope {
    /// The loose cards alone, flowed under the zones as they stand.
    LooseCards,
    /// The zones as well: reading order, sized to their contents. Overwrites every frame
    /// set by hand.
    Everything,
}

/// What a tidy-up did, and what it takes to walk it back.
#[derive(Debug, Clone)]
pub struct BoardArrangement {
    /// What actually moved: a board already in order moves nothing, and opens no undo.
    pub moved: u32,
    pub previous: BoardLayout,
}

/// Puts a whole space back in order: zones in reading order three across, each at the
/// height its contents need, and the loose cards flowing underneath.
///
/// It resizes as well as repositions — a zone left too small has not been arranged — so it
/// overwrites sizes chosen by hand, and its undo is not optional. `folder_counts` arrives in
/// `created_at` order: the same board tidied twice is the same board.
#[must_use]
pub fn arrange_everything(
    folder_counts: &[(String, ZoneContents)],
    loose_ids: &[String],
    card: i32,
) -> BoardLayout {
    let counts: Vec<ZoneContents> = folder_counts.iter().map(|(_, count)| *count).collect();
    let frames = arrange_zones(&counts, card);

    BoardLayout {
        zones: folder_counts
            .iter()
            .zip(frames.iter())
            .map(|((folder_id, _), frame)| ZonePlacement {
                folder_id: folder_id.clone(),
                frame: *frame,
            })
            .collect(),
        cards: flowed(loose_ids, loose_top(&frames), card),
    }
}

/// The loose cards alone, flowed under the zones exactly where they already are.
///
/// `zones` comes back empty: nothing placed or sized by hand is touched.
#[must_use]
pub fn arrange_loose_cards(frames: &[BoardFrame], loose_ids: &[String], card: i32) -> BoardLayout {
    BoardLayout {
        zones: Vec::new(),
        cards: flowed(loose_ids, loose_top(frames), card),
    }
}

fn flowed(loose_ids: &[String], top: i32, card: i32) -> Vec<CardPlacement> {
    loose_ids
        .iter()
        .zip(arrange_loose(loose_ids.len(), top, card))
        .map(|(note_id, position)| CardPlacement {
            note_id: note_id.clone(),
            position,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::model::NoteFolder;
    use crate::notes::fixtures::{NOW, at, note};
    use crate::notes::view::FacetCount;

    const CARD: i32 = 140;

    fn folder(id: &str, parent: Option<&str>, name: &str) -> Folder {
        Folder {
            id: id.to_string(),
            space_id: "s-1".to_string(),
            name: name.to_string(),
            colour: FolderColour::Blue,
            created_at: at(NOW),
            parent_id: parent.map(str::to_string),
        }
    }

    fn filed(id: &str, folder_id: Option<&str>) -> Note {
        Note {
            id: id.to_string(),
            folder_id: folder_id.map(str::to_string),
            ..note()
        }
    }

    fn request(root: Option<&str>) -> BoardQuery {
        BoardQuery {
            space_id: "s-1".to_string(),
            root_id: root.map(str::to_string),
            search: String::new(),
            filter: NoteFilter::All,
            tags: Vec::new(),
            languages: Vec::new(),
            kinds: Vec::new(),
            priorities: Vec::new(),
            now: at(NOW),
            tz_offset_minutes: 0,
            preview_lines: PreviewLines::Four,
        }
    }

    /// Infra ─ Perf, and Docs beside it.
    fn folders() -> Vec<Folder> {
        vec![
            folder("infra", None, "Infra"),
            folder("perf", Some("infra"), "Perf"),
            folder("docs", None, "Docs"),
        ]
    }

    fn board(
        notes: Vec<Note>,
        positions: &HashMap<String, BoardPoint>,
        query: &BoardQuery,
    ) -> BoardView {
        build(
            notes,
            &folders(),
            &HashMap::new(),
            positions,
            &Facets::default(),
            query,
        )
    }

    fn ids(notes: &[BoardNote]) -> Vec<&str> {
        notes.iter().map(|entry| entry.note.id.as_str()).collect()
    }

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

    #[test]
    fn a_card_is_as_tall_as_the_lines_it_shows() {
        let cases = [
            (PreviewLines::Three, 3, 120),
            (PreviewLines::Four, 4, 140),
            (PreviewLines::Five, 5, 160),
        ];

        for (lines, count, height) in cases {
            assert_eq!((lines.count(), lines.card_height()), (count, height));
        }
        assert_eq!(PreviewLines::default(), PreviewLines::Four);
    }

    /// The board dims rather than narrows: what it reads is the whole space.
    #[test]
    fn a_board_reads_its_whole_space_whatever_it_is_asked_to_dim() {
        let query = BoardQuery {
            search: "pg".to_string(),
            filter: NoteFilter::Pinned,
            tags: vec!["sql".to_string()],
            tz_offset_minutes: -120,
            ..request(Some("infra"))
        };

        let read = query.whole_space();

        assert_eq!(read.space_id.as_deref(), Some("s-1"));
        assert_eq!((read.folder_id, read.search.as_str()), (None, ""));
        assert_eq!(read.filter, NoteFilter::All);
        assert!(read.tags.is_empty());
        assert_eq!((read.now, read.tz_offset_minutes), (at(NOW), -120));
    }

    #[test]
    fn a_board_counts_each_zone_s_notes_and_lists_the_free_ones() {
        let lineage = Lineage::of(&folders());
        let notes = [
            filed("in-infra", Some("infra")),
            filed("in-perf", Some("perf")),
            filed("in-docs", Some("docs")),
            filed("loose", None),
        ];

        let space = Occupancy::on(&notes, &lineage, None);
        let infra = Occupancy::on(&notes, &lineage, Some("infra"));

        assert_eq!(
            space.per_folder,
            HashMap::from([("infra".to_string(), 2), ("docs".to_string(), 1)])
        );
        assert_eq!(space.loose, ["loose"]);
        assert_eq!(infra.per_folder, HashMap::from([("perf".to_string(), 1)]));
        assert_eq!(infra.loose, ["in-infra"]);
    }

    /// Clamped rather than refused: an error mid-gesture would leave the screen holding a frame
    /// the library refused.
    #[test]
    fn a_frame_is_kept_on_the_board_and_big_enough_to_drop_a_card_into() {
        let cases = [
            (
                frame(-5, -1, 10, 10),
                frame(0, 0, MIN_ZONE_WIDTH, MIN_ZONE_HEIGHT),
            ),
            (frame(40, 60, 600, 400), frame(40, 60, 600, 400)),
            (
                frame(0, 0, i32::MAX, i32::MAX),
                frame(0, 0, MAX_SIDE, MAX_SIDE),
            ),
        ];

        for (asked, kept) in cases {
            assert_eq!(clamp(asked), kept, "{asked:?}");
        }
        assert_eq!(clamp_point(point(-3, i32::MAX)), point(0, MAX_SIDE));
    }

    /// A zone drawn on top of another wins the point they share; the right and bottom edges
    /// belong to the ground.
    #[test]
    fn a_point_falls_in_the_topmost_zone_that_holds_it() {
        let frames = [
            ("under".to_string(), frame(0, 0, 100, 100)),
            ("over".to_string(), frame(50, 50, 100, 100)),
        ];
        let cases = [
            (point(10, 10), Some("under")),
            (point(60, 60), Some("over")),
            (point(0, 0), Some("under")),
            (point(150, 60), None),
            (point(10, 100), None),
        ];

        for (at, zone) in cases {
            assert_eq!(zone_at(&frames, at).as_deref(), zone, "{at:?}");
        }
    }

    /// Counted the way the zone's body lays them: hairlines and padding off, the scrollbar's
    /// allowance kept, so the count turns over exactly where the flow does.
    #[test]
    fn a_first_zone_holds_two_cards_across_and_a_narrow_one_at_least_one() {
        let two = ZONE_BORDER * 2 + ZONE_PADDING * 2 + CARD_WIDTH * 2 + GAP;

        assert_eq!(columns_in(default_zone_width()), ZONE_COLUMNS);
        assert_eq!((columns_in(two), columns_in(two - 1)), (2, 1));
        assert_eq!(columns_in(MIN_ZONE_WIDTH), 1);
        assert_eq!(columns_in(0), 1);
    }

    /// One pixel short, the body shows a scrollbar that wraps the second card.
    #[test]
    fn a_zone_s_body_is_its_rows_once_its_hairlines_and_header_are_paid_for() {
        let body = zone_height(3, 2, false, CARD) - ZONE_BORDER * 2 - ZONE_HEADER;

        assert_eq!(body, ZONE_PADDING * 2 + CARD * 2 + GAP);
    }

    #[test]
    fn a_zone_is_tall_enough_for_its_rows_of_cards_and_never_less_than_one() {
        let height =
            |notes: usize, columns: i32, nested: bool| zone_height(notes, columns, nested, CARD);

        assert_eq!(height(0, 2, false), height(1, 2, false));
        assert_eq!(height(2, 2, false), height(1, 2, false));
        assert_eq!(height(3, 2, false) - height(2, 2, false), CARD + GAP);
        assert_eq!(height(2, 0, false), height(2, 1, false));
        assert_eq!(height(1, 2, true) - height(1, 2, false), ZONE_SUBFOLDERS);
        assert_eq!(zone_height(1, 1, false, MIN_CARD_HEIGHT), MIN_ZONE_HEIGHT);
        assert_eq!(
            default_zone_height(3, true, CARD),
            height(3, ZONE_COLUMNS, true)
        );
    }

    /// Three across in the order handed over; a row starts under the tallest of the one above.
    #[test]
    fn zones_are_laid_out_in_reading_order_three_across() {
        let contents = [5, 0, 0, 0].map(|notes| ZoneContents {
            notes,
            nested: false,
        });
        let width = default_zone_width();

        let frames = arrange_zones(&contents, CARD);

        let corners: Vec<(i32, i32)> = frames.iter().map(|frame| (frame.x, frame.y)).collect();
        let second_row = BOARD_MARGIN + default_zone_height(5, false, CARD) + GAP;
        assert_eq!(
            corners,
            [
                (BOARD_MARGIN, BOARD_MARGIN),
                (BOARD_MARGIN + width + GAP, BOARD_MARGIN),
                (BOARD_MARGIN + 2 * (width + GAP), BOARD_MARGIN),
                (BOARD_MARGIN, second_row),
            ]
        );
        assert!(frames.iter().all(|frame| frame.width == width));
        assert_eq!(frames[1].height, default_zone_height(0, false, CARD));
    }

    #[test]
    fn loose_cards_flow_four_across_clear_of_the_lowest_zone() {
        assert_eq!(loose_top(&[]), BOARD_MARGIN);
        let top = loose_top(&[frame(0, 0, 10, 300), frame(0, 100, 10, 50)]);
        assert_eq!(top, 300 + 2 * GAP);

        let seats = arrange_loose(5, top, CARD);

        assert_eq!(seats[0], point(BOARD_MARGIN, top));
        assert_eq!(seats[3], point(BOARD_MARGIN + 3 * (CARD_WIDTH + GAP), top));
        assert_eq!(seats[4], point(BOARD_MARGIN, top + CARD + GAP));
    }

    /// Not the seat of its index: a new note would land on whichever card sits on seat 0.
    #[test]
    fn a_card_never_placed_takes_the_first_seat_nothing_stands_on() {
        let seats = arrange_loose(4, 100, CARD);
        let half_way = point(seats[1].x + CARD_WIDTH / 2, seats[1].y);
        let cases = [
            (vec![], vec![], seats[0]),
            (vec![seats[0]], vec![], seats[1]),
            (vec![half_way], vec![], seats[0]),
            (vec![seats[0], half_way], vec![], seats[3]),
            (vec![seats[0], seats[2]], vec![], seats[1]),
            (vec![], vec![frame(0, 100, 2 * CARD_WIDTH, CARD)], seats[2]),
        ];

        for (taken, zones, seat) in cases {
            assert_eq!(
                free_slot(100, &taken, &zones, CARD),
                seat,
                "{taken:?} {zones:?}"
            );
        }
    }

    #[test]
    fn a_card_with_no_seat_left_goes_under_everything() {
        let zone = frame(0, 0, 10_000, 5_000);

        assert_eq!(
            free_slot(100, &[], &[zone], CARD),
            point(BOARD_MARGIN, 5_000 + GAP)
        );
    }

    /// The run starts each search where the last stopped, and gives the seats one by one would.
    #[test]
    fn seats_given_in_a_run_are_the_ones_given_one_by_one() {
        let seats = arrange_loose(6, 100, CARD);
        let wall = [frame(seats[2].x, seats[2].y, CARD_WIDTH, CARD)];
        let mut one_by_one = vec![seats[5]];
        let mut run = one_by_one.clone();
        let mut seat = 0;

        for _ in 0..40 {
            one_by_one.push(free_slot(100, &one_by_one, &wall, CARD));
            let (reached, at) = free_slot_from(seat, 100, (&run, &wall), CARD);
            seat = reached;
            run.push(at);
        }

        assert_eq!(run, one_by_one);
    }

    #[test]
    fn the_surface_reaches_past_the_furthest_zone_or_card_and_is_never_less_than_a_screen() {
        let zone = BoardZone {
            folder: folder("infra", None, "Infra"),
            frame: frame(1_000, 0, 500, 100),
            notes: Vec::new(),
            children: Vec::new(),
        };
        let card = BoardNote {
            note: model::decorate(note(), at(NOW)),
            matches: true,
            position: Some(point(0, 600)),
        };

        assert_eq!(
            surface(&[], &[], CARD),
            (960 + BOARD_MARGIN, 540 + BOARD_MARGIN)
        );
        assert_eq!(
            surface(&[zone], &[card], CARD),
            (1_500 + BOARD_MARGIN, 600 + CARD + BOARD_MARGIN)
        );
    }

    #[test]
    fn the_space_s_board_draws_its_top_folders_each_gathering_what_is_under_it() {
        let notes = vec![
            filed("in-infra", Some("infra")),
            filed("in-perf", Some("perf")),
            filed("loose", None),
        ];

        let view = board(notes, &HashMap::new(), &request(None));

        let zones: Vec<(&str, Vec<&str>)> = view
            .zones
            .iter()
            .map(|zone| (zone.folder.id.as_str(), ids(&zone.notes)))
            .collect();
        assert_eq!(
            zones,
            [("infra", vec!["in-infra", "in-perf"]), ("docs", vec![])]
        );
        assert_eq!(ids(&view.loose), ["loose"]);
        assert!(
            view.zones[0]
                .notes
                .iter()
                .all(|entry| entry.position.is_none())
        );
    }

    /// Nothing from outside it: a note of a sibling folder, or loose in the space, is not drawn.
    #[test]
    fn a_folder_s_board_draws_its_sub_folders_and_its_own_notes_free_on_its_ground() {
        let notes = vec![
            filed("in-infra", Some("infra")),
            filed("in-perf", Some("perf")),
            filed("in-docs", Some("docs")),
            filed("loose", None),
        ];

        let view = board(notes, &HashMap::new(), &request(Some("infra")));

        assert_eq!(view.zones.len(), 1);
        assert_eq!(ids(&view.zones[0].notes), ["in-perf"]);
        assert_eq!(ids(&view.loose), ["in-infra"]);
        assert_eq!(view.matched, 2);
    }

    #[test]
    fn a_zone_names_its_sub_folders_by_name_with_what_each_one_holds_below() {
        let folders = [
            folder("infra", None, "Infra"),
            folder("zeta", Some("infra"), "zeta"),
            folder("alpha", Some("infra"), "Alpha"),
            folder("deep", Some("zeta"), "Deep"),
        ];
        let notes = vec![
            filed("a", Some("zeta")),
            filed("b", Some("deep")),
            filed("c", Some("infra")),
        ];

        let view = build(
            notes,
            &folders,
            &HashMap::new(),
            &HashMap::new(),
            &Facets::default(),
            &request(None),
        );

        let children: Vec<(&str, u32)> = view.zones[0]
            .children
            .iter()
            .map(|child| (child.name.as_str(), child.count))
            .collect();
        assert_eq!(children, [("Alpha", 0), ("zeta", 2)]);
    }

    /// A zone with sub-folders is taller by their row; a stored frame is kept as it is.
    #[test]
    fn a_zone_never_laid_out_is_sized_for_its_notes_and_its_sub_folders() {
        let stored = frame(300, 300, 600, 600);
        let frames = HashMap::from([("docs".to_string(), stored)]);
        let notes = vec![
            filed("a", Some("infra")),
            filed("b", Some("infra")),
            filed("c", Some("infra")),
        ];

        let view = build(
            notes,
            &folders(),
            &frames,
            &HashMap::new(),
            &Facets::default(),
            &request(None),
        );

        assert_eq!(
            view.zones[0].frame,
            frame(
                BOARD_MARGIN,
                BOARD_MARGIN,
                default_zone_width(),
                default_zone_height(3, true, CARD)
            )
        );
        assert_eq!(view.zones[1].frame, stored);
    }

    #[test]
    fn a_free_card_keeps_its_place_and_one_without_takes_a_free_seat_under_the_zones() {
        let placed = point(BOARD_MARGIN, 2_000);
        let positions = HashMap::from([("placed".to_string(), placed)]);
        let notes = vec![filed("new", None), filed("placed", None)];

        let view = board(notes, &positions, &request(None));

        let at: HashMap<&str, BoardPoint> = view
            .loose
            .iter()
            .map(|entry| (entry.note.id.as_str(), entry.position.unwrap()))
            .collect();
        assert_eq!(at["placed"], placed);
        let zones: Vec<BoardFrame> = view.zones.iter().map(|zone| zone.frame).collect();
        assert_eq!(
            at["new"],
            free_slot(loose_top(&zones), &[placed], &zones, CARD)
        );
    }

    /// Spatial memory is what the board has that the list does not: a card is dimmed in place.
    #[test]
    fn a_card_that_does_not_match_is_dimmed_not_dropped() {
        let notes = vec![
            Note {
                title: "Postgres".to_string(),
                ..filed("hit", Some("infra"))
            },
            filed("miss", None),
        ];
        let query = BoardQuery {
            search: "postgres".to_string(),
            ..request(None)
        };

        let view = board(notes, &HashMap::new(), &query);

        assert_eq!(view.matched, 1);
        assert!(view.is_filtering);
        assert!(view.zones[0].notes[0].matches);
        assert!(!view.loose[0].matches);
    }

    #[test]
    fn the_quick_filter_alone_counts_as_filtering() {
        let cases = [
            (NoteFilter::All, false),
            (NoteFilter::Pinned, true),
            (NoteFilter::Untriaged, true),
        ];

        for (filter, filtering) in cases {
            let query = BoardQuery {
                filter,
                ..request(None)
            };
            assert_eq!(
                board(Vec::new(), &HashMap::new(), &query).is_filtering,
                filtering,
                "{filter:?}"
            );
        }
    }

    #[test]
    fn a_pinned_card_comes_first_in_its_zone() {
        let notes = vec![
            filed("first", Some("infra")),
            Note {
                pinned: true,
                ..filed("pinned", Some("infra"))
            },
            filed("second", Some("infra")),
        ];

        let view = board(notes, &HashMap::new(), &request(None));

        assert_eq!(ids(&view.zones[0].notes), ["pinned", "first", "second"]);
    }

    /// Drawn from the space, so the first choice on a rail does not empty it.
    #[test]
    fn the_rails_offer_the_space_s_tags_and_languages() {
        let facets = Facets {
            tags: vec![FacetCount {
                value: "sql".to_string(),
                count: 2,
            }],
            languages: vec![FacetCount {
                value: Language::Sql,
                count: 2,
            }],
            ..Facets::default()
        };

        let view = build(
            Vec::new(),
            &folders(),
            &HashMap::new(),
            &HashMap::new(),
            &facets,
            &request(None),
        );

        assert_eq!(view.available_tags, ["sql"]);
        assert_eq!(view.available_languages, [Language::Sql]);
    }

    /// A card shows a preview; opening the note reads it whole.
    #[test]
    fn a_card_carries_only_its_preview() {
        let long = Note {
            content: (1..=20)
                .map(|line| format!("line {line}"))
                .collect::<Vec<_>>()
                .join("\n"),
            ..filed("long", None)
        };

        let view = board(vec![long], &HashMap::new(), &request(None));

        assert!(view.loose[0].note.content.lines().count() <= model::PREVIEW_LINES);
    }

    /// The zone says where a card is, unless it comes from below it; the ground needs no chip.
    #[test]
    fn a_card_names_its_folder_only_when_it_comes_from_below_its_zone() {
        let chip = |id: &str| NoteFolder {
            id: id.to_string(),
            name: id.to_string(),
            colour: FolderColour::Blue,
            path: vec![id.to_string()],
        };
        let mut view = board(
            vec![
                filed("own", Some("infra")),
                filed("below", Some("perf")),
                filed("loose", None),
            ],
            &HashMap::new(),
            &request(None),
        );
        for entry in view.notes_mut() {
            entry.folder = Some(chip(entry.note.folder_id.as_deref().unwrap_or("none")));
        }

        view.keep_chips_from_below();

        let chips: Vec<(String, bool)> = view
            .notes_mut()
            .map(|entry| (entry.note.id.clone(), entry.folder.is_some()))
            .collect();
        let expected = [("own", false), ("below", true), ("loose", false)];
        assert_eq!(chips, expected.map(|(id, chip)| (id.to_string(), chip)));
    }

    /// The same board tidied twice is the same board.
    #[test]
    fn tidying_everything_lays_the_zones_out_again_and_flows_the_loose_cards_under_them() {
        let counts = [
            (
                "infra".to_string(),
                ZoneContents {
                    notes: 3,
                    nested: true,
                },
            ),
            ("docs".to_string(), ZoneContents::default()),
        ];
        let loose = ["a".to_string(), "b".to_string()];

        let layout = arrange_everything(&counts, &loose, CARD);

        let frames = arrange_zones(&[counts[0].1, counts[1].1], CARD);
        let placed: Vec<(&str, BoardFrame)> = layout
            .zones
            .iter()
            .map(|zone| (zone.folder_id.as_str(), zone.frame))
            .collect();
        assert_eq!(placed, [("infra", frames[0]), ("docs", frames[1])]);
        let seats = arrange_loose(2, loose_top(&frames), CARD);
        let cards: Vec<BoardPoint> = layout.cards.iter().map(|card| card.position).collect();
        assert_eq!(cards, seats);
        assert_eq!(arrange_everything(&counts, &loose, CARD), layout);
    }

    /// A zone placed and sized by hand is the only manual work the board holds.
    #[test]
    fn tidying_the_loose_cards_leaves_every_zone_where_it_stands() {
        let standing = [frame(0, 0, 600, 900)];

        let layout = arrange_loose_cards(&standing, &["a".to_string()], CARD);

        assert!(layout.zones.is_empty());
        assert_eq!(layout.cards[0].position, point(BOARD_MARGIN, 900 + 2 * GAP));
    }
}
