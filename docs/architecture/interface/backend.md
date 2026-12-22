# Backend and events (interface ↔ core)

How the window calls the core and gets its answers: the three queues, frames and actions, state
between frames, the notifiers, the widget kit, errors, and the service functions.
[Home](../README.md)

**In short**

- `ui::api` is the only place that names an engine function; `ui::Backend` owns the
  `Arc<Engine>` and its runtime.
- Every call answers a `Pending<T>`, polled each frame; the UI thread never waits.
- Three queues: `db` (in order, one thread), `compute` (pure work), `spawn` (the network).
- A service function validates, locks, delegates and translates its error into a code.
- The interface translates every code by an exhaustive `match`: a new code does not compile
  until both languages have its sentence.

## Backend and events

The UI thread does no I/O, crypto or waiting (D11, D12): every call returns a `Pending<T>`,
polled each frame (`poll` answers once), and the worker that resolves it wakes the window.

| Queue     | For                                                     | Runs on                         |
| --------- | ------------------------------------------------------- | ------------------------------- |
| `db`      | anything touching the database or the index, reads too  | the core's one db thread (D11)  |
| `compute` | pure work: formatting, a tool, highlighting, decoding   | rayon's pool                    |
| `spawn`   | the network, and what chains db jobs around it          | tokio                           |

- ⚠️ `Backend::db` **queues at the call** (`engine::db::submit`), on the UI thread: two writes
  sent one after the other run in that order.
- **No `Pending` is ever left unanswered**: a panic ends the process (D18), and an answer dropped
  without a word (a task dropped as the runtime stops) answers `Unavailable`. Dropping a
  `Pending` does not stop work begun on the database.
- Every call is logged as it answers (→ "What the core was asked").
- Creating or unlocking a library is a `spawn` that runs the vault's db job, then starts
  `index::fill` behind the gate.
- What the core says unasked (`EngineEvent`) and what a second launch asks arrive on the input
  channel, drained at the start of each frame.
- State tests run against the real core on a temporary profile and wait with
  `Backend::settle()`: a condition, never a duration (`ui::testing`).

### Data access

**Nothing but `ui::api` names an engine function**: one file per feature (`api/notes.rs`,
`api/http.rs`…), each function choosing its queue once. States call `api`; screens call
neither. A state test runs those functions against the real core, so there is no repository to
fake: only the platform is.

- There is **no function returning the raw list of notes**: offering one would invite a caller
  to filter it again. Even export answers a count; the list never leaves the core.
- Moving a single note goes through `move_notes`, like a selection, so the card menu and the
  editor offer the same undo. A space deleted bumps the `Revision`, so the canvas asks again even
  when its query did not name that space.
- A pure core function whose input the screen bounds, under a millisecond, may be called
  directly — still through `api/` (detecting the language of a paste,
  `notes::language::from_content`).

## The concurrency rules

These are all of them: one that is not here does not exist. One user, one process per profile
(D16); what runs at once is the interface (which never waits), writes sent close together, HTTP
sends, and a library changed while something runs.

1. **One worker for the database** (D11). Everything that touches the database or the index goes
   through the queue, in the order it was sent: from the interface by `Backend::db`, from a send
   by `db::run`. A job never waits for another job, nor for the network.
2. **A long operation holds the queue, not the interface.** Export, import, backup, restore and a
   change of passphrase take the time they take; a search typed meanwhile answers after. The
   index fills by slices, between which a search slips in.
3. **Snapshots are not changed in place.** The index holds `Arc<IndexedNote>`s, a write replaces
   one, and a view keeps the ones it was given: it is drawn without a lock.
4. **A send is three steps**: read (a db job), send (on tokio), write (a db job). The write
   **merges**: cookies replayed on the jar of the moment, variables read again before they are
   written, so two sends at once lose nothing.
5. **The library's number** (D30): a send that ends in another library writes nothing. Opening a
   library or restoring a copy empties the `Mutex` and the index, closes the sockets and cancels
   sends and runs before it touches a file.
6. **Writes are not optimistic**: persist, adopt the answer, bump `Revision`. A stale search is
   dropped (`QueryCell`).
7. **The UI thread waits once**: at exit, the window hidden, for the queue to drain (D19).

Left out on purpose: an asynchronous database, a connection pool, a version per row, an actor
framework, cancelling a db job that has begun, a parallel read path no measure asks for.

## State between frames

`ui::state::AppState` is the root of what the interface remembers. Three pieces carry it:

- **`QueryCell<P, T>`**: a value asked of the core again whenever its parameters change,
  compared by value. `want(params)` records what the screen depends on; `update(launch)`, once a
  frame, adopts the answer that arrived — unless newer parameters were wanted since — and asks
  for what is wanted when nothing is in flight. **One call in flight, the latest waiting**; the
  last value stays while the next loads, and after an error.
- **`Revision`**: bumped after every write the interface adopts, and part of the parameters of
  every query that reads notes, so the list and the board ask again together.
- **`LibraryCaches`**: the one field holding every cache of a library's content (D17).
  `AppState::reset_library_scope` makes the state anew when the library changes, keeping only the
  fields it names, the application's: one it does not name goes with the library. It empties
  **egui's whole widget memory** (a text field's undo history holds what was typed), then puts the
  look back. Not wiped byte by byte: the threat model says why.

## A frame, its actions and its keys

`App`, every frame, in this order:

1. `logic` drains the inputs (engine events, a second launch's `reveal` or `action <name>`, the
   tray, a global key), adopts the answers that arrived and asks the `QueryCell`s again;
2. `ui` draws — reading state, changing views, pushing `Action`s;
3. reads the keys the widgets left (→ "The keyboard");
4. applies the actions in the order pushed, through `AppState::act`.

An `Action` is `App` (an area, the look, the rails), `Gate`, `Notes`, `Http`, `Tools`, `Menu`,
`Palette` or `Global` (what comes from outside the window: capture, new note, palette, quit).
egui's keyboard zoom is off; Tab keeps egui's focus navigation.

**At the exit** the db queue is drained — the one wait the UI thread is allowed (D19):
`Backend::drain` queues a last job and waits up to 30 s for it (→ "Closing is not quitting").

## Preferences, settings and the notifiers

- **`services::preferences::Preferences`**: a `preferences.json`, one flat object of string
  values. It keeps every key it read, those this version does not know included, and is written
  staged then renamed on the db queue. The code names a key without its prefix
  (`"notes.activeSpace"`); `Preferences` puts the slug before it (D36). The application's file is
  read by `main` before the window; the open library's on the db queue each time a library opens
  (→ "Two scopes of preference, one prefix apart").
- **`services::settings::Settings`**: the typed part (locale, theme, density, the area, the
  rails…), read with defaults for anything unknown and written without touching the rest.
  `SettingsDraft` is what the preferences panel edits: only the theme and the density preview
  before « Apply », and the desktop reads the applied settings, never the draft.
- **`services::time`**: an injectable `Clock` (`SystemClock`, `FakeClock`) and
  `relative(at, clock)`, which answers the label and **how long it holds**: the next frame is
  asked for exactly then, so « 4 min ago » ages without repainting every frame.
- **`services::status::StatusNotifier`**: the toasts' last reports, numbered so the same words
  said twice show twice.
- **`services::errors::ErrorNotifier`**: the last failures, each once — the sentence its code
  says, or the action's own when the code says nothing better (below).

## The widget kit

`ui::widgets`, painted by hand, reading the theme and nothing else. **Every control goes through
`widgets::interact`**, which:

- allocates at least 24 × 24 px for anything clickable (WCAG 2.5.8);
- gives the AccessKit node its role and name;
- sets its `author_id` — the name kittest and the e2e driver find it by;
- paints the focus ring.

`egui::Ui::interact` is refused elsewhere by `disallowed-methods` (`crates/ui/clippy.toml`). A
text field carries its accessible name apart from its hint: kittest refuses a field without one.

| Family     | Widgets                                                                                                       |
| ---------- | ------------------------------------------------------------------------------------------------------------- |
| buttons    | `Button` (`Outline`, `Filled`, `Quiet`, `Destructive` — **red at rest**; `.large()` for the gate), `IconButton`, `SquareButton`, `SplitButton` |
| marks      | `Chip`, `priority_dot`, `hue_badge`, `Kbd`, `spinner`; a note's kind is `notes::ui::kind_icon` on a tile of its hue |
| fields     | `TextField` (red when refused), `SearchField`, `DateField`, `Checkbox`, `Segmented`                           |
| menus      | `menu`, `ChoiceMenu` (a filter on top from `FILTER_FROM`, 9, entries), `place_picker`                         |
| dialogs    | `DialogStack`, `dialog`, `framed_dialog`, `ask_in_place`, `empty_state`                                       |
| layout     | `virtual_list`, `code_viewer`, `area_room`, `RailWidth`, `split_handle`, `tooltip`                            |
| text       | `widgets::editor` (code), `widgets::rich` (a Note), `json_explorer`, `release_notes`                          |

- A segment of a `Segmented`, like an entry of a `ChoiceMenu`, wears `{author_id}-{key}` once
  the control is `keyed` (the stored spelling of its value), and its place among the options
  otherwise.
- **`menu`**: the first entry takes the focus, arrows walk the rest, → opens a sub-menu and ←
  comes back, Escape closes. ⚠️ egui keeps **one** popup in its memory (the parent), so a
  sub-menu keeps its open state apart.
- **`DialogStack`**: one rung per layer (editor … passphrase), the higher drawn over the lower and
  served first by Escape; an `egui::Modal` blocks what is under it and keeps Tab inside. The
  focus goes back to the opener **the frame after**, once no modal blocks it
  (`DialogStack::begin_frame`): egui drops a focus given while one does.
- Hover colours ease over `motion::FAST`; a disabled control is drawn at half strength.

## Errors are codes

A service function returns `Result<T, AppError>`. An `AppError` (`crates/engine/src/error.rs`)
carries a stable **code** (`ErrorCode`), its **params** and a technical **detail**. A message
written in the core would be one language in an interface showing another, and branching on a
sentence breaks at the first rewording.

- **`AppError` appears in service signatures and nowhere else.** Helpers answer `StorageError`
  or `ValidationError`, and the service function's `?` is the one translation. A file failure
  names its path through `error::FileContext` (`fs::write(&path, …).context(path.display())?`).
- **The interface translates by an exhaustive `match`** on `ErrorCode`
  (`services::errors::ErrorNotifier`): a code added does not compile until it has its key in
  both locales. A named cause wins over the attempted action (« this note no longer exists »
  beats « could not save the note »); the action's sentence is the fallback.
- ⚠️ The `detail` never goes to the screen, and to the log only through `AppError::for_log`: the
  code, and its detail only where nothing typed is in it.
- Three codes are for what happens **outside** the database: `AttachmentNotFound`, `FileAccess`
  (reading, copying or writing a file) and `ImportFormat` (a file that is not a bundle, or a
  newer one). Only the last means « choose another file ». A schema too recent has no code: the
  gate says it.

## The language is detected, not asked for

`notes::language` (`Language`, a `closed_enum!`) is the known list; the interface's table of
labels, hues and grammars (`ui::notes::language`) is an exhaustive `match` on it. An unknown value
read from disk degrades to `txt`.

- `txt` doubles as **« nothing chosen »**. Detection runs when a snippet gets its first content:
  `language::for_draft` on a draft created as `txt` (the capture shortcut, a body committed
  before its title), `language::after_patch` when a patch fills the empty body of a snippet left
  `txt`, and `from_content` on a text **pasted** into an empty Note (code turns it into a
  snippet, kind and content in one patch).
- **A Note is never read for a language**, and a snippet that has content is never guessed
  again: re-detecting on every write would take the select back from the person.
- The heuristics are allowed to be wrong: the result is a starting value (→ "Detecting a
  language").

## The service functions

- **Three families**: a **data** function (`fn name(engine: &Engine, …)`, run on the db queue), a
  **network** one (`async fn name(engine: Arc<Engine>, …)`, which reaches the queue through
  `db::run` and never holds the lock while it waits), and a pure **tool**, run on `compute`.
- A module holding service functions is `pub`; everything else is `pub(crate)` or narrower, so
  `dead_code` and `unreachable_pub` still have something to say.
- They are **adapters**: validate, lock, delegate, translate. One that grows is a rule written in
  the wrong place.
- `crates/engine/tests/` calls them on an engine over a temporary profile, the way the interface
  does.

| Feature       | Service functions (`crates/engine/src/<feature>.rs`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `notes`       | `query_notes`, `get_note`, `create_note`, `update_note`, `convert_note`, `duplicate_note`, `present_note`, `set_pinned`, `set_priority`, `restore_priorities`, `move_notes`, `move_notes_back`, `delete_notes`, `restore_notes`, `list_trash`, `restore_trash`, `purge_notes`, `empty_trash`, `list_tags`, `count_notes_tagged`, `tag_notes`, `untag_notes`, `rename_tags`, `delete_tags`, `remove_tag`, `restore_tags`, `fill_placeholders`, `set_placeholder_values`, `list_global_placeholders`, `set_global_placeholders`, `list_revisions`, `revision_diff`, `restore_revision`, `list_drawings`, `drawing_thumbnail`, `drawing_picture`, `seed_samples` |
| `spaces`      | `list_spaces`, `create_space`, `rename_space`, `pin_space`, `count_space_contents`, `delete_space`                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `folders`     | `list_folders`, `create_folder`, `rename_folder`, `recolour_folder`, `move_folder`, `move_folder_back`, `count_folder_contents`, `delete_folder`, `file_notes`, `file_notes_back`, `move_notes_into`, `board_view`, `save_board_layout`, `arrange_board`                                                                                                                                                                                                                                                                         |
| `attachments` | `list_attachments`, `attach_file`, `attach_image`, `read_attachment`, `save_attachment`, `decrypted_copy`, `delete_attachment`, `sweep_copies`                                                                                                                                                                                                                                                                                                                                                                                  |
| `transfer`    | `count_export`, `export_notes` (over an `ExportScope`: the library, a space, a selection), `export_is_protected`, `import_notes`, `share_notes`                                                                                                                                                                                                                                                                                                                                                                                 |
| `vault`       | `vault_state`, `create_vault`, `unlock_vault`, `change_passphrase`                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `libraries`   | `list_libraries`, `create_library`, `rename_library`, `open_library`, `open_library_directory`, `delete_library`                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `backup`      | `list_backups`, `restore_backup`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `recovery`    | `set_aside_damaged_library`, `archive_locked_library`                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `changelog`   | `app_changelog`, `release_notes`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `docs`        | `docs_index`, `docs_page`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `tools`, `http` | → "The tools: one contract…", "HTTP: requests and their answers"                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

- **The batch functions answer what they changed**, not a `Result` per note: a selection can hold
  a stale id, and failing the whole batch for one would be worse (→ "Multiple selection and bulk
  actions").
- **`delete_space` takes a refuge** (`target_space_id`): `notes.space_id` cascades, so a bare
  delete would take the notes with it. `spaces::store::delete` moves them (or trashes them first,
  `HeldNotes::Trash`) and drops the space in one transaction, leaving `updated_at` alone. A space
  cannot be its own refuge (`spaces::model::validate_move_target`).
- **`query_notes`** takes a `NotesQuery` (space, folder, search, quick filter, tags, languages,
  kinds, priorities, order, grouping, `now`, `tz_offset_minutes`, pinned first) and answers a
  `NotesView` (sections, the facets and their counts, `is_filtering`, `matched`, the card
  decorations), shared as an `Arc`. `is_filtering` with `matched` tells « no results » from
  « this space is empty ».
- **The facet rails** (tags, languages, kinds, priorities) behave alike: a note passes if it
  carries **at least one** selected value, the counts are scoped to the space rather than to the
  filter, and a selection makes `is_filtering`. Selected tags go through `normalize_tags` before
  they are compared; a language is picked from a closed list and compared exactly.
- **What is written as JSON** — the export bundle, a request's document — is pinned by tests
  (`notes/model.rs`, `spaces/model.rs`, `tests/formats.rs`): camelCase keys, a lifecycle as
  `{"kind":"expires","at":…}`. Only what is written derives serde.

## Input validation

The core validates what the interface already constrains: a rule held only by a form is not held.
A service function calls `draft.validate()` or `draft.validated_name()` before it locks, and a
`ValidationError` names its `field`.

- `InvalidInput` and its field are for the code: the interface never shows the field, and falls
  back on the action's own sentence.
- What a person can run into gets a code of its own: an attachment past `MAX_MEGABYTES` (10) is
  `FileTooLarge`, with its name and the limit.
- What is checked: a `language` against the known list, a name trimmed and non-empty
  (`COLLATE NOCASE` folds case, not whitespace), a passphrase being chosen (→ "The floor").
