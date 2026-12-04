# Spaces, folders and the board

The library rail, managing spaces, folders inside a space, and the board: what it stores, how it
is drawn, its gestures, opening a folder, and what an export carries. [Home](../README.md)

**In short**

- A library holds spaces; a space holds folders, nested, and notes filed in one folder or none.
- Every rule about nesting is `folders::model::Lineage`.
- The board is a second view of a space: folders as zones, loose cards placed freely. It **dims**
  what the criteria leave out, never narrows.
- Its geometry lives in columns no model carries, so an export never moves anyone's board.
- Every gesture commits on release, snapped to a 20 px grid, saved after a pause, with a keyboard
  twin.

## The library rail

`notes::sidebar` draws the library as a tree — every space, its folders nested under it — left of
the canvas. A row says where to go; `AppState` turns it into the space and the folder shown
(`state::spaces`, `state::folders`, both asked again with the revision and remembered in the
library's preferences, `activeSpace` and `activeFolder`).

- **Shown or hidden is one setting for the three areas** (`showLibraryRail`, `Ctrl+B`, movable);
  while it is hidden, the area switch comes to the title bar, and the space and folder switchers
  take the rail's place in the notes header (`notes::panel`, shared with the rail).
- **Its width** (`libraryRailWidth`, 160–520) is dragged from its edge, or moved by the arrows on
  it, written once it rests, clamped on the way in and out.
- **A row's ⋯ opens its panel under it** (`notes::panel`, one at a time): a space is pinned,
  renamed (written when the field is left, or on Enter) and deleted with a refuge; a folder is
  recoloured, renamed, given a sub-folder and deleted. Names are written on leaving the field.
- **Siblings are sorted by name** (`view::fold`) and have no order of their own, so a folder
  dropped on a row goes **inside** it; a drop on its space's row brings it to the top. It moves by
  a drag, or by `Alt+←` (up a level) and `Alt+→` (into the sibling above). Whether it may go there
  is `Lineage::check_move` and the space; a refusal is said, never written. The undo puts it back
  (`move_folder_back`).
- **A card dragged on the board and let go over a row** is filed there, at any depth
  (`BoardGesture::FileOnRail`), the row lit while it is over it.
- An id no space or folder answers to any more reads as « every space » or « every folder ».

## Managing spaces from the switcher

A space's panel (the rail's ⋯, or the header's switcher when the rail is put away) holds pin,
rename and delete. Each panel **replaces** the menu rather than nesting a field in it.

- **Deleting says what goes before the first click**: `count_space_contents` answers the live
  notes and folders, worded with the refuge chosen. **The notes are kept or trashed**
  (`notes::model::HeldNotes`): trashed, they still go to the refuge, which a restore brings them
  back into. With a single space there is nothing to delete into, and the panel says so.
- A folder's panel offers the same choice, counted by `count_folder_contents` (its live notes and
  sub-folders, all the way down). Either deletion reports how many notes went where.
- **Pinning is the only order a person chooses** (`spaces.pinned`): pinned spaces first, then by
  name, case aside — ordered in Rust, since names are sealed. An order the person maintains would
  be a second thing to keep consistent on every insert and delete.

## Folders inside a space

A **folder** cuts a space into named, coloured regions; a note belongs to one or to none.

| Piece                      | Where it lives                                              |
| -------------------------- | ----------------------------------------------------------- |
| name, colour, owning space | the `folders` table: it travels with an export              |
| the folder it is in        | `folders.parent_id`, nullable, in the same space            |
| which folder a note is in  | `notes.folder_id`, nullable, `ON DELETE SET NULL`           |

- ⚠️ **`SET NULL`, never `CASCADE`**: deleting a folder never deletes a note. What it held goes to
  **its parent** — its notes filed there, its sub-folders each to a free slot on that board — in
  Rust, in one transaction, before the row goes. With `HeldNotes::Trash` it takes its whole
  sub-tree: every note under it is trashed first.
- **Every rule is `folders::model::Lineage`**, built from ids and parents alone, so no name is
  opened to answer one: the sub-tree, the path, the depth, where a note sits on a board (`Seat`),
  and what a move may do — never into itself or what it holds, within `MAX_DEPTH` (8;
  `check_arrival` for a sub-tree coming from another space).
- **A name is unique among its siblings**: two folders may each hold a « Perf ».
- **`move_folder` takes the target space**: into another space, the folder takes its sub-tree and
  every note filed in it, trashed ones too, in one transaction, `updated_at` untouched. It answers
  where the folder was, which `move_folder_back` puts back. In the rail that is a drop on another
  space's row; `Alt+←/→` stay inside a space.
- ⚠️ **A note is never filed across spaces**: `file_many` narrows to the folder's own space, and
  `NotePatch::apply` clears `folder_id` whenever `space_id` moves.
- **The colour is assigned**: `FolderColour` (five theme accents) rotates by how many folders the
  space holds, so two made in a row differ; it is changed from the folder's panel.
- **Filing is a batch** (`file_notes`), answering the `NoteFiling`s it changed (the folder each
  note left), which `file_notes_back` undoes exactly.
- **A card says where its note lives, and the core resolved it**: the deepest folder and its path
  (`NoteFolder.path`), filled by `view::Decorations` in the pass that counts the attachments.
  Which chip a card keeps is the view's: none for the folder opened (`view::keeps_chip`), none for
  the zone a card sits in (`BoardView::keep_chips_from_below`). ⚠️ The chip is a square swatch on
  a neutral pill, never a coloured pill (that is a tag); a loose note gets no chip at all.

## The board: the second view of a space

A switch in the header chooses **List** or **Board**, remembered **per space**
(`notes.view.<spaceId>`, `state::board::Mode`). ⚠️ It is disabled on « all spaces », where a folder
belongs to no board. `AppState::board_place` is the one place that says whether the board is on
screen: the space's, or the open folder's when it holds folders.

**The board has a query of its own** (`board_view`, `state::board::BoardState`, a `QueryCell` with
the list's criteria among its parameters), and draws **one level**: `BoardQuery.root_id` is the
folder whose board it is (`None` for the space's); its **children are the zones**, each gathering
its whole sub-tree; what is filed in the root itself sits free on the ground. A zone lists its
sub-folders as chips; opening one opens that folder's board. It reads the whole space and marks
each note `matches`: the search, the quick filter and the facets **dim** on the board, never
reflow it — the spatial memory is the point.

| What                | Where it is stored                                                          |
| ------------------- | --------------------------------------------------------------------------- |
| a zone's frame      | `folders.x/y/w/h`, nullable, moving together, on its parent's board         |
| a free card's place | `note_positions`, one row a note, on the board of **its own** folder        |
| a card in a zone    | nowhere: it flows, in canvas order                                          |

- ⚠️ A `note_positions` row means « placed on the board of its own folder ». `file_many` deletes
  the row of every note it files, and `save_board_layout` keeps a place only for a note filed in
  the root of the board the gesture was made on.
- **The first layout is written, not computed on the fly** (`store::board::geometry`): a read
  that writes a place for anything never laid out, once, against the zones of this board alone.
  A place computed and not stored would let the first drag land beside cards that have none.
- **The rules are `folders::board`**, egui-free: `arrange_zones` flows zones three across,
  `arrange_loose` the loose cards four across under them, `surface` sizes the ground (never under
  960 × 540). A card never placed takes `free_slot_from` — the first seat nothing stands on,
  tested by rectangle against cards and zones.
- ⚠️ **A zone grows to fit and never shrinks** (`store::board::grow_to_fit`, from `file_many` and
  the undo, for the folder filed into and every folder above it). Shrinking would move the board
  under the pointer each time a card is taken out.
- **A card's height is the library's** (`PreviewLines::card_height`, 120, 140 or 160 px), so every
  geometry call is told it; loose cards stored at an older height may overlap until « Align ».
- ⚠️ **A zone's cards flow in the columns `columns_in` counts**: the Rust that sizes a zone lays it
  out too, and egui's scroll bars float over the body, so a zone never loses a column to them.

## The board, drawn

`notes::canvas::board`: a dotted ground (`GRID_PX`, 20 px) that pans both ways and never zooms, at
least as large as what is seen, so it takes the pointer past the content; zones from their frames
(`board::zone`), the same cards as the list's, full size; loose cards where they were left.

- **Only what crosses the viewport is drawn**: zones and loose cards by their rectangle, a zone's
  cards by the rows its body shows. Every card's `Ui` is salted with its note's id, so what scrolls
  in and out moves no other id.
- **What the criteria leave out is drawn at a third of its opacity in its seat** (`board::seated`),
  never reflowed, and its node says it is disabled (the journeys read that).
- While the board shows, the selection, the arrows (zone by zone, then the ground) and the search's
  count read the board's cards, dimmed ones included.
- A zone's title and chips open their folder; its ⋯ opens the folder's panel, which can tick every
  card of the zone.

## Arranging the board

Four gestures, pointer drags read by `board::Hand`, never egui's drag and drop; the arithmetic is
`board::gesture`, egui-free.

| Gesture       | Started from                  | Ends as                                                     |
| ------------- | ----------------------------- | ----------------------------------------------------------- |
| move a card   | anywhere on the card          | `file_notes`: the zone under its corner, or the board's root |
| move a zone   | its header's grip             | a frame                                                     |
| resize a zone | its corner                    | a frame                                                     |
| draw a zone   | the left button on the ground | a new folder, named in a prompt, at that frame              |
| sweep         | the right button anywhere     | the cards drawn under the band, ticked                      |

- **A card is its own handle**: its seat senses the drag, the card under it the click, and egui
  gives each to its own, so a card dragged is never also opened.
- ⚠️ **A gesture commits on release alone** (`follow`), as one `notes::BoardGesture`; nothing moves
  before the pointer travels `DRAG_THRESHOLD_PX` (4). The pointer is read before anything is drawn
  (`track`).
- **Everything lands on the grid**: a drawn band snaps both corners, a resize snaps before it
  clamps to the minimum.
- **Membership comes from the drop, and from nothing else**: moving a zone carries its cards
  (they have no coordinates), stretching one captures nothing. Refiling what a frame overlaps was
  refused: it would refile notes the day a frame is stretched.
- **A filed card dragged out** leaves its seat faded and travels as a ghost above the board; the
  zone it would land in says so.
- **One write per gesture**: `BoardState` stages what moved and lays it over the view, written
  after `motion::LAYOUT_SAVE` (0.4 s) as one `save_board_layout`. ⚠️ The overlay is let go of when
  a view **carries** the same value, never when the write returns (the view drawn then is the one
  read before the gesture); a failed write keeps it. A membership the core refused is let go of
  where a refused place is kept.
- **The keyboard twins**: a focused grip or corner moves or resizes its zone a dot per arrow; a
  card is filed from the selection; a folder is made from the rail.
- **Tidying is two gestures** (`board::tidy`, `arrange_board` over a `BoardScope`): « Align » (and
  `A`) flows the loose cards only — often, and nothing anyone chose is lost; the chevron offers
  « Rearrange N folders and M cards », which also lays the zones out again, and names what it
  touches. The answer (`BoardArrangement`: what moved and the layout it **replaced**) is the undo,
  `Reversible::Arrangement`, put back through `save_board_layout`; a board already in order opens
  no undo. ⚠️ The ground **pans home** after an arrangement and back after its undo
  (`BoardState::pans` counts both), or the result would land off screen.

## Descending into a folder

**Choosing a folder is opening it**: one piece of state, from the rail, a zone's title or a
switcher. While one is open, its breadcrumb (`Space / ● Base › ● Perf`, each step a level up)
replaces the switchers.

- **A folder that holds folders opens on a board of its own; one that holds none is a flat grid.**
  In the list view an open folder is the flat grid of its whole sub-tree, read in Rust (`folder_id
  IN` the sub-tree, bound up to `BIND_AT_MOST`). `notes::view::build` counts an open folder as
  filtering, so it comes back as one `results` section.
- **A note created here arrives filed** — with a drop on the board, the only two places that file
  a new note. The palette does not: it is used mid-task from elsewhere.
- **Escape falls through**: the selection, then the search and the facets, then up a level, then
  out at the top. ⚠️ The middle rung asks whether the person filtered, not whether the view is
  filtering — inside a folder the view always is.
- Deleting from the breadcrumb goes up a level, to the parent that now holds what it held.

## A folder travels; its coordinates do not

- **Out**: the bundle carries the folders the notes cite, **with the folders above them**, and each
  note its `folderId`; a folder carries `parentId` with `#[serde(default)]`, so an older file reads
  flat, and no `FORMAT_VERSION` moves.
- ⚠️ **No coordinates, and nothing was stripped to achieve it**: `Folder` carries no geometry. A
  test reads the written file to prove no `x` reaches it.
- **In**: a folder is matched **by name under the same parent** in the destination space,
  case-insensitively, and created when absent; spaces first, parents before children. What a file
  cannot hold degrades: a parent it does not carry, a cycle, a tree past `MAX_DEPTH` — that folder
  lands at the top. A note's `folderId` is remapped, and dropped when the file did not carry the
  folder. `ImportReport` counts `folders_created`.
- ⚠️ **An attachment's id is remapped too**, for a harder reason: it is half of
  `attachments::model::stored_name`, which decides a write path. `restore_attachments` gives every
  incoming record a fresh id (the bytes taken from the archive first, keyed by the sending
  library's name), and `stored_name` itself keeps only `[A-Za-z0-9-_]`, so it can never return a
  path that leaves the folder — whoever calls it.
