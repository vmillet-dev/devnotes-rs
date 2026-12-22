# Editing notes

Writing in a note and what surrounds it: the editor, creation, revisions, the trash and the undo,
bulk actions, reordering, `{{fields}}`, tags and attachments. [Home](../README.md)

**In short**

- The editor's fields are drafts, written when typing rests, when a field is left and on every
  closing path.
- A new note writes nothing until it is worth keeping.
- An edit keeps the body before it (20 a note); deleting is a trip to the trash for 30 days.
- Batches answer what they changed, and the undo puts back exactly that.
- Triage (pin, priority, filing, tags, field values) never moves `updated_at`.

## Editing a note

The editor (`notes::overlays::editor`) opens beside the cards or expanded (→ "The editor beside
the cards"), and every change to a note starts there. Its toolbar holds the title; the header's
bands (context, tags, deadline; kind, space › folder) fold into one line; the body under them is
drawn by kind (`body.rs`): `code.rs`, `rich.rs`, `checklist.rs`, `calc.rs`, `drawing.rs`.

- **Drafts, keyed on the opening.** The title and the body are drafts of the editor's view, so
  typing never waits for the core. They are written when the focus leaves and on **every closing
  path** — Escape, the close button, J/K, another area, the window's exit — through one commit.
  `Edit::changed_from` drops a field that did not move.
- **Closed, a note goes once what it wrote has answered** (`EditorState::close`, `Leaving`): a few
  milliseconds, or never if the disk refuses it. It then stays on screen with what was typed, as
  the message says, and what was to come after it is given up. An exit is held back once; asked
  again with the text still refused, it goes. A note deleted, or a draft let go, waits for nothing.
- **What is typed is written as it rests** (`AppState::save_typed`, a second after the last key), and
  at once when the window loses the keyboard or hides: a panic ends the process (D18), so a crash
  takes a second of typing, not the whole of it. ⚠️ The edit goes on: the note shown stays as it
  was read until a field is left (`Opened::ahead`), or its fields panel and its history would move
  the text under the hand; nothing is formatted; a tag half typed is not one; and the language of
  a first content is read from the whole, once it is left.
- **Every field goes through one patch** (`state::notes`, a `NotePatch`).
- **The code is `widgets::editor`**: a `text::Buffer` drawn line by line, only the lines on screen
  laid out, so a 2 MB snippet types like a short one. It owns its undo history, the input method,
  the gutter and the hanging indent of wrapped lines, which egui's `TextEdit` cannot do; the keys
  it handles are taken out of the frame's input (D14), so its `Ctrl+Z` never reaches the canvas. A
  text changed from outside (a revision, a format) is one step of its history; a new note is a
  new history.
- **Tab stays in the code**: one level at a caret, one level on every line of a selection,
  Shift+Tab one back. A level is Preferences → Editor (`codeIndent`), by the language unless forced
  (`language::indent_unit`: a tab for Go, four spaces for Python, Rust, Java, C#, PHP and C, two
  elsewhere). **Escape leaves the code before it closes anything.**
- **Long lines scroll sideways**; `codeWrap` wraps them, a wrapped row continuing past its line's
  indentation.
- **The find-and-replace bar** (`search_bar.rs`, Ctrl+F; Ctrl+H with the replacement): the count
  (capped at 1 000), next and previous, case, whole word, expression, replace one or all (one step
  of the history). In a Note it searches each block's characters, its marks unseen (`Searchable`).
  Past 200 000 characters, counting waits for a pause. Go to line is Ctrl+Alt+G.
- **Deletion is two clicks** in the toolbar, never a blocking dialog.
- **The header folds; the fields fold apart.** The editor never folds anything by itself:
  folding at the first keystroke would move the line being read.
- Where the note lives — its space, then its folder — stays together, since moving the space
  clears the folder (`NotePatch::apply`). The attachments have their own write cycle
  (`state::attachments`) and do not travel inside `Note`.

## Creating a note writes nothing

« + New note » opens the editor on a **draft** that has no id: a blank note per opening would
turn the canvas into a pile to tidy. The draft holds every change — pinned, filed, prioritised
included — and is created once it is worth keeping (a title, a body, a tag, a pin, a deadline, a
priority); closed untouched, it is dropped (`state::editor`).

- ⚠️ **One creation, whatever arrives meanwhile**: what is written while that creation is in
  flight waits for its id and is sent after, so one close never creates two notes.
- Attaching a file needs a row, so it writes the draft first: a note you attach a file to is not
  empty.
- **Which kind**: the caller's word when it names one (the « New » menu, the canvas keys), else the
  preference `defaultNoteKind` (a snippet until changed).

## Revisions: the body before the edit

The trash protects a deletion; revisions protect an edit, so that a snippet that works can be
touched without fear. `note_revisions` follows the trash's shape: a retention, a prune on write,
a cascade with the note.

| What                     | Kept?   | Why                                                                                     |
| ------------------------ | ------- | --------------------------------------------------------------------------------------- |
| the **body**             | yes     | the usual case and the cheapest; title, tags and language are rarely what one wants back |
| a todo list, a drawing   | no      | items are a second table; a scene compares as no text                                  |
| the last `KEEP` (20)     | yes     | ⚠️ a **count**, not a time window: a bound predictable for storage                       |
| in an export             | **no**  | a bundle would grow by the cap; a note restored elsewhere arrives without its history  |

The first is held by a test (`a_checklist_or_a_drawing_keeps_nothing`); the second by
construction: a bundle has no field for a revision.

- **Taken inside `notes::store::update`**, in the same transaction, **before** the row moves
  (`revision::worth_keeping`). ⚠️ `record` skips a body equal to the newest kept one: one session
  writes the same body several times (blur, close).
- **One version an edit, not one a write**: an edit written as its typing rests says so
  (`NotePatch::same_edit`), and keeps the body it started from alone. Twenty pauses would
  otherwise take the whole history.
- ⚠️ `content` is **sealed**, like the column it copies.
- ⚠️ The list orders by **`rowid`**, not `taken_at`: two revisions can share a millisecond.
- ⚠️ **Going back is irreversible.** The note takes the kept body, and that body and every newer
  one leave the history (`revisions::discard_from`). So **a row opens a preview**
  (`revision_diff`: `DiffLine`s — kept, restored, dropped, and unchanged runs folded — computed
  with `similar`), which says what goes and carries the restore button, drawn destructive.
- `restore_revision` does **not** touch `updated_at`, and `content_of` narrows on the note id as
  well as the revision's: one note's history is never reached through another.
- **On screen** (`overlays::editor::revisions`, `state::note_revisions`): a fold under the body,
  shown only when there is something to show; the preview replaces the list, never sits beside it.

## The trash, and undoing a deletion

Deleting is **not** destroying. `delete_notes` stamps `deleted_at`; `notes::trash::RETENTION`
(30 days) decides when they really go.

- **Every read filters `deleted_at IS NULL`** (the index holds live notes only).
- **Purging is restricted to notes already in the trash**: nothing shortens the reprieve.
- **The retention applies even if nobody opens the panel**: the unlock sweeps, and `list_trash`
  purges what expired before answering.
- The purge date is **derived**, never stored, so a retention changed later is followed.
- The panel is searched like the canvas (`view::fold`, `view::matches_search`), and
  `restore_trash(search)` puts back exactly what the list shows. Emptying stands aside while the
  trash is searched: it would erase notes the person cannot see.

**The undo** (`state::undo`, → "Selection, undo and the trash"): a reversible write records what
it changed and the bar offers it for 8 s.

- `api::undo::Reversible` is an enum — a deletion, a move, a tagging, a filing, a priority, an
  arrangement… — matched exhaustively, so a new kind does not compile until it says how to put
  itself back.
- ⚠️ Each carries **what the core answered**, never what the interface guessed: undoing a tag a
  note already carried would take away what the batch never gave.
- A batch that changed nothing opens no bar.
- ⚠️ **The bar and the record are two things**: the timer hides the bar, the record stays for
  `Ctrl+Z` until another write replaces it or the bar is dismissed by hand. Escape takes it back
  only while the bar is up, and the bar names the key.

## Multiple selection and bulk actions

`Ctrl`-click, `Shift`-click and `X` tick cards, as in a file list (→ "Selection, undo and the
trash"). **One picker moves notes anywhere** (`notes::destinations` over `widgets::place_picker`):
a space (`move_notes`), a folder of any space (`move_notes_into`), or out of its folder
(`file_notes`), the last three places used at the top (`LibraryCaches.recent_moves`).

- **One call for the whole batch** (`move_notes`, `tag_notes`, `delete_notes`…): a stale id gives
  a partial result rather than failing the lot. Tagging **adds**, never replaces.
- ⚠️ **They answer what they changed**: the placements the notes left, the `(note, tag)` pairs
  inserted, the priorities moved. That is what `move_notes_back`, `untag_notes` and
  `restore_priorities` undo, exactly. Which notes already carry a tag is decided in SQL with the
  insert's own comparison (`NOCASE` folds ASCII only, as `eq_ignore_ascii_case` does).
- **Triage never moves `updated_at`**: moving, filing, tagging, pinning (`set_pinned`) and giving
  a priority (`set_priority`) are not editing. That is why the priority and the pin of a stored
  note never travel in a `NotePatch`; only a draft takes them as fields.
- **A priority** (`notes::priority::Priority`, plain like `kind`) is said three ways on screen: the
  card's bars, the level's name, a hue only repeating them. It is set from the card's menu (a
  sub-menu, opening on the current level), the digits 0–4, the editor and the selection.

## Reordering a list

A list's items are reordered by their grip, **dragged with the pointer or moved by `Alt+↑/↓`**:
every drag has its keyboard twin (`overlays::editor::checklist`). The gesture commits on release,
in one write of the whole list. A row is dragged only while every item is shown.

## `{{fields}}` in a snippet

`psql -h {{host}} -p {{port=5432}}` is worth copying **filled in**. What counts as a field is
decided in `notes::placeholder` alone (D10): the name is `[A-Za-z0-9_-]`, so `{{ user.name }}` in a
template is no field.

- **Marked where they are written**: `placeholder::spans` answers each token's range and its
  default's (UTF-16 units, the editor's offsets); the code field marks them after a pause (amber
  token, dimmed default), nothing past 200 000 characters. A card marks them too
  (`api::notes::field_ranges`).
- **The values are the note's** (`note_placeholders`, `(note_id, name)`, case-sensitive),
  written by `set_placeholder_values` and merged into the fields the text holds
  (`placeholder::parse`). The **text** decides which fields exist; a value left empty is not
  stored; writing a value does **not** touch `updated_at`.
- **A value can belong to no note**: the preferences' Variables page edits `global_placeholders`.
  Resolution is **note value → global variable → default in the text**
  (`placeholder::resolve`). ⚠️ A global reaches a card as its field's `default_value`, never as
  `value`: copied into the note, it would freeze there the day the variable changes.
- **`fill_placeholders`** takes the text and the values, no note id: the palette fills an unsaved
  draft as readily as a stored note.
- **Two places hold the same values**: the editor's fields panel over the body
  (`overlays::editor::fields`: each field, how many are filled, the body shown filled; folding it
  ends the preview), and the fields form a card's ⚡ and the palette open
  (`overlays::placeholder_form`). An empty field is a **suggestion** shown as a hint, never a
  typed value. « Copy as is » is one click away, for the note that only looks templated.

## Global tag management

Free tags drift (`auth`, `authentication`, `Auth`). `list_tags` answers each tag with the number
of live notes carrying it, and **renaming onto an existing tag is a merge** (`rename_tags`).

- `notes::store::retag` sweeps the target along with the sources and rewrites it, which is what
  makes a case correction (`auth` → `Auth`) work under `NOCASE`; `updated_at` is left alone.
- ⚠️ **Nothing corpus-wide runs before saying what it touches** (`state::tags`): the core counts
  the notes (`count_notes_tagged`, distinct — a note with two of the tags is one note — and
  trashed ones too, like the rename it announces), and only the confirmation writes. A count that
  cannot be read proposes nothing.
- ⚠️ The confirmation **replaces** the actions, so a second click on the same spot cannot confirm
  it. A **merge** says it cannot be undone: once `auth` and `Auth` are one row, nothing knows which
  note carried which.

## Attachments

An attachment is a file **beside** a note: a record in the database, the bytes sealed in the
library's `attachments/` under a name derived from the record's id (→ "Attachments, and the one
plaintext copy").

- **Read one at a time, on demand** (`read_attachment`). `state::attachments` follows the note
  open and holds no bytes but the one image shown, decoded on `compute`, from D28's closed list
  (`is_shown`); anything else offers « Open ». ⚠️ Any picture from outside goes through its
  `decode`, which draws it within `LARGEST_SIDE` (4 096 px): a graphics card takes no texture past
  8 192, and handing it one ends the process.
- **Three ways in**: the picker, a file dropped on the window (`RawInput::dropped_files`), an image
  pasted into the editor (`Event::PasteImage`, encoded by the core, `attach_image`,
  `model::encode_png`). **Two ways out**: `decrypted_copy` opened by the system's program, or
  `save_attachment` where the person asks. ⚠️ A file whose name is not that of a document known
  (`Attachment::may_run`) is asked about first: the copy carries no mark of where it came from, so
  the system would run a program received in an import without a word.
- A file waits until the note has a row: the draft is written for it, a dialog cancelled writes
  nothing.
- The strip's preview is capped so it never pushes the editor off screen; a click opens it at its
  size (`overlays::image_lightbox`), from the picture the strip already holds.
- **The file before the record**, the record rolled back with the file on failure; a file without
  a record is swept at the next launch (`attachments::files::sweep_orphan_files`). Purging a note
  collects its file names before the `DELETE`, since the cascade takes the records.
