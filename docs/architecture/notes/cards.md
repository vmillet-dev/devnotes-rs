# Cards and lists

How the notes are listed: the state behind the canvas, the sections, a card, the header, the
editor beside the cards, the selection, the undo, the trash and the canvas's keys.
[Home](../README.md)

**In short**

- The canvas draws the core's `NotesView` and decides nothing: sections, order, counts and what
  a card's footer says are the core's.
- A list carries previews; a note opened is always read whole by id.
- Writes are not optimistic: persist, adopt the answer, bump the `Revision`.
- A card is two layers: a click surface under it, its controls over it.
- The canvas's keys are one table (`notes::canvas::shortcuts::CANVAS`).

## State

`ui::state` holds what the interface remembers between frames (→ "State between frames"). The
notes are held by modules split by the question they answer:

| Module              | Answers                                                          |
| ------------------- | ---------------------------------------------------------------- |
| `notes_query`       | which notes the canvas shows: a `QueryCell` over `query_notes`   |
| `selection`         | what is ticked, and the card a first `Delete` armed              |
| `editor`            | the note open, read whole by id, and its draft                   |
| `notes`             | the notes' one writer: create, patch, delete                     |
| `board`             | which view a space is looked at in, and what the board draws     |
| `undo`              | the last write that can be put back, and its bar                 |
| `spaces`, `folders` | the library's spaces and folders, and which one narrows the view |

Beside them, one module a screen or job: `trash` (loaded when its panel opens), `tags`,
`transfer`, `palette`, `attachments`, `placeholder_fill`, `note_revisions`, `formatting`,
`calc_sheets`, `drawing_pictures`, `explored`, `libraries`, `backups`, `security`, `help`,
`tools`, `http/`.

`notes_query` holds the **query** — search, quick filter, facets, arrangement — and the
`NotesView` the core answered. It filters, sorts and groups nothing.

- **The search is debounced** (`motion::TYPING`, 150 ms, a deadline in egui's time): a burst of
  keys asks once.
- **The last view stays while the next loads**, and after an error: a keystroke never blanks the
  canvas. One query in flight, the latest waiting.
- **Its parameters are compared by value**: the space, the folder, the **local day** (midnight
  asks again, through `request_repaint_after`; a clock tick does not), the `Revision`, and how far
  the index has filled.
- **The space is a filter, not a label**: `None` is « all spaces », a choice; an id no space
  answers reads as `None`. The space scopes the facets too.

Rules of the house:

- **Writes are not optimistic.** A write persists, its answer is adopted, and the `Revision` is
  bumped, so the list and the board ask again together; a failure is said by `ErrorNotifier`.
- **One function writes a note's fields** (`state::notes`, with a `NotePatch` whose `None` is
  « untouched »); closing the editor on an untouched note writes nothing.
- **Ids, instants and normalisation come from the core**; time from the injectable clock.
- **The board dims where the list narrows**: a gesture resolves its note through the view on
  screen.

## Display sections

Sections are built in Rust (`notes::view`) and arrive ready to draw, in order, none dropped.

- **Exhaustive**: apart from the pinned, each note falls in exactly one of `today`, `week`,
  `older`; a note in no section would be unreachable. The `week` section is always there: it
  holds the « paste or create » card.
- **A search, a facet or an opened folder makes one flat `results` section**: results spread over
  dates would hide matches at the bottom. A quick filter (pinned, untriaged) does not.
- `build_sections` takes `Option<bool>`: `None` for the dated sections, `Some(ghost)` for the flat
  list, `ghost` saying whether a note can be **created** there — inside a folder yes, a search no.
- **Day boundaries are local**: the query carries `tz_offset_minutes` with `now`.
- A section's key is its translation key (`sections.<key>`): no label comes from the core.

## What a card's footer shows

Which date or context a card shows is a **product rule**, decided in `notes::model`
(`NoteFooter`):

| Variant   | When                              | Drawn as                       |
| --------- | --------------------------------- | ------------------------------ |
| `Expiry`  | the note has a deadline           | the time left, red when near   |
| `Source`  | it has a context                  | the context                    |
| `Created` | the list is sorted by creation    | the age since it was made      |
| `Age`     | everything else                   | the age since the last edit    |

The dated variants carry a **date, not a label**: the interface formats it, so « 4 min ago » ages
on screen. `expiring_soon` comes with it, from one threshold (`expires_soon`).

**« Untriaged » is a note with a deadline**: what the quick filter selects and the ⏳ badge shows,
all hung on `lifecycle`. The deadline is set from the editor's date field and stored as the **end
of the local day** (`end_of_local_day`), so a note dated today is not expired the moment it is set.

## A list sends previews, and the body is read by id

A card shows each body cut to its room — `PREVIEW_LINES` lines and at most `PREVIEW_CHARS`
characters (a minified file is one line) — and says so (`truncated`). `query_notes` sends no copy:
its sections hold `view::Card`s, the index's own entries with the quote a search found, and
`NotesView::display(card)` computes what one card draws for the cards on screen only. The cut is
the **last** pass: the fields, the matching and the quote read the whole body first.

⚠️ **A note from a list is never edited.** The editor reads the note with `get_note`, every time:
a draft seeded from a preview would write its first lines back over the body. A copy or a fill
from a card reads the note whole first; a list has no body and copies its `copy_text`.

## A card is two layers

A card's click surface (`note-card-open`, which carries the keyboard focus and the accessible
name) is the **lower** layer; its controls are drawn over it, each taking its own clicks. A card
decides nothing about its note: it draws the core's `DisplayNote` (`canvas::card`).

A card reads like a small window — **a title bar, a preview, a status line**:

| Band                                   | Holds                                                                                                |
| -------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| title bar (28 px, `card::bands::top`)  | the selection box (first, dim at rest), the kind's icon (`notes::ui::kind_icon`), a snippet's format (`format_label`), the title, the priority's bars, the pin |
| preview                                | by kind: a snippet's lines (its `{{fields}}` marked), a Note's outline, a list's progress and open tasks (tickable), a sheet's last results, a drawing's picture |
| status line (22 px, `card::bands::bottom`) | where the note is (folder, space), ⚡ and the fields, 📎 and the attachments, the short date; red with its two keys while a deletion is armed |

- **The preview is whole lines, the library's count**: 3, 4 or 5 (`notes.previewLines`,
  `folders::board::PreviewLines`), making the card 120, 140 or 160 px, a multiple of the board's
  20 px grid. The core still sends five lines; the card clips.
- A card shows no tag; an untitled note writes no « Untitled » (its accessible name says it).
- ⚠️ **The selection box is allocated on every frame**, shown or not: a widget that comes and goes
  moves the ids of every one after it.
- **Under the pointer a pill hangs over the card's bottom edge** (`canvas::card::actions`): copy
  (or ⚡ for a snippet with fields) and the ⋯ menu. ⚠️ It is drawn in the card's layer, after the
  click surface: in an area above it, clicks went through to the card.
- **The ⋯ menu is the complete one**: open, pin, priority ›, copy, duplicate, file into a folder,
  move to another space, delete in two clicks. **Duplicate is Rust's** (`duplicate_note`): the
  note, its tags, items, field values and attachments under new ids, not pinned, dated now, its
  history left with the original; the « (copy) » title comes from the interface. ⚠️ Filing and
  moving are batches of one (`file_notes`, `move_notes`), so the undo puts back exactly what moved.
- **Ticking a task from its card** is one write, not a trip through the editor.

## The notes header

`notes::header` asks, and `NotesQueryState` holds what it asked: the search as typed and the one
asked of the core, the quick filter (all, pinned, untriaged), the arrangement (→ "Order,
grouping and facets"), the List/Board switch. `Ctrl+K` is the area's key (`keys::NOTES`).

- **One row while every control holds in it, two on purpose past that** (`notes::header::layout`):
  above, where one is (the rail, the trash, the space, the view, the folder, « New note »); below,
  how one looks (the search, the quick filter, the order, the filters). Floors decide, not the
  widths drawn, which differ between one row and two. The search gives way first, then the
  switchers' names.
- **The facets** are a band under it (→ "Order, grouping and facets"). A facet menu takes the
  arrows (`walk`), which the canvas would otherwise read as moving its cards; a second Escape
  clears the search and every group together.
- **The tag manager** (`notes::overlays::tag_manager`, `state::tags`), from the tags' « Manage »:
  rename (a merge when the name exists or several are ticked) or delete. Nothing runs before the
  core has counted the notes it touches (`count_notes_tagged`); the confirmation takes the
  actions' place.
- The trash and the rail's toggle are icons in the header; with the rail put away, the space and
  folder switchers take its place (`notes::panel`), and an open folder's breadcrumb replaces them.
- ⚠️ The central panel has no margin of its own: egui's 8 px cost the header its one row at the
  window's default width.

## The notes canvas

The list view is `notes::canvas`. `canvas::rows::Rows` flattens the view into rows of one height —
a section's heading, then its cards a row at a time — with the column count of an auto-filled
grid (220 px at least) and the library's card height. Only the rows crossing the viewport are
drawn (`ScrollArea::show_viewport`): of 30 000 notes, a screenful.

- The cell after a section's last card is its « paste or create » card when the core says so.
- The region says loading, nothing found (`canvas-no-results`, when `NotesView::offers_creation`
  says no section keeps the create card) or a failure with its retry (`canvas-retry`, which bumps
  the revision). An empty folder or space is a place to create in, and opens its documentation
  page from its empty state.
- **Copying a note with `{{fields}}`** — ⚡ or `C` — opens the fields form
  (`notes::overlays::placeholder_form`, `state::placeholder_fill`): one row a field, seeded with
  the stored values, a default shown as a hint, the first empty field focused. « Copy filled » asks
  the core (`fill_placeholders`: typed, else global, else the text's default) and keeps the values
  (`set_placeholder_values`, which leaves `updated_at`).

### The editor beside the cards

A card's click opens the editor (`notes::overlays::editor`, `state::editor`) **in a panel beside
the cards**, both under the area's header: 45 % of the area, 460 to 760 px
(`notes::beside_the_cards`) until its edge is moved (`editorPanelWidth`), always leaving two
columns of cards, drawn and clickable, the open one lit.

- **Expanded** (`editorFullscreen`), or in a window too narrow for two columns, it takes the cards'
  zone, the notes header staying above. Expanded, each kind has its layout
  (`overlays::editor::expanded`): a toolbar, the body, and a **details column** (space › folder,
  kind, context, tags, priority, deadline, attachments, the history; « Details », `editorDetails`)
  that gives way where the body would be left under 720 px.
- ⚠️ **What the editor opens next waits for the note open to close** (`AppState::editor_next`): a
  card clicked, a new note, J or K, the palette's choice — each goes through the closing path
  first, which writes the drafts. Opening straight away lost what was being typed.
- **J and K** (`keys::EDITOR`) step to the card after or before, in the order shown
  (`AppState::on_screen`). **F2** goes to the title; a new note's title takes the focus.
- **Escape steps back**: out of the field first, then out of full screen, then closed. ⚠️ egui drops
  the focus on Escape before the frame is drawn, so the editor remembers whether a field had it.
- **The note is read whole by id** through a `QueryCell` keyed on the revision, so a pin or an undo
  made anywhere shows at once. Title, context, body and the tag being typed are drafts keyed on the
  opening, written when typing rests, when a field is left and on every closing path
  (`Edit::changed_from` drops a field that did not move) (→ "Creating a note writes nothing").
- ⚠️ The split between cards and panel is on a whole point: on a fraction the header's measure of
  itself drifted each frame. The panel keeps its place while the next note is read.

## Selection, undo and the trash

**Several notes are ticked** (`state::selection`): `Ctrl`-click or the card's box toggles one,
`Shift`-click ticks a range from the card focused before, `X` toggles the focused card. While any
is ticked, the batch commands stand in the header in the search's place
(`notes::header::selection`), so the cards neither move nor hide: move to a space, file into a
folder or out, add a tag, pin, delete in two clicks, and « … » for a priority, a tag removed, the
copy and whatever the width left out. A batch acts on the ticked notes still on screen, in one
call (→ "Multiple selection and bulk actions").

**Every write of the canvas answers what it changed** as an `api::undo::Reversible`, and
`state::undo::UndoState` records the last one: the undo bar (`notes::overlays::undo_bar`) offers
it for `UNDO_WINDOW` (8 s), above the editor's modal; `Ctrl+Z` reads the record after the bar is
gone. ⚠️ `Ctrl+Z` is never both histories: the canvas's keys stand aside while a field is typed
into or the editor is open.

**The trash panel** (`notes::overlays::trash_panel`, `state::trash`) is loaded when it opens and
searched after the same pause; each restore, purge or emptying bumps the revision. Its rows are
all as tall, so it draws only those in view, and it is as tall from its first frame as it will be:
grown from the last frame, it crept up the screen under the pointer (→ "The trash, and undoing a
deletion").

**A drawing's picture is never in the list**: the card asks for it by `Stamp` (id, `updated_at`
and the paper of the theme shown) the first time it is drawn; `state::drawing_pictures::Thumbnails` reads it on the
db queue, decodes it on `compute`, uploads it once and keeps the last 256, in `LibraryCaches`.

## The canvas keyboard

`notes::canvas::shortcuts::CANVAS` is one table, read by `keys::dispatch` after the focused widget,
above the application's and below the notes area's, never while a text field has the focus (⚠️
known by its asking for an input method, not by `egui_wants_keyboard_input`, which is true for a
focused button too). The sheet and the preferences read the same table.

| Keys                         | Do                                                                 |
| ---------------------------- | ------------------------------------------------------------------ |
| arrows                       | move the focus (`canvas::grid::neighbour`, from the core's sections and the column count last laid out; an edge stops, never wraps) |
| Enter                        | open (the card's own button)                                       |
| `Ctrl+N`, `Ctrl+Shift+N/L/M/D` | a new snippet, Note, list, sheet, drawing                       |
| `C`, `P`, `X`, `0`…`4`       | copy (as the card's own control does), pin, tick, a priority       |
| `Delete` (or Backspace)      | arms the card, whose status line says how to finish; a second press trashes it |
| `A`                          | aligns the board                                                    |
| `Ctrl+Z`                     | undoes the last write                                               |
| Escape                       | steps back: what is armed, the undo bar, the selection, the search, up a folder |

The movable ones are moved in the preferences (→ "Shortcuts: two vocabularies, two storage
paths"). A card asked to take the focus is scrolled to first.
