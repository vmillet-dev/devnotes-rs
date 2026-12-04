# Cards and lists

How the notes are listed: the state behind the canvas, its sections, a card and its menu, the header row, the canvas and its keyboard. [Home](../README.md)

## State

`ui::state` holds what the interface remembers between frames, one module per subject, all
fields of `AppState` (→ "State between frames" for `QueryCell`, `Revision` and `LibraryCaches`).
The notes are held by modules split by the question they answer:

| Module              | Answers                                                          |
| ------------------- | ---------------------------------------------------------------- |
| `notes_query`       | which notes the canvas shows: a `QueryCell` over `query_notes`   |
| `selection`         | what is ticked, and the card a first `Delete` armed              |
| `editor`            | the note open, read whole by id, and its draft                   |
| `notes`             | the notes' one writer: create, patch, delete                     |
| `board`             | which view a space is looked at in, and what the board draws     |
| `undo`              | the last write that can be put back, and its bar                 |
| `spaces`, `folders` | the library's spaces and folders, and which one narrows the view |

Beside them, one module per screen or job that is not the canvas: `trash` (loaded when its panel
opens, not by a permanent query), `tags` (global management: nothing runs before the core has
counted what it touches), `transfer` (import, export and share, each reporting), `palette`,
`attachments`, `placeholder_fill`, `note_revisions`, `formatting`, `calc_sheets`,
`drawing_pictures`, `explored`, `libraries`, `backups`, `security`, `help`, `tools`, `http/`.

`notes_query` holds the **query** — search text, quick filter, tags, languages — and the
`NotesView` the core answered. It does no filtering, sorting or grouping: those are
`query_notes`'s, and everything the canvas draws is read from the view.

- **The search is debounced** (`DEBOUNCE`, 150 ms): the field takes every keystroke, the query
  is asked once the typing pauses.
- **The last view stays while the next loads**, and after an error: a keystroke never blanks the
  canvas. One query in flight, the latest waiting — a burst asks the one in flight and the
  newest, never one per pause (the core computes a query to its end once asked).
- **Its parameters are compared by value**, and they include the local **day**, not the instant:
  a clock tick asks nothing again; midnight does, through `request_repaint_after`.
- **The space is a filter, not a label.** `None` means « all spaces » and is a choice, not a
  loading state; an id matching no known space falls back to `None`. The space also scopes the
  facet rails: a tag that filters nothing in the space is not offered.

Creating a note files it in the active space, the first one in « all spaces »; with no space at
all creation is refused with a translated message.

Rules of the house:

- **The core is authoritative; writes are not optimistic.** A write persists, its answer is
  adopted, and the `Revision` is bumped, so every view that reads notes — the list and the board
  alike — asks again. Nothing is applied locally first, so nothing is rolled back on a failure:
  the `ErrorNotifier` says it and the screen shows what is stored. ⚠️ A write that reloaded one
  view only is what once left a todo list ticked on the board and unticked in the list.
- **One function writes a note's fields** (`state::notes`, with a `NotePatch` whose `None` is
  « untouched »); closing the editor on an untouched note writes nothing.
- **Ids, instants and normalisation come from the core**, never from the interface; time comes
  from the injectable clock (`services::time`).
- **The board dims where the list narrows**: a card there can be ticked, moved or deleted while
  its note is outside the list's view, so a gesture resolves its note through the view on screen.

## Display sections

Sections are built in Rust (`crates/engine/src/notes/view.rs`) and arrive ready to render.
The front-end preserves the order it receives and never drops or merges a section.

The classification into `pinned`, `today`, `week` and `older` is **exhaustive**: apart from
pinned notes, each note falls into exactly one section — a note belonging to no section is
unreachable in the UI, search included. An unparseable `created_at` lands in `older` rather
than disappearing. The `week` section is always present because it hosts the "paste or
create" ghost card.

As soon as a search query, a tag selection or an opened folder is active, the view collapses
into a single flat `results` section. Spreading search results across date sections dilutes
them and hides matches at the bottom of the page. A quick filter (`pinned` / `untriaged`)
does **not** trigger this: it narrows a view that stays chronological.

⚠️ `build_sections` takes `Option<bool>` rather than a bare `is_filtering`: `None` is the
chronological sections, `Some(ghost)` the flat list, and `ghost` says whether it is somewhere
a note can be **created**. The inside of a folder is — a note made there arrives filed, and it
is the one place where creating one files it — so the flat view keeps the ghost when the
folder is the whole reason it is flat. A result list is a list of what already matched, not a
place, so a search or a facet takes it away.

Day boundaries are **local**, so the query carries `tzOffsetMinutes` alongside `now`. Without
it a note created at 23:00 would be filed under the wrong day. Beware the sign: JavaScript's
`getTimezoneOffset()` returns −120 for UTC+2, the opposite of what chrono's `FixedOffset`
expects.

A section's key **is** its translation key (`'sections.' + key`), which is why the Rust enum
serialises to `"pinned"` / `"today"` / … and no user-visible label ever crosses the bridge.

## What a card's footer shows

The footer carries one of three things, and which one is a **product rule**, so it is decided
in `notes::model` and arrives as a tagged `footer` field:

| variant  | when                    | rendered as                |
| -------- | ----------------------- | -------------------------- |
| `expiry` | the note has a deadline | `expiryRef(at, now)`       |
| `source` | it has a context        | the first path segment     |
| `age`    | everything else         | `relativeTimeRef(at, now)` |

The dated variants carry a **date, not a label**: formatting stays on the front so "4 min ago"
keeps ageing on screen without a round trip. That is the line — the back decides _what_ to
show, the front decides _how_.

`expiringSoon` comes with it, computed against a single threshold in `notes::model`. It
previously lived only on the front (`isExpiringSoon`, 3 days) while the back separately
computed `has_expiring_notes` — two definitions of "soon" behind a hint that reads "to triage
soon". The section flag now derives from the same per-note value.

## "Untriaged" — the ephemeral note

In the product model, a note carrying a deadline is a note whose fate has not been decided
yet: that is what the `untriaged` quick filter selects, what the `⏳` lifecycle badge shows,
and what the "to triage soon" section hint counts. All of it hangs on one field, `lifecycle`.

The deadline is set from the editor's date field, next to the badge: an empty field means
permanent, a date means expiring. The value is turned into the **end of the local day**
(`endOfLocalDay`), not midnight — a note dated today would otherwise be expired the moment it
was set — and the reverse conversion is local too, or the field would show the previous day
west of Greenwich. This is the same class of exception as relative-time formatting: an
`<input type="date">` value is a UI representation, not a business rule.

Until that field existed, every note was created permanent and nothing could ever change it,
so the filter, the badge and the section hint were all reachable but permanently empty.

## A list sends previews, and the body is read by id

A card shows each body cut to its room — `notes::model::PREVIEW_LINES` lines, and at most
`PREVIEW_CHARS` characters, since a minified file is one line — and says so with
`DisplayNote.truncated`. `query_notes` answers no copy at all: its sections hold
`view::Card`s, the index's own `Arc<IndexedNote>` entries with the quote of what the search
found, and `NotesView::display(card)` computes what one card draws (footer, fields, chip,
counter, preview) for the cards on screen only. The cut is its **last** pass, as it is of
`board::build`: the fields, the matching and the search excerpt read the whole body first, so a
list still knows a snippet has a `{{field}}` on its fortieth line, and still quotes the line a
search found there.

⚠️ **A note from a list is never edited.** `NotesStore.openNote` takes an id and reads the note
with `get_note`, every time: a draft seeded from a preview would write the first lines back
over the body on the first commit. Every other way into the open note is a write's answer,
which is the whole row, so the editor holds a whole note by construction. A later open, a new
note or a close while the read is on its way wins over it.

A copy or a fill of a card goes through `NotesRepository.whole`, which reads the note only when
it is `truncated`: the card's copy button takes a function and asks at the click, and the ⚡
form and the palette fill the whole body. A todo list is never cut — it has no body — and
copies its `copyText` without a round trip.

The palette used to hand the note itself to the editor (#280), because nothing on the bridge
could read one the canvas filters hid. `get_note` is that read, so it passes the id like the
canvas does. The trash still sends whole bodies: it is not on the keystroke path, and nothing
in it is copied.

## A card is two layers, and the click surface is the lower one

A `<button>` may not contain another, and a card's header carries three — the selection tick,
the copy (or ⚡) and the `⋯`. While the card _was_ the button, those three had to be siblings
positioned absolutely over it: each a few pixels off the badge's line, each reserving a
hand-written width in the header so the title would not run under them. That is what made the
top of a card read as scattered glyphs rather than a toolbar.

So the card is **not** the button. `.card-open` is an empty `<button>` at `inset: 0`
underneath, carrying the click surface, the keyboard focus the canvas moves around and the
card's accessible name; `.card` is a `<div>` above it in `pointer-events: none`, and each
control takes its own events back. The checklist's tickable items are simply in the flow
instead of a floating layer of their own.

**A card reads like a small editor window: a title bar, a preview, a status line**. The
title bar (28 px, `card::bands::top`) holds the kind's icon in an 18 px tile tinted with its hue,
a snippet's format (« TS », « Texte » in grey for plain text), the title on one line with an ellipsis, then on the right the priority as three
bars (« Urgent » written out in red beside them, the others named in the tooltip), the pin, and
— while cards are ticked — the selection box, last, so nothing on its left moves but the pin,
which steps over for it. The status line (22 px, `card::bands::bottom`) is passive: where the
note is on the left (the folder's square and name, the space first under « All spaces », the
space alone with no folder, nothing inside the folder's own view), and on the right ⚡ and the
fields to fill, 📎 and the attachments, and the short date (« 4 h »,
« hier », « dans 2 h » in red for a near expiry; the long label is the node's name). Neither
band is ever empty, both have no fill but under the pointer (`bg_3`) and a `line_soft` rule
toward the preview. A card shows no tag: a search that found one says so in the preview. An
armed deletion turns the status line red with its two keys. A list's preview opens on its
progress, as the reference's: a bar in the accent filled to the share done, « 5/6 » at its right
and « +4 more » for the tasks the card has no row for. The list takes the gaps beside the bands
(a task's 24 px row carries its own air), so the strip costs no row of tasks.

⚠️ **The title bar was chosen over a band of marks** (2026-11-09). The first version put the
kind, the format and the counts in a band above a title line; on a note with no field, attachment,
priority or pin that band held an icon alone and read as empty. The title went up beside the icon and a snippet's
format, the counts went down with the date, and the line given back went to the card's height.

**The preview is whole lines, the library's count** — 3, 4 or 5 (`devnotes.notes.previewLines`,
`PreviewLines` in `folders::board`), making the card 120, 140 or 160 px, a multiple of the
board's 20 px grid. A list shows one task fewer than the lines (a task's row is 24 px), code has
no frame and marks its `{{fields}}` as the editor does (`api::notes::field_ranges`). The core
still sends `PREVIEW_LINES` (5): the card clips. An untitled note writes no « Untitled »: its
icon stands alone in its title bar, and only its accessible name says it.

⚠️ **The tick is allocated on every frame**, shown or not: a widget that comes and goes moves
the ids of every one after it, and the ⋯'s menu lost its own.

**The card's ⋯ menu is the complete one.** Open, pin, copy, duplicate, file into…, move to…, delete —
a note's properties used to be spread over four surfaces with none of them complete: filing
one from the list view took three clicks through the selection bar plus a fourth to clear
it, and pinning with the mouse took a full-screen modal for a boolean that has its own
filter chip in the header. The editor gained the two placements it was missing, as
`placement-menu` used twice.

**Duplicate is Rust's** (`notes::duplicate`): the note, its tags, items, field values and
attachments under new ids, not pinned, dated now, its history left with the original. The files
are copied before the rows — sealed as they are, the key being the library's — and the rows go in
one transaction. The title arrives from the front end, whose translations own the " (copy)"
suffix, and the copy opens in the editor to be renamed.

⚠️ **The two placement controls are shown together**, and that is not decoration: a folder
belongs to one space, so `NotePatch::apply` clears `folder_id` whenever `space_id` moves.
A folder control without the space control beside it would go on naming a folder the space
switcher can no longer reach.

⚠️ **Filing and moving are not `NotePatch` fields there.** `NotesStore.fileNote` and
`NotesStore.moveNote` are **batches of one** through `file_notes` and `move_notes`, the
commands the selection bar takes, because they answer the placements they actually changed and
that answer is what the undo puts back — for a move, the space **and** the folder the note left,
filed back into while it still exists there. It
is also the one write with no note to adopt — `adoptFiling` refreshes the open note from
the filing that was accepted and the folder list the control offered, or the editor's own
control goes on naming the folder the note just left until it is closed and reopened.

⚠️ **The card's menu is `position: fixed`**, placed by the component from the trigger's own
box and flipped above it when that is where the room is. The card sits inside the canvas,
which scrolls, so an absolutely placed panel is clipped by it — and the menu became tall
enough for that to matter the day it became the complete one: it lost its last entry, the
delete. ⚠️ The move-to-space list is flat and grows with the library; past a handful of
spaces this wants the command palette rather than a longer menu.

⚠️ `placement-menu` swallows Escape while it is open, and it is the **only** menu in the
application that has to: it lives inside a dialog. `MenuTriggerDirective` lets Escape
bubble on purpose — a multi-level menu folds its panel before closing — but here the next
listener up is the editor's own, so one Escape closed the note along with the menu. Its handler is
the one it gives `handleEscape()`, so the decision does not depend on which listener was
registered first.

⚠️ **The two actions hang outside the card**, in a pill over its **bottom**-right corner,
shown on hover and on focus. Outside rather than in the flow, so they cost the card no room
at all; at the bottom, because the top belongs to the marks. `.card-arming` — the red
"delete again?" band — owns the footer line inside the card, and the pill stands down while
it is asking: a copy button and a ⋯ beside that question are noise, and `:focus-within`
keeps the keyboard's way in. ⚠️ `.zone-body` scrolls, so it clips — its bottom padding is
what keeps the last row of cards from losing their pill on the board.

The card had the trick already, for its items alone.

Ticking from the card matters more than it looks: crossing tasks off is the gesture a todo
list exists for, and routing it through the editor would put a modal between the user and a
one-click action.

## The card actions menu

`NoteCardMenuComponent` is the `⋯` menu on a card: open, pin, priority, copy, duplicate, file
into a folder, move to another space, delete. It is a separate component from `NoteCardComponent` because it brings what the card has
none of — open/closed state, a document-click listener, focus management — leaving the card
purely derived from its note.

Two structural consequences:

- The card's root is a `.card-shell` wrapper, not the `<button>` itself. A `<button>` may not
  contain another `<button>`, and the menu trigger is one. The shell also anchors the menu
  (`position: relative`) and is what the trigger watches to appear on hover
  (`:host-context(.card-shell:hover)`).
- The pin indicator moved out of `.card.pinned::after` into the first row of the card, since
  the menu now occupies the top-right corner.

The trigger stops propagation: the whole card is a button, so without it a click on `⋯` would
open the editor at the same time as the menu. The trigger is `opacity: 0` rather than
`display: none` — hiding it would take it out of the tab order and make the menu unreachable
by keyboard. The menu emits no note id (it does not know one); the card attaches it, the same
way the editor lets the store decide which note is open.

## One row, and the first card in the top half

Measured on the assembled application at 1100x720, fresh install, library rail open: the
titlebar, **two** rows of topbar, the tag rail, the language rail — and the first card at
**284px**, 39% of the way down. `+ Nouvelle note`, the primary action, sat on the second
row, and the search was squeezed below its own placeholder. Ticking a card inserted the
selection bar as a further band and pushed everything down 85px, so the canvas jumped on
every tick.

It is **151px** now, and the topbar does not wrap: `flex-wrap: nowrap`, with the search as
the only thing that gives way — it is the one control here that can be narrow and still be
itself. Four changes got it there:

- **The two facet rails went behind a disclosure** (`facets-panel/`). They were two
  permanent 44px bands, the single biggest saving. ⚠️ The disclosure is forced open
  whenever a facet is selected and **refuses to fold** while one is: a filter nobody can see
  is a filter nobody can undo, and a canvas silently showing a third of the corpus is worse
  than the bands were. Its trigger is in the topbar and the panel below it, so `notes-header`
  owns the state — a component cannot be in two rows at once.
- **The quick filters became one segmented control.** Three states of one thing, where four
  chips read as four filters that could be combined and took the width of four.
- **The trash left the filter chips**, and the six pixels it sat from the primary action. It
  is a **view** on the notes rather than a filter, so it is icon-only beside the rail toggle
  — still not in the File menu, for the reason it never was.
- **The selection bar floats** over the canvas region rather than being inserted above it.
  ⚠️ It has to be a child of `.canvas-region`, which is the only positioned ancestor: left
  where it was, it hung against the window and covered the search field. (The egui application
  puts it in the header, in the search's place: see "The notes canvas".)

⚠️ **The measurement is the spec**, in `06-search-and-filters`: at 1100x720 with the rail
open, every topbar control shares a row, the row does not overflow, the first card is in the
top half, and ticking one moves nothing. That is the thing that will regress, and the only
way to catch it is to measure the assembled application.

**The rail hidden, the row holds more, and two rows are a choice.** Hiding the rail hands the
topbar the space and folder switchers. Squeezed, they broke their labels onto two lines and
the quick filter stood as a column of three; the row grew to the tallest of them. Now **no
control breaks its label** (every one is `flex-shrink: 0`, the quick filter included). Three
give way, in order:

1. the search, which only grows into what is left, down to its floor;
2. the two switchers, whose names are cut with an ellipsis and whole in their title. Each of
   these three has a floor of its own (`data-floor`, `FLOORS` in `notes-header`);
3. past that, the topbar is **two rows on purpose** (`TwoRowsDirective`, `shared/directives/`).
   Above is where one is: the rail, the trash, the space, the view and the folder, and
   « Nouvelle note » ending the row. Below is how one looks: the search, the quick filter,
   the order and the filters.

The two groups are `display: contents` in one row and the two lines of a grid in two. The
directive decides from the floors, not from the widths drawn. Those widths differ between one
row and two, so an answer read off them would flip back and forth. In two rows the floors
drop (the search to 140 px, its shortcut hint and count hidden by a container query), so that
the window's 640 px floor holds with the rail open too. `06-search-and-filters` measures the
rail hidden at 1330 px (one row), 1100 px and 640 px (two rows, « Nouvelle note » on the
first), and at 640 px with the rail open: no overflow, and no control taller than one line.

## The notes canvas

`ui::notes` draws the area; `state::notes_query::NotesQueryState` holds the view it draws, a
`QueryCell` over `api::notes::query`. Its parameters are what the view depends on, compared by
value — the space, the folder, the **local day** (the instant is not one: the sections move at
midnight, which `request_repaint_after` asks for, and not every frame), the `Revision`, and how
far the index is (each slice it adds is asked again). It is updated only while the library is
open, and emptied with the library scope.

The list view is `notes::canvas`. `canvas::rows::Rows` flattens the view into rows of one
height — a section's heading, then its cards a row at a time — with the column count of the
reference's `repeat(auto-fill, minmax(220px, 1fr))` and cards of the library's height (120, 140 or
160 px, → "A card is two layers"). Their tops are
worked out once a frame and only the rows that cross the viewport are drawn
(`ScrollArea::show_viewport`): of 30 000 notes, a screenful. Sections are the core's, in its
order, empty ones included (they are exhaustive); the cell after a section's last card is its
« paste or create » ghost when the core says so. The region (`canvas`) says loading, nothing
found (`matched == 0` with no section keeping the ghost, `NotesView::offers_creation`,
`canvas-no-results`) or a failure with its retry (`canvas-retry`, which bumps the revision)
instead of the sections: an empty folder or space is a place to create in, not a search.

A card (`canvas::card`) draws the core's `DisplayNote` and decides nothing about it, in three
bands (→ "A card is two layers"): the title bar (the card's box; the kind's icon,
`notes::ui::kind_icon`; a snippet's format, `notes::ui::format_label`; the title; the priority's
bars, the pin), the preview by kind — a snippet's first lines in
the mono face, a Note's outline, a list's open tasks (ticking one writes it through
`state::notes`, not optimistically), a sheet's last results, a drawing's picture — and the status
line (the place; the fields, the attachments, the short date). Previews are monochrome until syntax colouring arrives with
the editors. A sheet's results are written by `notes::calc::value`, held by
`golden/calc-format`.

The header (`notes::header`) asks, and `NotesQueryState` holds what it asked: the search as typed,
the search the core is asked for (the typed one once the keys have rested 150 ms, a deadline in
egui's time and not a timer), the quick filter (all, pinned, untriaged), and the arrangement —
order, grouping, pinned first — which is the library's (`devnotes.notes.arrangement`, the
reference's JSON). All of them are parameters of the one `QueryCell`, so a search typed faster
than the core answers asks once, and a stale answer is dropped. The search shows the count once
something is filtered, zero included, and its cross empties the field alone; `Ctrl+K` is the
notes area's key (`keys::NOTES`). The List/Board switch is the board's (below). Arrows in the menu's words (« A → Z ») are painted as icons (`widgets::arrowed`): no
embedded face has them.

The facets (`notes::header::facets`) are a band under the header: one menu a group — Type,
Priority, Tags, Format (`facet-menu-kind`, `-priority`, `-tag`, `-language`) — then « Clear the
filters », **on one line at every width**. Groups side by side took three lines at 1,100 px with
the rail shown (the kinds alone take about 610 px) and five at 640; menus take one, and past what
the line holds « Clear the filters » keeps its cross alone. The band is shown while its toggle
(`facets-toggle`) asks, and held open while a value is ticked — a filter nobody can see is a
filter nobody can undo. A menu lists its group's values, each with its count and ticked when on
(they keep the chips' ids: `kind-chip-*`, `priority-chip-*`, `tag-pill`, `language-chip`), under
« All », which clears the group; it stays open on a tick, several values of a group being ticked
together, and its button says how many are. The tags scroll, « Manage » at their foot; a format
leads with its badge. The values are `NotesQueryState`'s `Facets`, parameters of the same
`QueryCell`; the counts are the space's, from the core, so ticking one zeroes no other.

A menu is an overlay: Escape closes it and goes no further, the focus back on its button, and the
next one clears the search and every group together, as « Clear the filters » does. Enter or Space
opens it, the first value takes the focus, ↑ ↓ walk the values and Space ticks — the menu takes
the arrows (`walk`), which the canvas under it would otherwise read as moving its cards.

The tags' « Manage » opens the tag manager (`notes::overlays::tag_manager`,
`state::tags::TagsState`): the library's tags from `list_tags`, ticked, then renamed — a merge
when several are ticked or the name exists — or deleted. Nothing runs before the core has counted
the notes it touches (`count_notes_tagged`, each note once), and the confirmation takes the
actions' place: the click that asked is where a second one would land. A write bumps the revision
and reads the tags again.

Copying a note with `{{fields}}` — its card's ⚡ (`note-card-fill`, in place of the copy) or `C` —
reads it whole and opens the fields form (`notes::overlays::placeholder_form`,
`state::placeholder_fill`) instead: one row a field, seeded with the values the note stores, each
default a hint and never a value, the first empty field focused. « Copy filled » asks the core to
fill (`fill_placeholders`: typed, else global, else the text's default), copies the answer and
keeps the values (`set_placeholder_values`, which leaves `updated_at`); « copy as is » copies the
text, tokens included; cancelled, nothing is written.

The palette (`ui::palette`, `state::palette`) is drawn by the window over whichever area is
shown, the fields form after it: `Ctrl+Alt+P` in the window (`keys::APPLICATION`), or
`devnotes --action palette` from a second launch, which hands the action over the profile's
socket — the path the global shortcut takes in P9, with the hidden window and the desktop
notification after a copy. It asks the core for the notes of every space, ranked
(`ranked: true`), and for the requests, through `QueryCell`s of its own: the canvas's search must
not change behind it. The tools are read here, by their names first, and the empty field recalls
a few of each kind. What is typed is read as a mode — `@` a scope or a space, `#` a tag, `>` a command — and a
chosen chip narrows the search. The focus never leaves the field: the arrows, Tab, Enter and
Backspace are taken from the input before the field reads them, and move a highlight.
`> New folder` asks for the name in a prompt of its own (`notes::overlays::folder_prompt`).

The header is one row while every control holds in it and two on purpose past that
(`notes::header::layout`): the reference's floors decide, not the widths drawn, which differ
between one row and two. What does not narrow is measured as drawn, the same in either layout;
the search gives way first, then the switchers' names. ⚠️ The central panel has no margin of its
own, as the reference: egui's 8 px cost the header its one row at the window's default width.

A card's click surface (`note-card-open`, a layer under its controls) opens the note editor
(`notes::overlays::editor`, `state::editor`) **in a panel beside the cards**, not over them, both under the area’s header, which spans them: 45 %
of the area right of the rail, between 460 and 760 px (`notes::beside_the_cards`) until its edge is moved (`editor-panel-edge`,
remembered as `editorPanelWidth`), always leaving at least two columns of cards on its left, drawn
and clickable, the cards taking the columns their width has room for, the open one lit (amber edge, a tint). Expanded (the
toolbar's button, remembered as `editorFullscreen`) or in a window too narrow to keep two columns
of cards, it takes the whole area right of the rail, with a bar over it: « ← Cards », the note's
space › folders, and the keys. ⚠️ **What the editor opens next waits for the note open to
close** (`AppState::editor_next`): a card clicked, a new note, J or K, the palette's choice —
each goes through the closing path first, which writes the drafts, and `Editing::Close` opens
what was asked. Opening straight away replaced the view and lost what was being typed. **J and K**
(`keys::EDITOR`, read while no field has the focus and nothing opens over the editor) step to
the card after or before, in the order the cards are shown (`AppState::on_screen`: the list's or
the board's). A note that exists opens with no field focused, so the keys step from the first
press; **F2** goes to its title, and a new note's title takes the focus as it opens. Expanded, the toolbar says `n / total` between ‹ and ›. **Escape** steps back: it
leaves the field first (egui drops the focus before the frame is drawn, so the editor remembers
whether a field had it at the last frame), then full screen, then closes; it is read after the
panel is drawn, so a search bar or a drawing's tool takes it first, and not at all while a
menu, the lightbox, the presentation or an overlay is open. While the editor is open the canvas's
keys stand aside (`AppState::overlay_open` is every modal but the editor). Under 700 px the
toolbar takes two lines: the title with expand and close, then the language, the format and the
priority on the left and copy, pin and ⋯ on the right; folding the header, presenting and deleting
(two clicks, the menu staying open between them) wait in ⋯. ⚠️ The split between the cards and the
panel is on a whole point: on a fraction the header's measure of itself drifted by thousandths of
a point each frame and never settled. The panel keeps its place while the next note is read
(`EditorState::is_open`, not the note read): an empty panel stands for it, so the cards beside
never jump to the whole width and back. Expanded, the note takes the cards' zone and no more: the
notes header stays above it, so the sidebar's toggle, the search and « New note » stay in reach.
**Expanded, each kind has its layout**
(`notes::overlays::editor::expanded`): the toolbar holds the kind's icon, a snippet's format, the
title, ‹ `n / total` ›, the kind's own action (copy, filled for a snippet with fields; « Export ▾ »
for a Dessin), « Details », pin, ⋯ (presenting a Note, deleting), back from full screen and close.
What the header's bands hold — space › folder, kind, context, tags, priority, deadline,
attachments — stands in a **details column** on the right, the history at its foot, for every
kind; « Details » puts it away (remembered as `editorDetails`, shown by default). ⚠️ Where the
body would be left under 720 px beside it (a JSON graph beside its code needs that), the column
gives way and the header's bands come back over the body, the button disabled: the note's
details are never out of reach. A snippet keeps its fields band over its code, its language and
formatter in a strip over the code, and its text filled under the code (`editor-filled`,
asked again at every change, the fields' « Preview » toggle gone); a task list is a column of
760 px at most, its progress beside « All / Open / Done » (`checklist-shown-*`, a view's choice;
a row is dragged only while all are shown, and a task added shows them all); a Calcul sheet has
its counts and decimals over the sheet; a Dessin has its tools in a column down the stage's left
where the stage is tall enough for them, in a row over it otherwise. The status line along the
foot is the footer's counts. The editor beside the cards has: a toolbar
(title, language for a snippet, pin, priority, copy, delete in two clicks, fold, full screen,
close), the header's two bands — context, tags and deadline; kind (a conversion menu, a Dessin
named only), space › folder — or, folded, one line of what they hold, and the footer's counts.
The note is read whole by id (`get_note`) through a `QueryCell` keyed on the revision, so a pin,
a filing or an undo made anywhere shows at once. Title, context, body and the tag being typed
are drafts of the view, keyed on the opening's session, written when a field is left and on
every closing path; `Edit::changed_from` drops a field that did not move. Pin, priority, space,
folder, deletion and a conversion go through `NotesState`, as from a card, and offer the undo; a
conversion starts the drafts again from what the core wrote. ⚠️ egui drops the focus on Escape
before the frame is drawn: the editor remembers whether a text field had it at the last frame,
so a first Escape only leaves the field. « + New note » (or its kind menu, the ghost card, the
global shortcut) opens it on a draft that has no id: the draft holds every change — pinned,
filed, prioritised included — and nothing is written until it is worth keeping (the reference's
`isWorthSaving`), then the note is created once; what is left while that creation is in flight
waits for its id and is sent after. The bodies stay plain text until each kind's editor lands
(phase 4): a list one task a line, `[x] ` before a done one; a Dessin has none.

Under the pointer a card shows its pill over its bottom edge (`canvas::card::actions`): copy (the
note read whole by id, then onto the clipboard and said) and the ⋯ of its menu — open, pin,
priority › (a sub-menu of its own, egui keeping one popup in memory), copy, duplicate (opened in
the editor under « (copy) »), file into a folder of its space, move to another space, delete in
two clicks. ⚠️ The pill is drawn in the card's layer, after its click surface: in an area above
it, clicks went through to the card.

The canvas's keys are one table (`canvas::shortcuts::CANVAS`), read by `keys::dispatch` after the
focused widget, above the application's and below the notes area's, and never while a text field
has the focus — ⚠️ known by its asking for the IME, not by `egui_wants_keyboard_input`, which is
true for a focused button too. They read the character: `Ctrl+N` and `Ctrl+Shift+N/L/M/D` make a
draft of each kind, the arrows move the focus, `C` copies, `P` pins, `0`…`4` set a priority,
`Delete` arms the card (its footer says how to finish or back out) and a second one trashes it,
Escape steps back — what is armed, then the search, then up a folder. Enter is the card button's
own. The focus is egui's, on the card's button, which keeps the arrows and Escape from egui's own
focus moves; where the arrows go is `canvas::grid::neighbour`, read from the core's sections and
the column count last laid out, not from what is drawn, and a card asked to take the focus is
scrolled to first.

Several notes are ticked at once (`state::selection`): `Ctrl`-click or the card's box toggles one,
`Shift`-click ticks from the card that had the focus the frame before (a click focuses what it
clicks) to this one, `X` toggles the focused card. While any is ticked, what acts on them stands
in the header where the search was (`notes::header::selection`), as tall as that row, so the
cards neither move nor hide under it; in a header of one row it takes the whole row. The count,
then commands — move to a space, file into a folder or out of every one, a tag added, pin or
unpin, delete in two clicks — and « … » for a priority, a tag removed, the copy, and whatever the
width leaves out (the filing first, then the move, the pin, the tag field). Asking for the search
(`Ctrl+K`) lets the selection go. A batch acts on the ticked notes still on screen, in one call to the core; Escape lets
the selection go after disarming and before the search. The card's box is always first in its
title bar, as the reference's: dim at rest, plain under the pointer or while cards are ticked,
filled amber once ticked — it never moves, so the pointer finds it where it saw it.

Every write of the card, the keys and the selection bar answers what it changed as an
`api::undo::Reversible` — the core's own answer, as on the front — and `state::undo::UndoState`
records the last one: the undo bar (`notes::undo_bar`) offers it for `UNDO_WINDOW`, on egui's
clock and redrawn when it runs out; `Ctrl+Z` (in `CANVAS`) reads the record after the bar is
gone; Escape takes it back only while the bar is up, after disarming and before the selection.
The bar is an `Order::Tooltip` area, above the editor's modal. `Ctrl+Z` is never both histories:
the canvas's keys stand aside while a field is typed into or the editor is open, and the field
keeps its own.

The trash panel (`notes::overlays::trash_panel`, opened by `trash-open` in the header) reads
`state::trash::TrashState`, loaded when it opens and searched after the canvas's 150 ms pause; each
restore, purge or emptying bumps the revision and reloads it. Its rows are all as tall — each line
cut at its rows — so the list draws only those in view, and the list is as tall from its first
frame as it will be: grown from the last frame's content, the modal crept up the screen and a
click landed where it had been. While it is open, the canvas's keys stand aside as for the editor.

The rail can be put away (`library-rail-toggle`, the application setting `showLibraryRail`): the
space and folder switchers then take its place in the header, their rows' ⋯ opening the same
panels as the rail (`notes::panel`, shared). While a folder is open, its breadcrumb replaces
them — back to its space, the folders above it, its name, its panel.

The library rail (`notes::sidebar`) is drawn left of the canvas, as wide as the application setting
`libraryRailWidth` (160–520, written once its edge rests). `state::spaces::SpacesState` holds the
spaces and the one chosen, `state::folders::FoldersState` every space's folders — the rail draws
the whole library — and the one open; both are asked again with the revision and remembered in
the library's preferences (`activeSpace`, `activeFolder`). `AppState` joins them: choosing a
space leaves the folder, opening a folder shows its space, and `AppState::active_folder` is the
open folder within the space shown. An id no space or folder answers to any more reads as « every
space » or « every folder »: a space deleted elsewhere hides no note. `sidebar::tree` flattens
the library into rows; what nests in what is `folders::model::Lineage`'s, siblings ordered by
`view::fold` of their name. A row's ⋯ opens its panel under it, one at a time: a space is
pinned, renamed (written when the field is left, or on Enter), and deleted in two steps with a
refuge chosen and what moves counted by the core first; a folder is recoloured, renamed, given a
sub-folder, and deleted, what it held going up a level. Either keeps its notes, or puts them in
the trash with it. A folder's row is dragged onto another
row — into that folder, or to the top of that space — or moved by `Alt+←` (up a level) and
`Alt+→` (into the sibling above it); there is no order of siblings, so no `Alt+↑/↓`. The rail
records its rows each frame and reports the gesture; whether the folder may go there is
`AppState`'s, by `Lineage::check_move` and the space, and a refusal is said, never written. A
move answers where the folder was, `Reversible::FolderMove`, which the undo bar names and puts
back through `move_folder_back`. A card dragged on the board and let go of over a row of its
space is filed there at any depth (`BoardGesture::FileOnRail`), the row lit while it is over
it, and offered back like any filing. Inside an open folder, the list's one section is named
after the folder until something is searched.

A drawing's picture is never in the list: the card asks for it by `Stamp` (id and `updated_at`, so
a drawing saved again asks again) the first time it is drawn. `state::drawing_pictures::Thumbnails`
reads it on the db queue, decodes the PNG on the compute queue, uploads it once and keeps the last
256; it is library content, so it lives in `LibraryCaches` and goes with the library scope. A
drawing that has no picture, as one that came by import, has its two taken there the first time
a card or a Note shows it: its scene is read, pictured on the compute queue and the pictures
written, which moves no date.

## Keyboard navigation of the canvas

`CanvasKeyboardDirective` (`notes/`) drives the canvas from the keyboard whenever
the focus is neither in a field nor behind a modal (`DialogStack.hasOpenDialog()`, which also
disables the `Ctrl+K` search shortcut). Arrows move, `Enter` opens, `C` copies, `P` pins, `X`
checks, `Delete` trashes, `Escape` clears the selection. The keys are deliberately bare
letters: they only ever fire where no typing is happening.

⚠️ **`C` copies what the card's own control copies**, which is not `note.content`: a todo list
has none, and a snippet with `{{fields}}` asks for them first.
`PlaceholderFillStore.copyNote` holds that rule for both, and announces which note it took —
the card paints a tick on itself, the keyboard has no such surface, and the ring may be on a
card that is scrolled away.

⚠️ **`Delete` asks twice**, the way the card's menu asks for two clicks. The first press arms
the focused note, which the card then draws in red with words saying what one more press
would do; Escape, moving the focus or four seconds call it off. The armed note lives in
`NoteSelectionStore` and not on the card: the ring can move and a reload can rebuild the card,
and neither is a reason to forget what the first press said.

It is applied as a **host directive** of `NotesPageComponent`, so its element is the canvas
itself — which is how it measures the card grid without the page handing it a list of
sections.

**One table binds the keys and documents them.** `CANVAS_KEYS` gives each entry the caps the
shortcuts sheet draws (`keys`, `labelKey`) _and_, where there is one, the behaviour (`on`,
`ctrl`, `run`); `CANVAS_SHORTCUT_GROUP` is derived from it. It lives in `notes/canvas-keys.ts`,
data with type-only imports of the stores, so the sheet, the preferences and the guide read it
without pulling the directive's stores into their chunks. An entry with no `run` is a key
documented here and handled elsewhere — `Ctrl+K` belongs to the search field, and a modifier
held during a click is not a key press at all. Before this, the sheet and the handler were two
lists and nothing kept them in step.

A `run` answers whether it acted, and only then is the browser's own behaviour cancelled: a
`Delete` with nothing focused has to stay a `Delete`.

**The number of columns is measured, not assumed.** It depends on the window width and each
section has its own card count, so `nextFocusIndex` (`ui/grid-navigation.util.ts`) takes the
cards' measured `top`/`left`, groups rows by `top` within a few pixels of tolerance, and picks
the nearest column in the adjacent row. Keeping it a pure function over rectangles is what
makes it testable without a DOM. Moving past an edge stops rather than wraps: wrapping in a
grid with no visible start or end makes it impossible to tell where you are.

The card is a real `<button>`, so the DOM focus follows the state through an effect —
otherwise the arrows would move an outline while the keyboard stayed behind.
