# Spaces, folders and the board

The library rail and the space switcher, folders inside a space, and the board: its behaviour, its arrangement and its drawing. [Home](../README.md)

## The library rail

Navigating used to take two dropdowns that knew nothing about each other: the space switcher
listed the spaces, and beside it the folder switcher listed the folders of whichever space was
active. The two lists are a **tree**, and they were drawn as two flat menus opened one after
the other. `notes/sidebar/library-tree/` draws that tree instead — every space, its folders
under it, the way an editor holds a project — and the toolbar keeps the toggle that shows and
hides it.

⚠️ **Shown or hidden is one state for the three areas.** The tools drew their rail whatever had
been chosen, and HTTP honoured the choice with no control to undo it. `showLibraryRail` now
hides the rail in the notes, the tools and HTTP alike; the titlebar carries the switch between
areas whenever it is hidden; and the same button (`app-rail-toggle`, `shared/controls/`) sits
at the left end of each area's top bar — the notes' header, the tools' home and frame, HTTP's
tab bar and history — under a test id of its own page, since the notes page stays in the
document behind the others. Its key, `Ctrl+B`, is answered once, by `AreaKeysDirective`
(`RAIL_ACTION`, rebindable, listed under « Zones » in the sheet and the preferences): from a
field too when it carries a modifier, never from an editor that formats with it. A tools home
held to one category while its rail is hidden says so in its top bar, with the way back.

⚠️ **The rail replaces the two switchers while it is open**, and they come back when it is
closed. Two places to change space is how a tree and a dropdown drift apart; the `@if` in the
page's template is what keeps there being one.

**Nothing moved house.** A space row keeps its `⋯` — pin, rename, delete-with-refuge — and a
folder row keeps its own — rename, recolour, delete. Those panels are `space-editor/` and
`folder-editor/`, projected by whoever shows them; extracting the first one out of the
switcher is what let the rail have it without a copy. Creating a space sits at the head of the
rail, creating a folder under the active space alone — a folder is made in the space one is
in, and the row above is one click away from making that so.

**The rail asks for a destination; the page turns it into state.** `folderOpened` carries the
whole `Folder` rather than an id, because opening one in another space means switching space
_first_: `FoldersStore.activeFolder` resolves against the active space's folders, and the two
signals settle in that order. Choosing a space leaves whatever folder was open — the row means
the space itself.

⚠️ **`FoldersStore` holds every space's folders**, not the active space's. The rail needs the
whole library, and partitioning a list already in hand is what lets a folder in another space
be opened without a round trip in between; `folders()` narrows to the active space for the
switcher and the selection bar, `foldersOf(id)` for anyone who names one.

Shown or hidden is `AppSettings.showLibraryRail`, and how wide is `libraryRailWidth` — one
line each in `SettingsStore`, restored at launch like every other preference, and deliberately
absent from the preferences panel: they are states the window is in, not decisions to go and
make. ⚠️ The width is dragged from the rail's edge with **pointer events**, like every other
drag in this application — HTML5 drag and drop does not work in this WebView — and the edge is
a `role="slider"` so the arrow keys move it too. It is clamped on the way in _and_ on the
way out (`RAIL_WIDTH`), because a preferences file written by hand is an input like any other.

⚠️ **One frame for the three rails** (`app-rail-frame`, `shared/layout/rail-frame/`): the
width, the background and the edge that drags it, drawn once. It takes a width and its bounds
and emits the new one — it injects nothing — and each rail (`library-tree`, `tools-rail`,
`http-rail`) holds its `<nav>` in it, its own host `display: contents`. Before it, only the
notes' rail could be resized, and HTTP's took `max(width, 240px)`: the rail jumped on the way
in and back on the way out. The `<nav>` keeps the line on its right (`@mixin rail-body`): it
is the element a rail is measured by, and has to be as wide as the frame is told.

**The floor is the tree's own, not the panels'.** It stopped at 220px, and that number had
nothing to do with the rows: `space-editor` and `folder-editor` carry a `min-width` of 240px,
which is what gives a _dropdown_ a width at all. Projected inline between the rows they need no
such thing, so the minimum is handed down as `--editor-min-width` and the rail sets it to `0` —
a custom property, because a rule spelled in the rail's stylesheet is rewritten with the rail's
own `_ngcontent` and can never reach into a component's. The rows inside then **wrap rather than
squeeze**: under about 230px the submit drops below the field. The floor is 160, and so is the
default, the width being remembered like the window's own geometry — the default is a first
launch and nothing else.

**A folder holds folders, so the rail draws them under their parent**, one `ul.folders` a
level, from a recursive `ng-template`: the indent is the nesting. A folder that holds folders
has its twisty; the others keep its column, so the names line up. **Siblings are sorted by name
and have no order of their own**, so a folder dropped on a row always goes _inside_ it, never
before or after; a drop on its space's row brings it back to the top. The move is the rail's
own — `FoldersStore.moveFolder`, recorded for the undo by the rail, since `UndoStore` injects
`BoardStore`, which injects `FoldersStore` — dragged by its row or with `Alt+←` (up a level)
and `Alt+→` (into the folder above it among its siblings). A row it cannot go into — itself,
what it holds, another space — is ringed in red and said, rather than left silent.

⚠️ **The gesture, its landing mark and what it says are the HTTP rail's, not a copy of them.**
`shared/rail/row-drag.ts` is the pointer state machine — a threshold, the click a drag ends
with swallowed, `railRowAt` reading the row under a point from `data-rail-row` and `data-id` —
and `shared/rail/rail-marks.ts` the mark on the row and on what now holds it, and the sentence
for the live region. The look is the `rail-landing` mixin. Each rail keeps only what is its
own: where a drop lands, and what moving means.

**A card on the board can be let go over a row of the rail**, and is filed there at any depth.
The board reads the row under the pointer (`railHovered`, which `BoardStore.railTarget` hands to
the rail to light it), and on release `fileFromRail` files it — staged in the zone that holds
that folder on the board on screen, or off it — and the canvas records the undo.

⚠️ **A row's name is ellipsised by `.node-label`, a box of its own.** `text-overflow` is a
property of a block container and `.node-name` is a flex one, which ignores it outright: the
name was cut mid-letter. Nothing said so for as long as the rail could not be narrow enough to
cut one.

## Managing spaces from the switcher

The space switcher's dropdown has three mutually exclusive states: the menu, the creation
form, and the per-space edit panel (rename + delete). Each **replaces** the menu instead of
nesting inside it — a text field or a `<select>` inside a `role="menu"` is neither valid ARIA
nor navigable the way options are. Escape unwinds one level at a time.

The delete control only appears when another space exists to receive the notes; with a single
space the panel explains why rather than offering a button that could only fail. **It says what
goes before the first click**: `count_space_contents` answers the space's live notes and its
folders when the panel opens, and the panel words them with the refuge chosen — « Ses 12 notes
iront dans « Perso », hors de tout dossier. Ses 2 dossiers partent avec lui. » — since the
folders cascade with the space and nothing undoes it. **Its notes are kept, or put in the trash**
(« Ses notes » : « Les garder » / « Les mettre à la corbeille », `notes::model::HeldNotes`): trashed,
they still go to the refuge, which a restore brings them back into; nothing is erased outside an
explicit emptying of the trash. A folder's panel offers the same choice, counted by
`count_folder_contents` (its live notes and sub-folders, all the way down). Either deletion is
then said through the status notifier, with how many notes went where. Each space
row is a `role="none"` wrapper holding the select button and the `⋯` trigger, so the menu
keeps its direct menuitem children. Arrow-key navigation stays on the select buttons only.

**A space can be pinned, and that is the only order there is to choose.** `spaces.pinned`
(migration 9) hoists it to the head of `list_spaces`, which then orders by name, case aside —
in Rust, since the names are sealed. A `position` column was the alternative and was refused: an
order the user maintains is a second thing to keep consistent on every insert and delete, where
pinning is a boolean and a gesture the application already has. `Space.pinned` carries
`#[serde(default)]`, so an export file written before the column stays readable, and specta
turns that into an optional key — `SpacesRepository` is where it becomes the boolean the model
requires.

## Folders inside a space

A space is one flat pile ordered by when things were typed, which is the right default for
"what was I doing yesterday" and useless for "where do I keep the SQL I wrote about indexing".
A **folder** cuts a space into named, coloured regions, and a note belongs to exactly one or to
none.

`folders.rs` is a feature like any other, with its own model, store and commands. What it
holds is deliberately small:

| Piece                      | Where it lives                                              |
| -------------------------- | ----------------------------------------------------------- |
| name, colour, owning space | the `folders` table — domain, and it travels with an export |
| the folder it is in        | `folders.parent_id`, nullable, in the same space            |
| which folder a note is in  | `notes.folder_id`, nullable, `ON DELETE SET NULL`           |

⚠️ **`ON DELETE SET NULL`, never `CASCADE`.** Deleting a folder must not delete a note. It is
also why `delete_folder` takes no refuge argument where `delete_space(id, targetSpaceId)`
must: what the folder held goes to **its parent** — its notes filed there, its sub-folders each
to a free slot on that board — or loose at the top of the space. That is done in Rust, in one
transaction, before the row goes; `parent_id`'s own `SET NULL` is only a guard. With
`HeldNotes::Trash` the folder takes its whole sub-tree instead: every note under it is trashed,
then the folders are deleted, and the notes' `SET NULL` leaves them to come back loose in the
space.

**A folder holds folders, one tree per space.** Every rule about it is `folders::model::Lineage`,
built from ids and parents alone, so no name is opened to answer one: the sub-tree, the path, the
depth, where a note sits on a board (`Seat`), and what a move may do — never into itself or what
it holds, its whole sub-tree within `MAX_DEPTH` (8, a guard and not a level anyone should reach;
`check_arrival` holds it for a sub-tree coming from another space). A name is unique **among its
siblings**: two folders may each hold a « Perf », as two spaces may. `move_folder` takes the
target space: **into another space**, the folder takes its sub-tree and every note filed in it,
trashed ones included (one left behind would be filed in a folder of another space), in one
transaction, `updated_at` untouched; it is refused only for a name taken among the new siblings
or a tree too deep there. It answers where the folder was — its space, its parent, its zone's
frame and the notes that changed space — which `move_folder_back` puts back, every note filed in
it going back too; the frame is let go of on the way, since a frame is a place on one parent's
board and means nothing on another's. In the rail it is a drop onto another space's row or one of
its folders, pointer only (decided by the owner: `Alt+←/→` stay inside a space); a drop where it
already is says so. `spaces/`
cascades into `folders/`, and that cascade then fires the `SET NULL` — a space's notes reach
their refuge unfiled, which is correct, since a folder of the deleted space no longer exists.

⚠️ **A folder belongs to one space, so a note cannot be filed across one.** `file_many`
narrows to the folder's own space, and `NotePatch::apply` clears `folder_id` whenever
`space_id` moves — otherwise a card would show a chip the space switcher can never reach.
That rule lives in `notes/model.rs`, where a test reaches it without a database.

**The colour is assigned, not chosen.** `FolderColour` is a `closed_enum!` of the five theme
accents, and `create` rotates through them by the number of folders the space already holds,
so two made back to back differ. It is changed afterwards from the switcher's edit panel.
Counted rather than random: a deterministic colour is one a test can assert and a user can
predict. Every consumer reads it through the `folder-hues` mixin as `--folder-hue`, so the
five-colour map exists once.

**Filing is a batch with a command of its own**, not a `NotePatch` field. `file_notes` answers
the `NoteFiling`s it actually changed — which folder each note _left_, `null` for a loose one
— and `file_notes_back` undoes exactly those. That is the shape `move_notes` already has, and
for the same reason: rebuilding the set from the selection would unfile a note the batch never
touched. A note already in the target folder is not reported, so a batch that changed nothing
opens no undo window.

**A card says where a note lives, and the back end is what resolved it** — the deepest folder,
its path from the top of the space on hover (`NoteFolder.path`).
`view::Decorations` fills `DisplayNote.folder` in the same pass as the attachment count and
the global `{{field}}` defaults — one pass that `query_notes`, `board_view` and every
single-note answer run, where there used to be three. `notes::store::decorations` reads the
counters and the globals; which chips a card keeps is the view's: none for the folder opened,
whose breadcrumb names it (`view::keeps_chip`), none for the zone a card sits in on the
board (`BoardView::keep_chips_from_below`) — a card from a sub-folder says which. The front end never joins a `folderId` against a list it
happens to hold. ⚠️ The chip is a **square swatch on a neutral
pill** — never a coloured pill, which is what a tag is. A note with no folder gets no chip at
all: the absence reads on its own, and an "unfiled" chip would soil every loose card.

Filing happens from the selection bar, beside "move to another space"; the same control both
ways, since taking a note out is a filing with no folder. The switcher in the header narrows
the canvas to one folder and is where folders are created, renamed, recoloured and deleted —
the same three-panel shape as the space switcher (see above). It offers no "unfiled" filter
entry, for the reason the chip does not exist: that would be a second way to say the same
thing.

⚠️ **The board geometry is not in any of this.** Where a folder's zone sits, and where a loose
note sits beside it, are local state that must never enter the `Note` or `Folder` models —
`transfer::Bundle` deserialises them itself, so a coordinate stored there would travel in
every export and land on top of the receiving machine's own arrangement.

## The board: the second view of a space

A switch in the header chooses between **Liste** and **Tableau**. The list view is not
replaced and stays the default; the board is another way to look at the same notes, and it
is remembered **per space** — one key each, `devnotes.notes.view.<spaceId>`, so arranging one
space does not switch the others. ⚠️ It is unavailable on "all spaces", where a folder
belongs to no board: the switch disables rather than disappears, and falls back to the list
view.

**The board is a chunk of its own**, behind `@defer (on immediate)` in the canvas: most
sessions never show it. ⚠️ `notes-canvas` imports `CardDrop` with an `import type` of its own —
the compiler defers an import only when every symbol on its line serves the deferred block,
and a shared line kept the board in the page's chunk without a word.

**The board has a query of its own, and it draws one level.** `board_view` answers folders and
positions, not sections — `build_sections` must never learn about a folder. `BoardQuery.rootId`
is the folder whose board it is (`None` for the space's): its **children are the zones**, each
gathering the notes of its whole sub-tree, and what is filed in the root itself is free on its
ground; nothing from outside the root is drawn. No zone is drawn inside a zone — a zone lists its
sub-folders as chips under its title, and opening one is opening that folder's board. It reads the whole space and
marks each note `matches`, because the search, the quick filter and the kind, tag and
language rails all **dim** on the board rather than narrow it. ⚠️ Reflowing the survivors
into a list would throw away the spatial memory the board exists for, which is the one
thing the list view cannot give.

**Cards flow inside a zone and sit freely outside it.** That is the whole geometry:

| What                | Where it is stored                                                          |
| ------------------- | --------------------------------------------------------------------------- |
| a zone's frame      | `folders.x/y/w/h`, nullable — all four move together, on its parent's board |
| a free card's place | `note_positions`, one row per note, on the board of **its own** folder      |
| a card in a zone    | nowhere: it flows, in canvas order                                          |

⚠️ A `note_positions` row means "placed on the board of its own folder" — the space's for a
loose note. `file_many` deletes the row of every note it files, since a place on one board
means nothing on another, and `save_layout` keeps a place only for a note filed in the root of
the board the gesture was made on: one filed elsewhere between the drag and the save would get
back the row `file_many` just dropped. A zone never has two competing notions of where a card is.

**The first layout is materialised, not computed on the fly.** `store::board::geometry`
reads the frames and positions and writes one for anything that has never been laid out, in
a single transaction. ⚠️ A read that writes, deliberately: computing a place without storing
it would let the first drag land next to cards that have no stored place of their own, and
the board would look shuffled at every launch. It is idempotent — the second read of a space
writes nothing — and a folder added later lands in the slot reading order gives it rather
than on top of the first zone, because the arrangement is computed against every zone and
only the missing frames are written. ⚠️ Against the zones **of this board** and its free cards
alone: the frames of folders a level down sit on their own parent's board, and would take a seat
on this one.

The layout rules live in `folders/board.rs`, which imports neither Diesel nor Tauri:
`arrange_zones` flows zones three across, each row clearing the tallest zone above it;
`arrange_loose` flows loose cards four across underneath; `surface` sizes the pannable area
from whatever reaches furthest, never under 960 × 540. ⚠️ That is how far the board **pans**, not how
much of it takes the pointer: `.board-surface` is `min-width` / `min-height: 100%` of the
visible ground, or every gesture stops at the content's edge on a large window while the
dotted ground beyond it looks exactly the same (#320). **Pan only, no zoom** — a zoom is a second thing to persist
and to reset, and full-size cards are what makes panning worth having.

⚠️ A card that has never been placed takes `free_slot_from` — the first seat of that flow nothing
is standing on — and never the seat its index in the list would give it. A note created now
is the most recently updated, so it arrives first and used to be written on top of whichever
card the board's very first read had put there. "Standing on" is a rectangle test against the
placed cards _and_ the zones, not an equality one: a card dragged by hand almost never sits
exactly on a seat, and one half over a seat hides what lands there just as well.

⚠️ **A zone grows to fit and never shrinks.** `store::board::grow_to_fit` runs from
`file_many` and from `restore_filings`, so both ways in are covered and so is the undo — for the
folder filed into **and every folder above it**, since each of their zones gathers it. A
frame is otherwise computed once and never again, which is how a card filed into a full zone
ended up out of sight behind its scrollbar. Rows are counted against the zone's **own** width
(`columns_in`), not the nominal two columns — a zone widened by hand fits more across.
Shrinking was refused: it would move the board under the pointer every time a card is taken
out, and a zone somebody stretched is a zone they chose the size of.

⚠️ **A card's height is the library's, so every geometry call is told it.** A row is
`PreviewLines::card_height()` (120, 140 or 160 px): `BoardQuery::preview_lines` sizes a first
layout and the free grid, and `file_notes`, `file_notes_back`, `delete_folder` and
`arrange_board` take the lines their zones grow by. Nothing moves when the setting changes; loose
cards stored at the old pitch may overlap until « Align » puts them back in rows, which the
setting's hint says.

⚠️ **`columns_in` predicts the browser, so it measures the zone the browser’s way**: the
hairline off, the padding off, the `SCROLLBAR` allowance **not** off. That allowance belongs
to `default_zone_width`, which reserves it so the nominal zone still shows two cards across
when it is too short for them; subtracted from the count as well it made Rust disagree with
the flow. A zone dragged 14px narrower than nominal was told it held one column while
`.zone-body` kept flowing two, and the next card filed in bought a second, empty row — 162px
of dotted board under the cards (#284). Four numbers now live on both sides of that
prediction — the card’s width and height, the gap, the zone’s padding and its hairline —
and `scripts/board-geometry.test.mjs` reads them out of the stylesheets and out of `board.rs`
and fails when one moves alone, because nothing else would: both sides are valid on their
own and the symptom is a band of empty board. It pins `GRID_PX` against the dotted
background it snaps to for the same reason. A zone that holds folders is taller by their row, `ZONE_SUBFOLDERS`, which the sweep reads off
`.zone-children` as well: one line, scrolled sideways and never wrapped, its height fixed — the
list inside scrolls, so that `ring-room` hands its room back without touching the row's.
⚠️ `ZONE_HEADER` is **not** in it and cannot be:
the header’s height is its padding plus wherever the text lands, and no stylesheet says so —
so `19-board-gesture` measures the drawn header against the constant instead.

⚠️ **The hairlines cost height as well as width, and that half bites harder.** `.zone-body`
is the box that scrolls, so a zone one pixel short of its own rows shows a **vertical**
scrollbar, the scrollbar takes a slice off the row, the row wraps, and the taller content
keeps the scrollbar: two cards across become one and nothing gets them back. Measured in the
assembled application, a 374px zone gave its body 335px of client height where two rows need
336 — one pixel, and three cards came out in a single column. `zone_height` and
`MIN_ZONE_HEIGHT` pay for the two hairlines now, and the sweep checks both halves. The same
measurement put the scrollbar at **9px**, not the 18 `SCROLLBAR` reserves; that constant only
ever widens `default_zone_width`, and staying generous there costs a few pixels of board
where being exact would cost a column.

⚠️ **There is no "no folder · N" count any more, and its history is why.** It was drawn
above whichever loose card was highest, and climbed over the zones as soon as one was dragged
up — off the top of the board when the offset went negative. Pinning it to the board's own
corner cured that and bought the opposite: a chip anchored to the corner of a surface that
**pans** sits over whatever the surface puts there, and `arrange_zones` lays the first zone at
`BOARD_MARGIN` — in exactly that corner, so its title read "…s · 2" (#295). Pushing the layout
aside does not hold either: a zone dragged to `x=0` takes the corner back. Moving it into the
header would have worked, and it was built that way first; what the third look said is that a
marker nobody can find a place for is a marker nobody needs — the loose cards **are** the
count, sitting on the background where a filed one cannot be. Deleted rather than relocated
a third time.

⚠️ The board's decorations carry **no** folder chips: a chip naming the zone a card already
sits in is noise, and a loose card has no folder to name. The card component is
the same one the canvas draws, so it renders no chip simply because `folder` is `None`.

On the front end, `notes/canvas/` is the region and the two views are alternatives inside
it — `note-section/` for the list view, `board/` for the board, and `note-card/` risen to
their nearest common ancestor. ⚠️ The region keeps the `canvas` test hook whichever view
fills it: it is the address on screen, and the e2e helpers wait on it.

## Arranging the board

⚠️ **HTML5 drag and drop does not work in this WebView and cannot be turned on.**
`dragDropEnabled` has to stay `true` for the native file drop that feeds attachments, which
is exactly what stops the WebView from ever seeing `dragstart` and `drop`. Every gesture on
the board is therefore pointer events — `pointerdown` + `setPointerCapture` +
`pointermove` + `pointerup` — as checklist reordering already is.

Four gestures, one state machine (`board.component.ts`), and the arithmetic in plain
functions next to it (`board-gesture.ts`, which has no signals and no DOM):

| Gesture       | Started from         | Ends as                                     |
| ------------- | -------------------- | ------------------------------------------- |
| move a card   | anywhere on the card | `file_notes` — the zone under it, or `null` |
| move a zone   | the header's ⠿ grip  | a frame in the layout batch                 |
| resize a zone | the corner handle    | a frame in the layout batch                 |
| draw a zone   | the empty background | a folder, named on the spot, at that frame  |

**The card is its own handle.** There used to be a ⠿ grip in its corner, on the grounds that a
drag started on the card "would have to swallow its own click" — but pointer events already
tell the two apart by the distance travelled, so swallowing that click is one flag, not a
design. ⚠️ `onCardActivated` drops exactly the click a committed drag leaves behind, and
clears the flag on the next press: an abandoned drag must not eat a later click. ⚠️ A press on
one of the card's own controls (`isCardControl` — the tick, the copy, the ⋯, a checklist item)
starts nothing, because it is aimed at that control.

The grip's real cost was where it sat: in the corner the selection tick occupies, drawn over
it with a higher `z-index`, taking every pointer meant for it. The zone's own grip stays — a
zone has no click of its own to tell a drag from.

⚠️ **The gesture commits on `pointerup` and nowhere else.** A drag that never travelled
past `DRAG_THRESHOLD_PX` writes nothing — it was a click — and `pointercancel` throws the
whole thing away rather than leaving a card at coordinates nobody chose.

**A card being dragged is drawn on the surface, wherever it was grabbed from.** A loose card
has a position of its own, so `positionOf` simply moves it. ⚠️ A **filed** card has none — it
flows inside its zone — so a drag out of one used to carry nothing at all: the seat faded and
the pointer held empty air, with only the zone lighting up underneath. `travelling` draws that
card as a ghost at the pointer, transparent to it (the surface below is what decides where it
lands), starting from the seat `CardGrab` measured so it keeps its grab offset. The seat stays,
faded, until the pointer lifts: the drop can still be cancelled, and a hole opening mid-drag
would reflow the zone under the pointer.

**Moving a zone carries its notes, and resizing one captures and releases nothing.** Both
fall out of the flow rather than being coded: a filed card has no coordinates, so it is
carried by its zone for free, and a stretched frame has nothing to capture. ⚠️ Unreal's own
rule — a comment box owns whatever it overlaps — was considered and refused: it silently
refiles notes the day a frame is stretched. **Membership comes from the drop, in both
directions, and from nothing else.**

**Everything lands on the grid.** The surface draws a 20px dotted lattice and every gesture snaps to it (`GRID_PX`), so two zones dropped roughly side by side come out exactly aligned instead of three pixels off. The rounding lives in the three arithmetic functions and nowhere else: ⚠️ both corners of a drawn band are snapped rather than its size — rounding a width would leave the far edge between two dots whenever the near one moved — and a resize is snapped **before** it is clamped, because the minimum is `folders::board`'s and is not a multiple of the grid. ⚠️ Snapping cannot turn a click into a move: nothing is computed until the pointer has passed `DRAG_THRESHOLD_PX`, and a stored position is left alone until something is actually dragged.

**One write per gesture.** `BoardStore` stages what moved and writes it behind a 400 ms
debounce as a single `save_board_layout`, one transaction. ⚠️ The staged geometry is laid
_over_ the view rather than written into it, and it is let go of when **a view comes back
carrying it** — never when the write returns. `reload()` only _asks_: the view still on
screen is the one read before the drag, so clearing on the write uncovered it for a whole
round trip and the card was drawn back where it came from before settling. The two staged
maps are `linkedSignal`s sourced on the view, so a place the view agrees with is dropped and
anything else stays; a place the view says nothing about is **kept**, since a card dropped a
moment ago is exactly what the overlay is for. A failed write keeps the overlay too —
dropping it would snap every card back with nothing on screen saying why.

**There are three of those maps, and the third was the one missing.** A frame, a place —
and a **membership**: which folder a drop decided a card is in. Without it a card dropped
into a zone was drawn again in `loose`, at the place the last view gave it, until
`file_notes` returned and the reload landed; one dropped out snapped back into its zone for
exactly as long. `zones()` and `loose()` therefore repartition every card the view carries
rather than reading the view’s own two lists, and `sittingIn` asks `has` and not `??`,
because `null` is a value here — it is the background, and a staged `null` coalesced away is
a card that never leaves its zone. ⚠️ One difference from the other two, deliberate: a
**refused** file is dropped where a refused place is kept. A place the server would not take
is worth leaving on screen with a banner beside it; a membership it would not take is a lie
about which folder a note is in.

⚠️ `save_board_layout` skips a card that has been filed since the drag: a position row
means "this note is loose", and writing one back would undo what `file_many` just did.

**The keyboard twin is not optional**, and it is the path that already existed: tick cards
with `X`, then "Déplacer vers…" in the selection bar. The gesture adds to it; it does not
replace it.

**A right-button drag sweeps a selection band; the left one still draws a folder.** The
existing gesture does not move — it is the one that _creates_ something, and it had the
background first. ⚠️ Two things that settles and one it opened:

- **Zones are not selectable.** A band picks up cards only, so "delete the selection"
  cannot mean two different things. A zone keeps its own gestures — move, resize, its ⋯
  menu — and selecting a whole folder's notes is `checkFolder`'s job, from that menu.
- The existing selection bar acts on the result, so move / file / tag / copy / delete come
  for free, and `Ctrl+click` already added to a selection on both views.
- ⚠️ **The application has no context menu anywhere**, so `contextmenu` is suppressed on
  the **whole board** — without that, the browser's own menu opens at the end of every
  sweep, right where the pointer was lifted. The surface alone was not enough: the event
  goes to whatever is under the pointer when the button comes up, and pointer capture does
  not retarget it, so a sweep ending past the surface, over the tidy control or over the
  header opened it anyway (#321). A right-button press therefore arms a one-shot guard on
  `document`, released by the menu it swallows or by the next press anywhere — so a text
  field's own menu still opens afterwards. A right _click_ that never travels does nothing,
  as it did before.

⚠️ The band is the one gesture that runs while `editable` is false: it writes nothing to
the board, it only ticks what is already drawn. And ⚠️ which cards it swept is **measured
off the screen**, not computed — a card filed into a zone _flows_ and has no coordinates of
its own, so there is nothing in the model to test a rectangle against. `overlaps` is the
arithmetic, half-open on the far edges like `contains`, and touching is enough.

**A selection is resolved against whichever view is drawing the cards.**
`NoteSelectionStore.onScreen` reads `BoardStore.visibleNotes` while the board is showing
and `NotesQueryStore.visibleNotes` otherwise, and the ticks, the range and the keyboard
focus all go through it. ⚠️ The board **dims** where the canvas **narrows**, so a card the
search filtered out of the list view is still drawn on the board and still filed in its
folder — resolved against the canvas it left the selection the instant it was ticked, and
the bar said nothing was selected.

`checkFolder(folderId)` ticks every note on screen filed there, which is one rule serving
both surfaces: on the board it is the zone's cards, dimmed ones included; inside an opened
folder the whole view is that folder's contents anyway. It is offered by `folder-editor`,
so it lives once beside rename, recolour and delete — ⚠️ behind `selectableCount`, which
the zone menu and the breadcrumb pass and the **switcher** does not: the switcher lists
folders you are not in, and selecting the notes of one of those is a gesture with no visible
result. The entry names its count rather than saying "all".

⚠️ `BoardStore.isShowing` is `isBoard() && no folder open`, and it is the one place that
predicate is written. The inside of a folder is a flat grid, not a board, so an open folder
takes the canvas back whatever the switch says — and that condition had already been copied
into the page template, the page class and the canvas keyboard.

**Tidying up is the same two rules, run again — and it is two gestures, not one.**
`arrange_board` takes a `BoardScope`, because a single control confused two very different
things. What goes to pieces on a board is the cards **outside** the zones, and they cost
nothing to redo; a zone somebody positioned and sized by hand is the only manual work the
board holds. One button did both, so the click that repaired the cheap half destroyed the
expensive one — which is what stops anyone pressing it a second time.

- `looseCards` flows the unfiled cards under the zones **as they stand**
  (`arrange_loose_cards`, whose `zones` comes back empty). Often, and nothing anybody
  chose is lost — so it is the corner click, and the one with a key (`A`, in
  `CANVAS_KEYS`, which is also what puts it in the shortcuts sheet).
- `everything` adds `arrange_zones`: zones back in `created_at` order, three across,
  each at the height its contents need. Rarely, and it overwrites every frame set by hand —
  so it sits a notch further, behind the control's chevron, labelled with what it will
  touch (`Réorganiser 2 dossiers et 2 cartes`) rather than with a warning. That is the
  shape the tag manager and emptying the trash already use: name what you touch before
  touching it. A ghost preview on hover was refused — a second layout engine on the front
  for a tooltip.

⚠️ The command answers a `BoardArrangement`: `moved`, and the layout it **replaced**. The
new one arrives with the reload the front end does anyway, and this is the only moment the
old one still exists. `save_board_layout` — the command a drag writes through — puts it back,
and the record is the fourth branch of `Reversible`. ⚠️ `moved` counts what came out somewhere other than where it
went in, never what was placed: a board already in order opens no undo window, because
`openUndoWindow` refuses a count of zero. A zone the board had never laid out is left out
of `previous` entirely — it had no place to go back to, and inventing one on the undo would
put it somewhere nobody chose.

⚠️ **The board pans home afterwards, and that is not a nicety.** The pan is a native scroll
on `.board` and nothing else resets it, so an arrangement that lands everything back at
the top left while the user is panned to the right produces its result **off screen**: empty
dotted ground under a banner announcing success, which is indistinguishable from an erasure.
`BoardStore` bumps `arrangements`, the component watches it and scrolls to the origin —
remembering where it was, because undoing puts the board back at the coordinates it was
dragged to while the pan is now at that origin, which is the same defect from the other end
(`restorations` is the counter for that half). Counters and not booleans: two arrangements
running have to pan twice.

⚠️ `BoardStore.arrange` also drops both staged maps rather than letting them expire. Every
place a gesture had staged has just been overwritten, and keeping the overlay would draw the
cards back where the drag left them until a view happened to agree. The undo window is
opened by `NoteBatchStore.arrangeBoard`: `UndoStore` injects `BoardStore` to put an
arrangement back, so the board cannot reach the undo itself.

## Descending into a folder

A space shows its folders; a folder shows its notes. **Choosing a folder is opening it** —
there is one piece of state, `FoldersStore.activeFolderId`, whether it was chosen from the
switcher or by clicking a zone title on the board.

While one is open, the space switcher, the view switch and the folder switcher all give way
to a `SQL / ● Perf` breadcrumb: from inside a folder there is one place to go, and it is
back. Leaving restores whichever view you came from, because the board's own mode is never
touched.

**A folder that holds folders opens on a board of its own; one that holds none is a flat
grid**, as every folder was before nesting: sorted by the fact of being there, with nothing to
draw. `BoardStore.root` is the open folder when it holds folders (`FoldersStore.activeHasChildren`),
and the board then draws its sub-folders as zones and its own notes as free cards. In the list
view an open folder is the flat grid of **its whole sub-tree** — the zone's rule — read in Rust:
`fetch` filters on `folder_id IN` the sub-tree, bound up to `BIND_AT_MOST` and kept after the
read past it. The breadcrumb reads the path, `Space / ● Base › ● Perf`, each step a level up.

**It is a flat grid, and that is decided in Rust.** `notes::view::build` counts an opened
folder as filtering, so the view comes back as a single `results` section. ⚠️
`build_sections` still knows nothing about a folder — this is the only place the two meet,
and the list view's own sections are untouched, because nothing sends a `folder_id` unless
a folder has actually been opened.

**A note created here arrives already filed.** That and a drop on the board are the only two
places that file a new note. ⚠️ The palette deliberately does not: it is used
mid-task from another application, and a decision there would sit in the fastest path in the
product.

**Escape falls through**, in this order: the selection, then the search and the facets, then
up a level of folders (`FoldersStore.goUp`), and out at the top. Leaving is the biggest of the
three, so it goes last, and a step at a time. ⚠️ The middle rung
asks `hasUserFilters` and not `isFiltering` — the latter is the _view's_ answer and is true
inside an opened folder, so Escape would clear a search that is not there and never fall
through.

**The folder's actions live in one component, and it performs them.** `folder-editor/`
holds the rename, the palette, a new sub-folder and the delete and calls `FoldersStore`
itself; the switcher, the breadcrumb, the rail and the zone menu on the board all project it,
and hear only `finished`, to close whatever they opened it from. The rail alone also hears
`created`, to open the parent and mark the new row. A sub-folder is made in its parent's
space, which the rail offers whether or not it is the space open. `space-editor/` is its twin over
`SpacesStore`, and the page binds none of their events. Deleting from the breadcrumb goes back a level, to the
parent that now holds what it held — `FoldersStore.deleteFolder` opens the parent.

## A folder travels; its coordinates do not

The folder is part of what a note is. Where its zone sat on a board is not.

**Out.** `Bundle` gains the folders actually cited, beside the spaces it already carries,
and each note carries its `folderId`. Only the cited ones travel, **with the folders above
them**, for the same reason only the cited spaces do: exporting one space should not recreate a
whole tree on the other side, and a folder without its parents would land at the top. A folder
carries `parentId` with the same `#[serde(default)]`: an older file reads flat.
⚠️ `#[serde(default)]` on both new fields, exactly as `kind` and `items` carry it — an
export written before folders must stay readable, and there is **no `FORMAT_VERSION` bump**
because such a file still parses.

⚠️ **No coordinates, and nothing had to be stripped to achieve that.** `Folder` carries no
geometry: where a zone sits lives in columns only the board's own query reads. That is the
whole reason the geometry was kept off the model in the first place, and a test reads the
written file to prove no `x` ever reaches it.

**In.** A folder is matched **by name under the same parent in the destination space**,
case-insensitively, and created when absent — the rule spaces already follow. Spaces are merged
first, because a folder needs its space to exist, and parents before their children, whatever
order the file wrote them in. What a file cannot hold degrades rather than fails: a parent it
does not carry, a cycle, a tree past `MAX_DEPTH` — that folder lands at the top.

⚠️ A note's `folderId` is the _sending_ library's, so it is remapped, and **dropped when the
file did not carry the folder**: a dangling id would be refused by the foreign key, losing
the whole import over a note that is merely unfiled. A folder whose space did not make it is
dropped for the same reason its notes were.

`ImportReport` gains `foldersCreated` next to `spacesCreated`, and a library that arrived
arranged says so — every library operation reports, including when it changed nothing.

⚠️ **An attachment's id is remapped too, and for a harder reason than a folder's.** It is
half of `attachments::model::stored_name`, which is joined onto the attachments directory to
decide a write path — and also handed to the sweeps that delete. An id read out of a file is
whatever the file said: a record claiming `../vault` made the import overwrite the wrapped
master key with bytes the file chose, and report success, locking the library for good. Two
things hold it now, and the second is what matters:

- `restore_attachments` gives every incoming record a fresh id before it writes. ⚠️ The
  bytes are taken from the archive **first**, since the archive is keyed by the _sending_
  library's `stored_name`.
- `stored_name` itself cannot return a traversing path any more. The id half contributes
  only `[A-Za-z0-9-_]`, the extension half was already filtered, so the result is always one
  path component — whoever calls it, with whatever. The guard belongs in the model and not
  at the import, because once a poisoned id is in the database every other
  `directory.join(attachment.stored_name())` inherits it.

## The board, drawn

The List/Board switch is remembered per space in the library's preferences
(`devnotes.notes.view.<spaceId>`, `state::board::Mode`), and disabled on « all spaces », which
has no zones. `AppState::board_place` is the one place that says whether the board is on screen:
the space's, or the open folder's when it holds folders — one that holds none is the flat grid,
whatever the switch says. `state::board::BoardState` is a `QueryCell` over `board_view`, with
the list's criteria (`notes_query::Criteria`) among its parameters: the board reads the whole
space and dims, it never narrows. While it shows, the selection, the arrows (zone by zone, then
the ground, one step at a time) and the search's count read the board's cards, dimmed ones
included, and so does the header's selection.

`notes::canvas::board` draws it: a dotted ground (`GRID_PX`) that pans both ways and never
zooms, at least as large as what is seen, so past the content's edge it still takes the pointer;
zones from their stored frames (`board::zone`), the same card as the list's, full size, and the
loose cards where they were left. Only what crosses the viewport is drawn — zones and loose cards
by their rectangle, a zone's cards by the rows its body shows — and every card's `Ui` is salted
with its note's id, so what scrolls in and out moves no other id. ⚠️ A zone's cards flow in the
columns `folders::board::columns_in` counts: the Rust that sizes a zone is the Rust that lays it
out, and egui's scroll bars float over the body rather than taking a slice of the row, so the
reference's one-pixel wrap cannot happen. A zone's title and its sub-folders' chips open their
folder; its ⋯ opens the folder's panel, the rail's.

What the criteria leave out is drawn at a third of its opacity in its seat
(`board::seated`), never reflowed, and the seat node says it disabled, which is what the e2e
reads. A gesture's result is staged in `BoardState` and laid over the view — a zone's frame, a
loose card's place — then written behind `LAYOUT_SAVE_DEBOUNCE` (400 ms, a deadline in egui's
time) as one `save_board_layout`. ⚠️ The overlay is let go of when a view carries the same
value, never when the write returns (the view still drawn then is the one read before the
gesture); a failed write keeps it. The tidy control floats in the ground's corner
(`board::tidy`): « Aligner » (and `A`) flows the loose cards, its chevron offers « Réorganiser
N dossiers et M cartes », and the arrangement answered is `Reversible::Arrangement`, offered by
the undo bar and put back through `save_board_layout`. The ground pans home after an
arrangement and back after its undo: `BoardState::pans` counts both, and the drawing forces the
`ScrollArea`'s offset once per new count.

The four gestures are pointer drags read by `board::Hand`, never egui's drag and drop: a card is
its own handle (its seat senses the drag, the card under it the click, and egui gives each to
its own, so a card dragged is never also opened), a zone moves by its header's grip and resizes
by its corner, the left button on the empty ground draws a folder, and the right button anywhere
sweeps a selection over the cards drawn this frame. The arithmetic is `board::gesture`, egui-free:
nothing moves before the pointer travels 4 px, everything lands on `GRID_PX` (20 px, the
dotted lattice), a drawn band snaps both corners and a resize snaps before it clamps to
`folders::board`'s minimum. ⚠️ The pointer is read before anything is drawn (`track`) and the
gesture commits on release alone (`follow`), as one `notes::BoardGesture`: a drop files through
`file_notes` — the zone under the card's corner, or the board's root on the ground — and is staged
in `BoardState` so the card is drawn in its new home at once; a membership refused is let go of
where a refused place is kept. A filed card dragged out leaves its seat faded and travels as a
ghost on a layer above the board; the zone it would land in says so. A drawn band opens the
folder-name prompt, and the folder made gets its frame written straight through. The keyboard
twins: a focused grip or corner moves or resizes the zone a dot per arrow; a card is filed from
the selection bar; a folder is made from the rail. A zone's ⋯ ticks its every card, dimmed ones
included.
