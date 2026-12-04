# Editing notes

Writing in a note and what surrounds it: creation, revisions, the trash and undo, bulk actions, reordering, `{{fields}}`, tags and attachments. [Home](../README.md)

## Editing a note

The editor (`notes::overlays::editor`) opens in a **panel beside the cards** — or over the whole
area once expanded (`expanded.rs`), with the details in a column beside the body — and is where
every note mutation starts: title, body, language, tags, pin, filing, deletion. Its toolbar holds
the title, the header's bands (context, tags, deadline; what the note is and where it lives) fold
into one line, and the body under them is drawn by kind (`body.rs`): `code.rs`, `rich.rs`,
`checklist.rs`, `calc.rs`, `drawing.rs`.

- **Local drafts, keyed on the note's id.** The title and the body are drafts of the editor's
  view, so typing never waits for the core; a save refreshes `updated_at` and the note is read
  again, which must not wipe the draft in flight — hence the id, not the note, as the key.
- **Every field goes through one patch** (`state::notes`); whether a value actually moved is
  the writer's call, which drops an unchanged field. Drafts are committed when the focus leaves
  and on **every closing path** — Escape, the close button, a note stepped to with J/K, another
  area, the window's exit — which all go through one commit first.
- **The code is `widgets::editor`**: `text::Buffer`, a rope, drawn line by line
  with only the lines on screen laid out (`geometry.rs`), so a 2 MB snippet opens and types like
  a short one. It owns its undo history (`text`), the IME, the gutter and the hanging indent of
  wrapped lines, which egui's `TextEdit` cannot do; the keys it handles are taken out of the
  frame's input (D14), so `Ctrl+Z` meant for the text never reaches an application shortcut. A
  text changed from outside — a revision restored, a format — is one step of its history, and a
  new note is a new history: `Ctrl+Z` never reaches into the note before.
- **Tab stays in the code**: at a caret one level (spaces to the next stop, or a tab), over a
  selection one level on every line, Shift+Tab one back. What a level is comes from Preferences
  → Editor (`codeIndent`), by the language unless forced (`notes::language::indent_unit`: a tab
  for Go, four spaces for Python, Rust, Java, C#, PHP and C, two elsewhere). **Escape leaves the
  code before it closes anything**, the keyboard's way out of a field that keeps Tab.
- **Long lines scroll sideways**; `codeWrap` wraps them, a wrapped row continuing two columns
  past its line's indentation, capped at half the width.
- **The find-and-replace bar** (`search_bar.rs`, Ctrl+F; Ctrl+H unfolds the replacement) speaks
  to the text's search (`text`): the count, capped at 1 000, next and previous, case, whole word
  and expression — remembered for the application in both editors (`devnotes.editorSearchOptions`)
  —, replace one or all, Replace all being one step of the history. In a Note it searches each
  block's characters, its marks unseen (`**Ship** it` holds « Ship it »). Past 200 000
  characters, counting waits for a 120 ms pause. Go to line is Ctrl+Alt+G (`go_to_line.rs`).
- **Deletion is a two-step confirm** in the toolbar, never a blocking dialog.

**The header folds, the fields fold apart.** A button in the toolbar folds the bands into one
line saying what they hold (the deadline kept, since a date is a warning); the fields panel of a
snippet with `{{fields}}` (`fields.rs`) keeps its own fold, so the code can have the height and
the values stay in sight. The editor never folds them by itself: folding at the first keystroke
would move the line being read. Folding commits what the bands hold in hand.

Where the note lives — its space, then its folder — is a band of its own; the two stay together,
because moving the space clears the folder (`NotePatch::apply`). The attachments
(`attachments.rs`, `state::attachments`) have their own write cycle and follow the open note:
they do **not** travel inside `Note`, which would reload the whole note on every add.

## Creating a note writes nothing

Opening the editor on "+ Nouvelle note" produces a **local draft** (`DRAFT_ID`), not a row: a
blank note per opening turns the canvas into a pile of things to tidy up. The draft is
persisted on the first change that makes it worth keeping — a title, a body, a tag, a pin, a
deadline (`isWorthSaving`) — and closing it untouched simply drops it.

⚠️ `draftMaterialisation` holds the **promise** of the write, not the id it will yield. Closing
the editor commits the title, the source **then** the content back to back, with no change
detection and no `await` between them: the second starts while the first is still writing the
row. An id — which exists only once the write returns — left that window answering "still a
draft", and one close created two notes. Installed before the write leaves, the promise makes
the later commits wait on it, and `resolve()` redirects them to the row the first one created.

Attaching a file needs a real row, so `materialiseDraft()` saves the draft first — a note you
attach a file to is not empty either.

**Which kind the draft is** is the caller's word when it names one (the ▾ menu, the canvas keys,
one per kind) and otherwise the application's preference `defaultNoteKind` — a snippet until
changed: `NotesStore.createNote()` with no argument is what « Nouvelle note », the « + » card
and the global shortcut call.

## Revisions: the body before the edit

The trash protects a deletion and nothing protected an edit. You adjust a command that
worked, it stops working, and the version that worked is gone. ⚠️ The point is not the
restoring — it is the **ease**: a text you know is recoverable is a text you edit freely,
and touching a snippet that works stops costing nerve every time.

`note_revisions` (migration 12) follows `notes::trash`'s shape rather than inventing one:
a retention constant, a prune that runs on write, and a table the cascade takes with the
note.

**What is kept, and what is deliberately not.**

|                      |         | why                                                                                                                                          |
| -------------------- | ------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| the **body**         | kept    | the 90% case and by far the cheapest; title, tags and language are almost never what anyone wants back                                       |
| **no checklist**     | kept    | a checklist's items live in `note_items` — a second table to snapshot and a two-step restore                                                 |
| the last `KEEP` (20) | kept    | ⚠️ a **count**, not a time window: a body runs to tens of kilobytes, so a cap is the only bound that is predictable for storage              |
| exports              | **out** | revisions in the bundle would inflate it by a factor of the cap; a note restored elsewhere arriving without its history is the accepted cost |

⚠️ Both omissions are held by a test rather than left to be noticed —
`a_checklist_or_a_drawing_keeps_nothing` and `a_bundle_carries_no_history_of_the_bodies_it_holds`.
Half the note kinds get nothing from this first version, and that is said out loud rather
than shipped silently.

**When one is taken.** Inside `notes::store::update`, in the same transaction, **before**
the row moves: what is worth keeping is the body as it _was_. `update` already computes
`before` for its own change detection, so the signal costs nothing.

⚠️ `record` skips the write when the newest kept body already holds that exact text. The
editor commits on blur _and_ on every closing path, so one editing session produces
several writes of the same body — without the skip, each of them would push a duplicate
and rotate a genuinely different version out of the cap.

⚠️ `content` is **sealed**, like the column it copies. A history of every body in
plaintext beside a sealed library would undo the encryption entirely, and
`a_kept_body_is_not_readable_in_the_column_it_sits_in` holds that against the raw column.

⚠️ The listing orders by **`rowid`**, not by `taken_at`. The editor commits the title, the
source and the body back to back, so two revisions can share a millisecond — and the
tiebreak was a random UUID, which put the older one first about half the time. Insertion
order is what "newest" means here, and `rowid` _is_ insertion order. (The same trap the
seeding met, from the other end.)

**Restoring.** ⚠️ `restore_revision` does **not** touch `updated_at`. Putting something
back is not editing it — the fifth place in the codebase holding that line, after
`restore_many`, `restore_placements`, `untag_many` and `set_placeholder_values` — and the
canvas sorts on that column.

⚠️ **Restoring is going back to that point, and it is irreversible.** The note takes the
kept body, and that body **and every one kept after it** leave the history
(`revisions::discard_from`, by `rowid` like the listing); nothing is kept of the text it
replaced. A → B → C, back to B, and C is gone. It used to keep the replaced body first, so
a restore added a row — and the panel then showed two, one of them identical to the text
on screen, with nothing to say what either meant (#325).

⚠️ So **a row opens a preview**, and only the preview restores. `revision_diff` answers the
kept body against the current text as `DiffLine`s — `kept`, `restored`, `dropped`, and
`skipped` for unchanged runs folded to a count, three lines of context either side —
computed in Rust with the `similar` crate (Myers, a 300 ms deadline past which it
approximates). The preview says what goes ("the current text and N newer versions") and
carries the restore button, drawn destructive: opening the preview is the first step,
which a double click on a row cannot defeat — the shape emptying the trash has.

⚠️ `content_of` narrows on the **note id as well as** the revision id: an id comes from
the front end, and one note's history must not be reachable through another note.

**On screen**, a fold-away under the editor's body, shown only when there is something to
show — "a header always present and always empty would be a feature nobody uses" is the
editor's own rule, applied again. ⚠️ `NoteRevisionsStore.openFor` reloads even for the
note it is already on, and must: the editor is **destroyed** when it closes, so nothing
ever calls it with `null` on the way out. Skipping the work for a matching id left the
panel showing what the _first_ open found — an empty history that never came back.

## The trash, and undoing a deletion

Deleting is **not** destroying. `delete_notes` stamps `deleted_at` and the notes leave the
canvas; `notes::trash::RETENTION` (30 days) then decides when they really go. Three
consequences:

- **Every read filters on `deleted_at IS NULL`** — `fetch`, `find`, the facet queries and
  the tag counts. A trashed note that resurfaced in a query would be editable without ever
  saying it is on borrowed time.
- **Purging is restricted to notes already in the trash** (`WHERE deleted_at IS NOT NULL`),
  so nothing can short-circuit the 30-day reprieve.
- **The retention is applied even if nobody opens the panel**: `lib.rs` sweeps at startup, and
  `list_trash` purges what expired before answering, so the panel never shows a note that a
  restart would erase.

`purgeAt` is **derived**, never stored: the retention can change between versions and a
deadline frozen in the database would not follow.

The panel is searched like the canvas: `list_trash(search)` folds case and accents with
`view::fold` and matches with `view::matches_search`. `restore_trash(search)` takes the same
search, so "restore" puts back exactly what the list shows, the whole trash when nothing is
typed: the way out of a mistaken bulk deletion. Emptying the trash stands aside while it is
searched — it would erase notes the user cannot see.

On the front, a reversible action records what it changed and shows `UndoBarComponent` for
`UNDO_WINDOW_MS` (8 s).

`Reversible` is a union — a deletion, a move, a tagging, a filing, an arrangement — and
`UndoStore.reverse` switches over it exhaustively, so a new kind of undoable action stops the front compiling
until it says how to put itself back. ⚠️ Each branch carries **what the back end answered**,
never what the front end guessed: `move_notes` returns the placements it actually changed and
`tag_notes` the `(note, tag)` pairs it actually added. Recomputing either from the selection
would mean holding a second copy of rules that live in Rust — and it goes wrong in a way that
destroys data, since undoing a tag a note already carried takes away something the batch never
gave. One key per kind on the bar, too: "3 notes deleted" and "3 notes moved" are not the same
sentence.

A batch that changed nothing opens no window at all. A bar offering to undo zero notes is
noise, not a safety net.

⚠️ The banner and the record are **two different things**: `UndoStore.banner()` is what the
timer clears, `UndoStore.last()` is what `Ctrl+Z` reads, and it survives. Hiding a suggestion is not
withdrawing it — the action stays undoable until another one replaces it or the user
dismisses the banner by hand, which _is_ an explicit refusal.

`Ctrl+Z` is handled by the page's keydown, ahead of the modifier guard that stops every other
canvas shortcut: it is the one gesture people make without looking at the screen.

⚠️ **Escape takes it back too, and only while the bar is up.** That difference is the whole
reason the two signals exist apart: the rung reads `undo.banner()`, so the key answers while
the offer is on screen and goes back to its other duties — the selection, the filters, the
folder — the moment it is not. It is the one rung of that chain that **writes**, and the
guard against a mis-press is that a banner is saying so at the time. The report it comes
from is worth keeping: the armed card names Escape, the second `Delete` sends the note to
the trash, and one keystroke later the key the card had just taught meant nothing at all
(#293). So the bar names it as well — each state says the key that undoes it, or teaching
the first one was worse than teaching neither.

## Multiple selection and bulk actions

`Ctrl`-click checks a card, `Shift`-click extends the range from the focused one, `X` toggles
it from the keyboard — the conventions of a file list, which is what the canvas becomes once
several notes are selected. `SelectionBarComponent` appears only when something is checked and
offers: move, give a priority, add or remove a tag, pin, copy, move to trash.

**One verb, one picker** (`notes/destinations.rs` over `widgets::place_picker`): the menu of a
card and the selection bar move a note to any place — a space (`move_notes`: out of its folder,
in its own space too), a folder of any space (`folders::move_notes_into`), or out of its folder
(`file_notes`). It keeps its size whatever the library holds: a filter, the tree, its rows drawn
where they are in view, the last three places used at the top (`LibraryCaches.recent_moves`).

Each action is **one command for the whole batch** (`move_notes`, `tag_notes`,
`delete_notes`), not a loop of single writes: a stale id in the selection produces a partial
result rather than failing the lot. Tagging **adds** without replacing — a bulk action
enriches the labelling, it does not overwrite it.

⚠️ `move_notes` and `tag_notes` answer **what they changed**, not how many notes they looked
at — the placements the notes left, the `(note, tag)` pairs actually inserted. That is what
`move_notes_back` and `untag_notes` undo, exactly and nothing wider. It also fixed a count
that had always overstated itself: `tag_many` used to report every live note in the selection,
including the ones already carrying the tag, which `INSERT OR IGNORE` had quietly skipped.
None of them has `updated_at` refreshed: moving, filing and tagging a selection is not editing
it, and « Undo » after any of them leaves a list sorted by modification as it was.

⚠️ Which notes "already carry the tag" is decided in SQL, before the insert, by the same
comparison the insert will make: `note_tags.tag` is `COLLATE NOCASE`, and SQLite's `NOCASE`
folds **ASCII only** — which is exactly what `eq_ignore_ascii_case` does in `tag_many`.

**A priority is set by a batch of its own**, `set_priority`, and a batch of one for a single
note. `notes::priority::Priority` is a closed enum in a column left in the clear, like `kind`:
the canvas filters, sorts and groups on it. The command answers each note whose priority
moved, with the one it had, and `restore_priorities` gives each note its own back — never one
level for the whole batch. ⚠️ Neither moves `updated_at`: triaging is not editing, and a note
given a priority would jump to the head of a list sorted by modification. That is why the
priority never travels in a `NotePatch`, whose `apply` moves `updated_at` for every field it
changes.

**A pin is triage too**: `set_pinned(ids, pinned)` answers the notes whose pin changed and moves
no date; its undo is the same call the other way over those. The selection bar, the card menu,
the `P` key and the editor all go through it (`NotesStore.setPinned`, a batch of one with its
undo); only a draft takes its pin as a field. The bar's one button pins what is ticked, or unpins
it once all of it is pinned. **A tag is taken off** by `remove_tag(ids, tag)`, which answers the
pairs as stored and leaves `updated_at` like tagging; `restore_tags` puts back exactly those.
The bar offers the tags the ticked notes carry (`NoteSelectionStore.checkedTags`).

**On screen, a priority is said three ways**: a pill on the card (`PriorityPillComponent`, in
`notes/ui/`) with three bars and the level's name, in a hue that only repeats them — none at
`none`. It is set from the card menu, from the digits 0 to 4 on the pointed card (one fixed
entry of `CANVAS_KEYS`, like the arrows), from the editor's toolbar and from the selection bar;
`PRIORITIES` (`core/model/priority.model.ts`) lists the levels in key order for all four. One
note goes through `NotesStore.setPriority`, a batch of one with its undo, like filing; a draft
takes a level the way it takes a pin — it becomes worth keeping. The card menu's **submenu is
the first** in the application: a sibling of the panel and not a child, or the panel's arrows
would walk into it; → opens it, ← and Escape fold it back onto its entry before Escape closes
the menu, and it opens on the current level (`MenuPanelDirective.opensOnChecked`). The pointer
opens it as a desktop menu's (`SubmenuHoverDirective`, shared with the rail's « Nouvelle
requête › »): resting 150 ms on the entry opens it, so crossing it opens nothing; another entry
hovered folds it after 300 ms, onto that entry, unless the pointer reaches the submenu first —
the way to « Urgente » crosses the entries below. A click on the entry opens and never folds: it
usually follows the hover. A touch has no hover; the tap stays the way in.

## Reordering, and why not drag & drop

⚠️ **HTML5 drag & drop does not work in this WebView.** `dragDropEnabled` is Tauri's default
`true`, which is what makes a file dropped on the window reach `FileDropService` at all; with
it on, the WebView never sees `dragstart` or `drop`. Turning it off to get the DOM events
back would break attachments.

So `ChecklistEditorComponent` reorders with **pointer events** — `pointerdown`,
`setPointerCapture`, `pointermove`, `pointerup` — and the capture is what keeps a slightly
fast gesture from being lost the moment the cursor leaves the row. The call is optional
(`?.`): capture makes the gesture comfortable, it does not condition it.

`Alt+↑/↓` does the same thing from the keyboard, and it is not a bonus: the template
accessibility rules are errors here, and an interaction only the mouse can reach does not
ship. The visual preview during a drag is CSS `order`, so rows keep their place in the DOM —
and with it their focus and their caret — while only their position moves.

## `{{fields}}` in a snippet

A snippet like `psql -h {{host}} -p {{port=5432}}` is worth copying **filled in**. What counts
as a field is decided in `notes::placeholder` and nowhere else: the name is restricted to
`[A-Za-z0-9_-]`, so a note holding Angular template code (`{{ user.name }}`) does not turn
into a form on every copy. Values arrive parsed on `DisplayNote.placeholders`, and
`fill_placeholders` — a pure command, no database — does the substitution.

**The code marks them where they are written**, from Rust too: `placeholder::spans` answers each
token's range and its default's, in UTF-16 units — the editor's offsets — from the same `scan`
that `parse` and `fill` walk. `FieldMarksStore` asks 250 ms after the typing pauses and keeps
the text an answer was found in; the code field (`code-editor/field-marks.ts`) marks only that
text, so a late answer places nothing on newer code. Amber for the token, the default dimmed;
nothing past 200 000 characters, where the incremental search also waits.

**The values are the note's, and they are kept.** `note_placeholders` stores them per note
(`(note_id, name)`, case-sensitive — `notes::placeholder::fill` tells `{{Host}}` from
`{{host}}`, where `note_tags` folds case), `set_placeholder_values` writes them, and
`placeholder::parse` merges them into the fields it finds in the text. Two consequences worth
stating: the **text** decides which fields exist, so a value whose token was renamed stays
stored but out of sight until the token comes back; and writing a value **does not touch
`updated_at`** — filling a field is not editing the note, and the canvas sorts on that column.
A field left empty is not stored (`normalize_values`): empty means "keep what the text
suggests", and storing it would freeze that answer the day the default changes.

**In the editor, the panel over the body holds them** (`overlays/editor/fields.rs`): a draft of
the opening, written when a field is left and on the closing path, none of which leaves a field
on its own. It follows the note as last read, so a token typed joins it once the body is written.
The preview shows the body filled in place of the code, and folding the panel ends it: a
read-only body without the button that caused it would be a trap.

**A value can also belong to no note at all.** The preferences panel's "Variables" page edits
`global_placeholders` (migration 7, `name` as the primary key, case-sensitive for the same
reason as `note_placeholders`): a `{{host}}` that means the same thing in every snippet is
worth saying once. Resolution order is **note value → global variable → default written in the
text**, which `notes::placeholder::resolve` builds by overlaying the non-empty typed values on
top of the globals. The text default comes last on purpose: `{{host=localhost}}` was a
suggestion noted the day the snippet was written, the variable was set for this machine.

Two things follow, and both matter:

- A global variable reaches a card as its field's **`default_value`**, never as `value`
  (`model::apply_global_defaults`). So the editor shows it in grey, as a suggestion — copying
  it into `value` would let `set_placeholder_values` freeze it in the note the day the
  variable changes. It is applied in a pass of its own, like the attachment counter, because
  `decorate` reads no database.
- `fill_placeholders` therefore **does** touch the database now, and returns a `Result`. It
  still takes no note id: the palette fills an unsaved draft as readily as a stored note.

Writing the set replaces it whole, like tags and checklist items: what is no longer sent is
what the user removed. No note is touched, `updated_at` included.

Three places offer the same single set of values. The editor carries `PlaceholderPanelComponent`,
a fold-away drawer between the metadata row and the body, mounted only for a note that has
fields — and its header is **three affordances rather than a chevron**: the whole bar is the
button (it lights up on hover), a single caret rotates instead of two glyphs swapping, and the
collapsed bar names its gesture ("Afficher") next to a summary of what it hides
(`host = db.internal · port = 5432 · +1`, capped at two). That is not decoration: with a small
caret and a monospace small-caps label — the vocabulary this app uses for inert section
headings — the bar read as a title, and nobody thought to click it; the card's ⚡ and the palette open `PlaceholderFormComponent`, seeded with the same
stored values. Both render the same rows (`PlaceholderFieldsComponent`) so the two paths cannot
drift on what an empty field means: it is a **suggestion** shown as the input's placeholder,
never a typed value.

The panel holds a local draft like the title and the body — reset on the note **id**, confirmed
on `focusout` (which bubbles, unlike `blur`) and by the editor before it closes. Its preview
toggle swaps the body for the filled text, read-only: the overlay asks (`fillPreviewRequested`),
the page fills through the back-end and hands the text back down (`filledContent`), the way
attachment previews already work. For a note with fields the toolbar's copy composes the text
**at the click** — `filledCopyRequested`, since a keystroke in the body or in a value would
make anything precomputed stale — and reports through `StatusNotifier` rather than the copy
button's tick, which would claim success before the bridge answered. "Copy as is" stays one
click away in the panel, for the note that only looks templated — the heuristic is careful,
not infallible.

## Global tag management

Free-text tags drift (`auth`, `authentication`, `Auth`), and nothing else in the app lets you
recollapse them. `list_tags` returns each tag of the corpus with the number of live notes
carrying it, and one operation covers both cases: renaming onto an existing tag **is** a
merge, because the database cannot carry the same tag twice on one note. Only the button label
changes with the number of selected tags.

Two subtleties in `notes::store::retag`:

- The target is **swept along with the sources and rewritten**, which is what makes a pure
  case correction (`auth` → `Auth`) effective. `INSERT OR IGNORE` alone would change nothing:
  the primary key is `NOCASE`, so both spellings are the same row.
- `updated_at` is left alone. A global retag would otherwise float the whole corpus to the top
  of a canvas that sorts on it, for notes nobody reopened.

**Nothing corpus-wide runs before it has said what it would touch.** These are the most
dangerous operations in the application and they act on the whole library rather than on a
selection, so a mis-click reaches them easily. `TagsStore` turns every one of them into a
`PendingTagChange` first — the kind, the tags, the target, and the number of notes — and only
`confirm()` writes.

⚠️ That number is counted by the back end (`count_notes_tagged`, a `COUNT(DISTINCT note_id)`),
not summed from the per-tag counts already on screen: a note carrying two of the selected tags
is one note, and a confirmation that overstates its blast radius teaches people to dismiss it.
⚠️ It counts **trashed notes too**, like the rename and the deletion it announces: a note
restored after a rename comes back under the name the rail shows, and `rename_tags` and
`delete_tags` answer the same count the confirmation gave — a test holds each pair together.
Renaming one tag and merging several are one command, `rename_tags`; the store keeps the two
kinds apart only to say which of them cannot be undone. If the count cannot be read, nothing is proposed and nothing runs —
a blast radius that cannot be shown is not a reason to go ahead blind.

⚠️ The confirmation replaces the actions rather than sitting beside them: the click that asked
for it is the one that would confirm it, and a second click landing on the same spot is the
accident a confirmation exists to stop. A **merge** says out loud that it cannot be undone,
because it is the only one that genuinely cannot — once `auth` and `Auth` are one row, nothing
knows which note carried which.

## Attachments

An attachment is a file **next to** a note: the database keeps a record, the bytes live in
the library's `attachments/` (`libraries/<id>/attachments/`) under a name derived from the record's id — two screenshots both
called `capture.png` must not overwrite each other, and a name coming from outside has no
business deciding a write path.

The bytes are read only on demand, as a `data:` URI, which costs a third more than the file: this
is why `read_attachment` fetches **one** at a time and never the list. `state::attachments` follows
the note open and holds no bytes but the one image shown, decoded on `compute`, from the closed
list of D28 (`is_shown`); anything else offers « Open ». A file waits there until the note has a row:
a draft is written for it, a dialog cancelled writes nothing.

**Three ways in, two ways back out.** A file arrives through the picker, through a drag-drop
onto the window (`RawInput::dropped_files`), or as an image pasted into the editor
(`Event::PasteImage`, which egui sends when the clipboard holds no text). It leaves through
`decrypted_copy` and `platform::desktop` (the system's default application) or `save_attachment`
(copied where the user asks). A file you can only read the name of is not attached, it is stored.

All three go through `AttachmentsStore`, which owns the order of operations rather than
leaving it to the page: **attaching demands a note in the database**, so the draft is saved on
the way (`targetNote()`) — a note you attach a file to is no longer empty. ⚠️ The store
re-points itself there rather than waiting for its effect on `persistedNoteId`, which only
runs on the next detection cycle, after the write; the page used to chain those three steps by
hand, and forgetting the middle one attached nothing and said nothing.

The pasted image is the one worth explaining: the editor's `paste` handler reads only the
**type** of what was pasted and, for an image, calls `attach_clipboard_image`. The bytes never
cross the bridge — the native side reads the system clipboard, which hands it raw RGBA, and
encodes a PNG (`model::encode_png`). Sending them up to send them back down would cost two
conversions and several megabytes of JSON, and the code field holds text, which could not
display the image anyway.

The strip's inline preview is capped at 220 px so it cannot push the editor off screen, which
makes a screenshot of code unreadable — clicking it opens `ImageLightboxComponent`, bounded
only by the window. It **reuses the `data:` URI the preview already loaded**: a multi-megabyte
payload has no business crossing the bridge twice. The lightbox therefore only exists while a
preview does, and closing one closes the other (`togglePreview` clears the zoom). Escape
reaches it and not the editor underneath because it declares the `zoom` rung and `DialogStack`
gives the keystroke to whichever modal is in front.

Ordering matters on write: the file is copied **before** the record is inserted, and the
record is rolled back with the file if the insert fails. A record without a file shows a
broken thumbnail; a file without a record is swept at the next startup
(`attachments::files::sweep_orphan_files`). Purging a note collects its file names **before** the
`DELETE`, since the cascade takes the records with it.
