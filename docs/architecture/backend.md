# Backend and events (interface ↔ core)

How the window calls the core and gets its answers: the three queues, frames and actions, notifiers, the widget kit, errors, the language, service functions and validation. [Home](README.md)

The interface calls the core in the same process, through **one façade**, `ui::api` — the only
place that names an engine function, one file per feature, each function choosing its queue
once — and **one backend**, `ui::Backend`, which owns the `Arc<Engine>` and its tokio runtime.
The UI thread does no I/O, crypto or waiting: every call returns a `Pending<T>`, polled each
frame (`poll` answers once), and the worker that resolves it wakes the window.

| Queue     | For                                                    | Runs on                        |
| --------- | ------------------------------------------------------ | ------------------------------ |
| `db`      | anything touching the database or the index, reads too | the core's one db thread (D11) |
| `compute` | pure work: formatting, a tool, highlighting, decoding  | rayon's pool                   |
| `spawn`   | the network, and what chains db jobs around it         | tokio                          |

⚠️ `Backend::db` **queues at the call** (`engine::db::submit`), on the UI thread: two writes sent
one after the other run in that order. Handing the job to a task that queued it later let two
of them swap. A panic ends the process (D18), so no queue answers for one; an `Answer`
dropped without a word — a task dropped as the runtime stops — still answers `Unavailable`,
so **no `Pending` is ever left unanswered**. Dropping a `Pending` does not stop work begun on the database.
Every call, on any queue, is logged as it answers (→ "What the core was asked").

Creating or unlocking a library is a `spawn` that runs the vault's db job and then starts
`index::fill`, which fills the index a slice a job behind the gate. What the core says unasked
(`EngineEvent`) and what a second launch asks arrive on the input channel, drained at the start
of each frame. State tests run against the real core on a temporary profile and wait with
`Backend::settle()` — a condition, never a duration (`ui::testing`).

## Data access

**Nothing but `ui::api` names an engine function.** One file per feature (`api/notes.rs`,
`api/spaces.rs`, `api/http.rs`…), each function choosing its queue once and answering a
`Pending` (→ "Backend and events"); states call `api`, screens call neither. A state test runs
those functions against the real core on a temporary library, so there is no repository to fake
and no double to keep in step: only the platform is faked.

There is deliberately **no function returning the raw list of notes** — offering one would invite
a caller to filter it again. That holds even for export: `export_notes` returns a _count_, and
the note list it assembled never leaves the core.

Deleting a space takes a **refuge** rather than an id alone: a one-argument signature would make
data loss the default, since the schema cascades. Moving a single note goes through `move_notes`
like a selection, so the card menu and the editor offer the same undo; `space_id` stays in
`NotePatch` for a draft, which has no row to batch. A space deleted bumps the `Revision`, so the
canvas asks again even when its query did not mention that space.

## The concurrency rules

These are all of them: one that is not here does not exist. There is one user and one process per
profile (D16), so what runs at once is the interface, which must never wait; two writes sent close
together; HTTP sends; and a library changed while something runs.

1. **One worker for the database** (D11). Everything that touches the database or the index goes
   through the queue, in the order it was sent: from the interface by `Backend::db`, from a send by
   `db::run`. A job of the queue never waits for another one, which would lock both, nor for the
   network.
2. **A long operation holds the queue, not the interface.** Export, import, backup, restore and a
   change of passphrase take the time they take; a search typed meanwhile answers after. The index
   is filled by slices, between which a search slips in.
3. **Snapshots are not changed in place.** The index holds `Arc<IndexedNote>`s, and a write replaces
   one. A view keeps the ones it was given, and is drawn without a lock.
4. **A send is three steps**: read (a db job: inheritance, variables, environment, a copy of the
   cookie jar, the library's number), send (on tokio, never through the queue), write (a db job:
   history, cookies, variables). The last **merges**: cookies are replayed as changes on the jar of
   the moment, variables read again before their writes are applied, so two sends at once lose
   nothing.
5. **The library's number** (D30): a send that ends in another library writes nothing. Opening a
   library or restoring a copy empties the `Mutex` and the index, closes the sockets and cancels
   sends and runs before it touches the files.
6. **Writes are not optimistic**: persist, adopt the answer, bump `Revision`. A stale search is
   dropped (`QueryCell`).
7. **The UI thread waits once**: at exit, the window hidden, for the queue to drain (D19).

Left out on purpose: an asynchronous database, a connection pool, a version number per row, an actor
framework, the cancelling of a db job that has begun, and a parallel read path while no measure asks
for one.

## State between frames

`ui::state::AppState` is the root of what the interface remembers; each screen's state joins it
as the screen is ported. Three pieces replace the reference's `resource()`, `linkedSignal`,
`OneInFlight`, `NotesRevision` and the reload of the page:

- **`QueryCell<P, T>`**: a value asked of the core again whenever its parameters change, compared
  by value. `want(params)` records what the screen depends on; `update(launch)`, once a frame,
  adopts the answer that arrived — unless newer parameters were wanted since, a stale search is
  dropped — and asks for what is wanted when nothing is in flight. **One call in flight, the
  latest waiting**; the last value stays while the next loads, and after an error.
- **`Revision`**: bumped after every write the interface adopts, and part of the parameters of
  every query that reads notes, so the list and the board ask again together.
- **`LibraryCaches`**: the one field holding every cache of a library's content (D17).
  `AppState::reset_library_scope` empties it and **egui's whole widget memory** — a text field's
  undo history holds what was typed — then puts the application's look back, which outlives a
  switch. Not wiped byte by byte: the threat model says so.

## A frame, its actions and its keys

`DevNotesApp` does the same thing every frame, in this order: `logic` drains the
inputs (engine events, a second launch's `reveal` or `action <name>`), adopts the answers that
arrived and asks the `QueryCell`s again; `ui` draws, then reads the keys the widgets left, then
applies the actions. **Drawing never changes the state**: it reads a screen's state, may change
its view (text being typed, a menu open, a scroll), and pushes `Action`s — `Action::App` for the
frame (an area, the look), `Action::Global` for what comes from outside the window (capture, new
note, palette, quit); each area's own variant joins when the area is ported. `AppState::apply`
runs them at the end of the frame, in the order pushed.

**One order for the keyboard** (D14, `ui::keys`). An input method composing keeps every key; the
focused widget consumes what it handles while drawing; then `keys::dispatch` reads what is left
by level — the top modal, then the area on screen, then the application (`keys::APPLICATION`:
`Ctrl+1/2/3`) — and the first level that knows the key takes it and consumes it. While a text
field has the focus, only the entries marked `while_typing` are read: the « editable target »
guards of the reference, written table by table. A binding reads its key **by position** (a W3C
`code`: on AZERTY the key that types « & » is still `Ctrl+1`) or **by character** (the canvas's
keys), and its modifiers exactly. egui's keyboard zoom is off, as the WebView's was; Tab keeps
egui's focus navigation.

**At the exit** the db queue is drained — the one wait the UI thread is allowed (D19):
`Backend::drain` queues a last job and waits up to 30 s for it, so everything sent before it
(drafts, an import, a restore) has run; then the geometry is written.

## Preferences, settings and the notifiers

The two `preferences.json` keep the reference's format — one flat object of `devnotes.*` keys,
each a string.
`services::preferences::Preferences` keeps every key it read, those this version does not know
included, and is written staged then renamed. The code names a key without its prefix
(`"notes.activeSpace"`): `Preferences` puts the slug before it (D36). The application's file is read by `main` before
the window exists; the open library's (`devnotes.notes.*`) is read again on the db queue each
time a library opens (`AppState::reset_library_scope`). Both are written on the db queue, so two
changes in a row land in that order.

`services::settings::Settings` is the typed part (locale, theme, density, the last area), read
with defaults for anything unknown and written back without touching the rest; a setting joins
it with the screen that reads it. `SettingsDraft` is what the preferences panel edits: only the
theme and the density are previewed before « Apply », and the native side reads the applied
settings, never the draft.

`services::time`: an injectable `Clock` (`SystemClock`, a `FakeClock` in tests) and
`relative(at, clock)`, which answers the label and **how long it holds**, the next frame asked
for exactly then. `services::status::StatusNotifier` keeps the toasts' last reports, numbered so
the same words said twice show twice; `services::errors::ErrorNotifier` the last failures, the
same one once: the sentence its code says (an exhaustive `match` on `ErrorCode`, a code with variants
choosing its sub-key by one parameter), or the action's own when the code says nothing better.
⚠️ The error's `detail` never goes to the screen, and to the log only through `AppError::for_log`:
the code alone, its detail too where no variant carries a name, a file, a URL or a script's words.

## The widget kit

`ui::widgets` replaces the reference's `shared/`: components painted by hand after its CSS,
reading the theme and nothing else. **Every one goes through `widgets::interact`**, which
allocates at least 24 × 24 px for anything clickable (WCAG 2.5.8), gives the AccessKit node its
role and name, sets its `author_id` — the `data-testid` its Angular twin had, which kittest and
the e2e driver find it by — and paints the focus ring. `egui::Ui::interact` is refused
elsewhere by `disallowed-methods` (`crates/ui/clippy.toml`), which is what `focus-rings.test.mjs`
checked. A text field carries its accessible name apart from its hint: kittest refuses a field
without one.

- `Button`: `Outline` (a dialog's action — `surface` at 6 px, 6 × 12, 12 px, amber under the
  pointer), `Filled` (the primary, solid amber), `Quiet` (text alone, filled when pressed),
  `Destructive` (**red at rest**, `bg-3` and a red edge when armed or hovered); `.large()` is the
  gate's submit. `IconButton`, `SplitButton`, `RailToggle` (32 px).
- `Chip`, `priority_dot`, `hue_badge` (the hue in the label, a neutral fill, a hairline in the
  hue), `Kbd`, `spinner`. A note's kind is not a badge: `notes::ui::kind_icon` is its icon on a
  tile of its hue (Snippet olive, the one hue no language uses), named for the screen reader, and
  `kind_tile` the same drawing wherever a kind is chosen beside its word (« New note », the
  palette).
- `Segmented` (the segment on is filled, its label bright), `TextField` (the reference's
  `.input`: 9 × 11 on `bg-1`, red when refused), `SearchField`, `Checkbox`. A segment of a
  `Segmented`, as an entry of a `ChoiceMenu`, wears `{author_id}-{key}` once the control is
  `keyed` — the stored spelling of its value, or `widgets::variant` (`http-auth-kind-bearer`) —, and
  its place among the options otherwise: a menu reordered then keeps what a test picks.

- `menu` (an `egui::Popup` on the reference's surface: `bg-2`, 8 px, 4 px inside, the dropdown's
  shadow): the first entry takes the focus, egui's arrow navigation walks the rest, → opens a
  sub-menu and ← comes back, Escape closes. ⚠️ egui keeps **one** popup in its memory — the parent —
  so a sub-menu keeps its open state apart. `ChoiceMenu` names its value (`Naming::Value`) or its
  own label, and from `FILTER_FROM` (9) entries puts a filter on top that takes the focus.
- `DialogStack` and `dialog`: one rung per layer of `dialog.model.ts` (editor … passphrase), the
  higher drawn over the lower and served first by Escape; an `egui::Modal` blocks what is under it
  and keeps Tab inside; the fitted frame is `bg-1`, 14 px, `line`, the overlay's shadow, 480 px,
  over a solid scrim. The focus goes back to the opener — **the frame after**, once no modal
  layer blocks it (`DialogStack::begin_frame`), since egui drops a focus given while one does.
- `virtual_list` (uniform rows, only those in view drawn — 30 000 rows draw fewer than twenty),
  `code_viewer` (read-only, numbered in `line_no`), `rail_frame` and `split_handle` (a drag or the
  arrows, 16 px a press, within bounds), `tooltip` (drawn), `release_notes` (the core's runs:
  plain, strong, code).

Hover colours ease over `motion::FAST`; a disabled control is drawn at half strength.
`DEVNOTES_LOOK=<dir> cargo test -p ui widgets::tests::look` renders the kit in both themes, to
look at.

## Errors are codes

A service function returns `Result<T, AppError>`, never `Result<T, String>`. An `AppError`
(`crates/engine/src/error.rs`) carries a stable **code**, its interpolation **params** and a
technical **detail**:

```json
{ "code": "duplicateSpaceName", "params": { "name": "Perso" }, "detail": "Un espace nommé …" }
```

Business rules live in the core, and a message written there would be one language in an
interface showing another; branching on a cause would mean parsing a sentence that breaks at
the first rewording.

**`AppError` appears in service signatures and nowhere else.** Helpers answer `StorageError` or
`ValidationError`, and the service function's `?` is the one translation. A file failure is
named after what it was about through `error::FileContext` —
`fs::write(&path, bytes).context(path.display())?` — which builds the `"<what>: <error>"`
detail every `StorageError::File` carries.

**The interface translates by an exhaustive `match`** on `ErrorCode`
(`ui::services::errors::ErrorNotifier`), so a code added in the core does not compile until it
has its key in both locales. A named cause wins over the attempted action — « this note no longer
exists » beats « could not save the note », which would leave the user retrying something that
can never succeed; the action's own sentence is the fallback when the cause adds nothing
actionable. ⚠️ The `detail` never goes to the screen; the log has it through `AppError::for_log`, for
the codes that carry nothing typed.

Three codes exist for what happens **outside** the database: `attachmentNotFound`, `fileAccess`
(reading, copying or writing a file — attachments, export and import all land there) and
`importFormat` (a file offered as a bundle that is not one, or one written by a newer version).
Each has a different thing to tell the user, and only `importFormat` means « choose another
file ». A schema too recent for the binary has no code: it can only happen while a library
opens, and the gate says it.

## The language is detected, not asked for

`notes/language.rs` (`Language`, a `closed_enum!`) is the known list; the interface's table of
labels, hues and grammars (`ui::notes::language`) is an exhaustive `match` on it. An unknown
value read from disk degrades to `txt` instead of failing the load.

Detection reads the content and returns one of the languages; without it every note is born
`txt` and the format rail only serves people who remember to touch the select.

- `txt` doubles as **« nothing chosen »**, and detection runs on the moments a snippet acquires
  its first content: `language::for_draft` on a draft that reaches `create_note` as `txt` (the
  capture shortcut, which pastes and creates in one go, and a new snippet whose body is committed
  before its title); `language::after_patch`, when a patch fills the empty body of a snippet left
  `txt`; `detect_language`, asked when text is **pasted** into an empty Note: code turns it into
  a snippet, written with the content and the kind in one patch.
- **A Note is never read for a language.** It is where prose is typed. Once a snippet has
  content, nothing is guessed either: re-detecting on every write would take the select back
  from the user.
- The heuristics are cheap and **allowed to be wrong**: the result is a starting value the editor
  can change (→ "Syntax highlighting" for how it scores).

## The service functions

- **Three families**: a **data** function (`fn name(engine: &Engine, …)`,
  synchronous, run on the db queue), a **network** one (`async fn name(engine: Arc<Engine>, …)`,
  which reaches the queue through `db::run` and never holds the lock while it waits), and a pure
  **tool**, run on `compute`. `ui::api` gives each its queue once.
- A module holding service functions is `pub`; everything else is `pub(crate)` or narrower, so
  that `dead_code` and `unreachable_pub` still have something to say.
- They are **adapters**: validate the input, lock, delegate, translate the error. One that grows
  is a sign a rule was written in the wrong place.
- `crates/engine/tests/` calls them on an engine over a temporary profile, the way the interface
  does.

The service functions, grouped by the feature that owns them (`crates/engine/src/<feature>.rs`):

| Feature       | Functions                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `notes`       | `count_notes_tagged`, `create_note`, `delete_notes`, `delete_tags`, `empty_trash`, `fill_placeholders`, `get_note`, `list_global_placeholders`, `list_revisions`, `list_tags`, `list_trash`, `move_notes`, `move_notes_back`, `purge_notes`, `query_notes`, `rename_tags`, `restore_notes`, `restore_revision`, `revision_diff`, `seed_samples`, `set_global_placeholders`, `set_placeholder_values`, `tag_notes`, `untag_notes`, `update_note` |
| `spaces`      | `count_space_contents`, `create_space`, `delete_space`, `list_spaces`, `pin_space`, `rename_space`                                                                                                                                                                                                                                                                                                                                              |
| `folders`     | `arrange_board`, `board_view`, `count_folder_contents`, `create_folder`, `delete_folder`, `file_notes`, `file_notes_back`, `list_folders`, `recolour_folder`, `rename_folder`, `save_board_layout`                                                                                                                                                                                                                                              |
| `attachments` | `attach_clipboard_image`, `attach_file`, `delete_attachment`, `list_attachments`, `open_attachment`, `read_attachment`, `save_attachment`                                                                                                                                                                                                                                                                                                       |
| `transfer`    | `count_export`, `export_is_protected`, `export_notes` (over an `ExportScope`: the library, a space or a selection), `import_notes`, `share_notes`                                                                                                                                                                                                                                                                                               |
| `vault`       | `change_passphrase`, `create_vault`, `unlock_vault`, `vault_state`                                                                                                                                                                                                                                                                                                                                                                              |
| `libraries`   | `create_library`, `delete_library`, `list_libraries`, `open_library`, `rename_library`                                                                                                                                                                                                                                                                                                                                                          |
| `backup`      | `list_backups`, `restore_backup`                                                                                                                                                                                                                                                                                                                                                                                                                |
| `recovery`    | `archive_locked_library`, `set_aside_damaged_library`                                                                                                                                                                                                                                                                                                                                                                                           |
| `changelog`   | `app_changelog`                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `desktop`     | `hold_quit`, `set_global_shortcuts`, `release_global_shortcuts`, `set_window_behavior`, `sync_tray`                                                                                                                                                                                                                                                                                                                                             |

The guarantees the interface relies on (persisted value returned, `Err` on an unknown id,
"absent field means unchanged" for patches) are implemented in each feature, and tested there.
The batch functions return what they changed rather than a `Result` per note: a selection can hold an
id that has gone stale, and failing the whole batch for one of them would be worse than a
partial result.

`fill_placeholders` is pure (called on `compute`), so the palette can fill an unsaved draft as
easily as the note it just opened.

`delete_space` takes a **refuge** (`target_space_id`). The refuge is not optional: `notes.space_id` carries an `ON DELETE CASCADE`, so a bare delete would take
the notes with it. `spaces::store::delete` moves them and drops the space in one
transaction, in that order — with `HeldNotes::Trash`, the live notes are trashed before the move,
or the refuge's own would be among them — and deliberately leaves `updated_at` alone — the canvas orders on
that column, and refreshing it would float the whole absorbed space to the top as if every
note had just been edited. A space cannot be its own refuge (`spaces::model::validate_move_target`);
the cascade would take the notes back out one statement after the move.

`query_notes` takes a `NotesQuery` (space, search, quick filter, tags, languages, `now`,
`tz_offset_minutes`) and returns a `NotesView` (sections, `available_tags`,
`available_languages`, `is_filtering`, `matched`), shared as an `Arc` snapshot. The pair `is_filtering` + `matched` is what lets the UI distinguish
"no results" from "this space is empty" without recomputing anything. It reads the in-memory index
(`index::NoteIndex`), never a sealed column, and `notes::view::build` applies the rules.

**Tags and languages are both facet rails**, and behave identically: union semantics (a note
passes if it carries _at least one_ of the selected values), facets scoped to the space rather
than to the current filter, and a selection counts as `is_filtering` — which collapses the
canvas into a single flat `results` section. The quick filters (pinned / untriaged) do not:
they narrow a view that stays chronological. One asymmetry: selected tags go through
`notes::model::normalize_tags` before they are compared, selected languages do not — a language is picked
from a closed list, not typed, and `notes::language` compares it exactly.

**The JSON shape that is still written** — the export bundle, the stored preferences, a
request's document — is pinned by tests in the models (`notes/model.rs`, `spaces/model.rs`,
`tests/formats.rs`): camelCase keys, a lifecycle as `{"kind":"expires","at":…}`. A serde
attribute deleted by accident fails `cargo test`. Only what is written derives serde: a type the
interface receives as a Rust value has no JSON shape.

## Input validation

The core validates what the interface already constrains, because a rule held only by a form
is not held at all. `error.rs` defines a `ValidationError` carrying the offending
`field`; service functions call `draft.validate()` / `draft.validated_name()` before touching the
connection, and `AppError` turns the refusal into `invalidInput` with `{{field}}`. ⚠️ That field
is a name of the code: the interface never shows it, and an `invalidInput` falls back on the action's
own message. What a person can actually run into gets a code of its own — a file past what an
attachment may weigh is `fileTooLarge`, with its name and the limit in megabytes
(`ATTACHMENT_MAX_MEGABYTES`, which the attachment strip also says).

What is checked: `language` against the known list (an arbitrary value would be unreadable by an
older build), a space name trimmed and non-empty (`COLLATE NOCASE` folds case but not
whitespace, so `"Personal "` would otherwise sit beside `"Personal"`, identical on screen), and
`NotesQuery.now` as a parseable instant — falling back to another clock would silently
re-cut every section on a different day.
