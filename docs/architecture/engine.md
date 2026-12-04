# The core

The engine and the binary that hosts it, the in-memory index of notes, persistence in SQLite, and the services every feature shares. [Home](README.md)

## The engine and its host

The core (`crates/engine`) owns its state in one `Engine`, which the shell creates once and
manages as an `Arc<Engine>`: the `Db` slot (empty until `vault::unlock`), the sends, runs and
sockets under way, the restore set aside. It asks the shell for two things only (`host.rs`):

- **`Paths`**, a plain struct resolved before the engine exists: `profile` (the registry,
  `libraries/`, the application's `preferences.json`, `open/`) and `resources` (the identity
  lists). A struct, not a trait: every host only fills in two paths.
- **`EventSink`**, the one trait: what the core says unasked, as an `EngineEvent` (a socket's
  traffic, a script's console, a run's steps, the index filling). The interface's `Inbox` posts
  each on its input channel and wakes the window; tests keep them in a `RecordingSink`.

What reaches the platform stays out of the core's work: the clipboard is read before an
attachment is stored and written after a QR code is drawn, and a decrypted attachment is opened
once its copy is written — by the interface, not by the core. Opening a library or
restoring a copy closes the sockets and cancels the sends and runs first
(`Engine::let_go_of_the_network`). Nothing in `crates/engine` names egui or Tauri.

### The binary, its profile and its window

`crates/app` builds `devnotes`. `main` reads `--devnotes-script-host` before anything else
(the core's `serve_scripts`: no window, no log), then `--profile <directory>`, which puts the
whole profile, its logs and the window's geometry in that directory — tests and development
only. Without it, `platform::paths::Locations::installed` resolves the profile
`com.devnotes.app`, the packages' identifier (`com.devnotes.app.dev` until 1.0.0, D16): roaming data on
Windows, `$XDG_DATA_HOME` and `$XDG_CONFIG_HOME` on Linux, the logs under the local data
directory. Nothing else is read beside the executable: the identity tool's lists are compiled in.

**One application per profile (D16).** Before the log, `platform::instance::claim` binds a local socket named after a digest of the canonical profile path (a named pipe on Windows, the abstract namespace on Linux). A second launch that cannot bind it connects, sends `reveal` — or `action <name>` for `devnotes --action <name>` (`palette`, `capture`, `new-note`, `quit`: what a shortcut of the desktop's runs, and a scenario's way to press a global key) — and exits; the first hears it on a thread of its own and brings its window forward, or does what was asked. ⚠️ Any user of the machine reaches a socket of the abstract namespace: the first reads who connected (`SO_PEERCRED`) and hears its own user alone, or another could open the palette or capture the clipboard into a note. Windows lets other users read the pipe, never write to it. ⚠️ Windows answers a pipe already taken with « access denied », not « address in use ». A claim that fails otherwise stops the launch: a second writer would leave the index silently wrong. Two profiles never collide, so a scenario never meets a development instance.

**A panic ends the process (D18)**, on whatever thread. The hook is installed first in `main`,
before the script host returns: it logs where and on which thread, **never the message** — a
panic slicing a string quotes it —, flushes the log, tells the person in a system dialog (in
their language, naming the log's folder; set once the preferences are read, never in the
`e2e` flavour) and exits with 101. Nothing is caught and nothing carries on: a job that panicked
halfway leaves state no one can vouch for, and SQLite's journal keeps what was committed, which
the next open checks (`db::quick_check`, the gate). The release is `panic = "abort"`: no
unwinding tables, and `exit` before the abort keeps the open library's memory out of the
system's crash reports. A second panic, in the dialog, exits at once. No thread is an exception:
the tray of Linux opens no library at run time any more (D29).

The log (`flexi_logger`, `devnotes.log`, three files of 5 MB) starts before the window. It
writes from `info` up; **only errors reach the terminal**: a warning there reads as a fault the
user can do nothing about, and stays in the file. Two dependencies log an error they also return
(`cargo_packager_updater`, `eframe::native::run`), which our own line already says: their targets
are left out of the log, never a whole level. What libraries write themselves on stderr (Mesa,
libxkbcommon, GTK) goes around the log, and is fixed where it comes from. Then the input channel and its `Waker` are made, and
eframe opens the window **hidden** at the geometry `platform::window` read back (size, place,
maximised; never whether it was visible), with eframe's persistence off: it would write egui's
state, text fields included, in clear on disk. **It draws through one graphics API**
(`app::renderer`): eframe's own setup opens Vulkan, DX12 and OpenGL together, and each keeps
every GPU's driver loaded for the life of the process (~55 MB of RAM on a machine with two
GPUs). On Windows DX12 alone is opened when a GPU (not the software adapter) answers it, asked
of a throwaway instance first; otherwise, and whenever `WGPU_BACKEND` is set, eframe chooses
among them all, OpenGL before WARP. The device reserves memory by small blocks
(`MemoryHints::MemoryUsage`, 8 MB of video memory and 4 MB of RAM a block against wgpu's 128
and 64): a window of text fills neither. The creation closure fills the `Waker` and
creates the tokio runtime and the `Engine` (D20); `App::logic`, which runs while the window is
hidden, shows it on the first frame. Under Linux, X11 is taken whenever `DISPLAY` exists
(D15). The geometry is written on exit, the size the window had unmaximised kept under a
maximised one, a full screen never.

**What the desktop answers** is one value, `ui::Desktop`, built by `crates/app/src/desktop.rs`
on the thread the window's loop will run on: under Windows that loop serves the tray and the
keys. Its `Default` answers nothing, so no test touches the session. Each subject is a module of
`platform` with a trait a test fakes; what only a real desktop can run sits in its `system.rs`
(and that file's submodules, as the shortcuts' Wayland ways) and is answered for by the manual
checklist (`docs/recette/recette.html`), not by coverage.

- `tray`: the icon and its menu, translated in Rust and rebuilt when the language moves. Under
  Linux a StatusNotifierItem over D-Bus (D29), registered on a thread of its own and reached by
  message; where no host watches items (GNOME without its AppIndicator extension) it answers
  `exists() == false`, and it follows the watcher: one that starts after us (a session's
  autostart before the panel), restarts or is turned on later gets the item again
  (`assume_sni_available`, `watcher_online` / `watcher_offline`). Windows and macOS keep `tray-icon`; both draw the menu of `tray::entries`.
- `shortcuts`: the three global keys, first come first served. `GlobalKeys` takes them from the
  saved settings, says what another application holds, and lets go while a field listens; under
  Wayland the desktop holds them (below), and the preferences say who does.
- `autostart`: the system is read at the launch and the preference follows; the switch is pushed
  only when it differs.
- `notify`: a toast, never load-bearing. A palette copy over another application is its one use.
- `dialog`: under Linux the portal is asked for first, or `rfd` answers `None` like a cancel.
- `links`: `http` and `https` only.
- `updater`: see below.

The `e2e` flavour takes no global key and writes no autostart entry.

**What Linux offers, desktop by desktop.** The tray's icon is a StatusNotifierItem: KDE Plasma,
XFCE, Cinnamon, MATE and Budgie show it; GNOME only with its AppIndicator extension, which Ubuntu
installs and Debian offers (`gnome-shell-extension-appindicator`). Without it `exists()` stays
false, and a closed window hides all the same. Global keys are X11's grab, which under a Wayland
session (the default of Ubuntu, Debian and Fedora) fires only while a window of XWayland has the
focus: there, whenever `WAYLAND_DISPLAY` is set, the desktop holds them for us (`Holder`), found
on a thread of its own in this order. **The global-shortcuts portal** (KDE Plasma from 5.27, GNOME
from 48): a session bound once per change of the keys, the desktop asking the person in a dialog of
its own and sending `Activated`; the key is written `CTRL+ALT+p` (`shortcuts::notation`). **GNOME's
own settings** without it (Ubuntu 24.04's GNOME 46): a custom shortcut `devnotes-<name>` per key,
named « DevNotes — <action> » and running `devnotes --action <name>`, written with `gsettings` as
the Keyboard settings would and rewritten with the preference; the person's own are left alone, and
ours stay if DevNotes is uninstalled, which no package's removal script could reach. **Nobody**
elsewhere: Preferences → Shortcuts shows the three commands to bind by hand. Neither way lets go
while a field listens: the desktop would take the key first, and asking again would ask the person
again.

**Closing is not quitting.** The close button hides the window when « Close to tray » is on,
whether the desktop shows the icon or not: the process stays to answer the global keys, and a
second launch (the menu's entry, or a shortcut of the desktop's running `devnotes --action`) brings
the window back. Off, it ends the application, as « Quit » always does (`AppState::quitting`). The
preferences say which: `AppState::tray_shown` is read from the tray each frame, and a desktop that
shows no icon gets a note of its own.
⚠️ A hidden window draws nothing, so a close held for a question or for the editor brings it up
first. `on_exit` runs in this order: the sends cancelled, the plain copies swept and the db queue
drained (D19, 30 s at most), the keys released, the tray removed, the geometry written, and last
an update installed. ⚠️ Under Windows the update client ends the process there and then, so a
download only asks to quit: nothing may follow that line. Under Linux a detached shell waits for
the process to be gone before starting the `AppImage` again: beside it, the new one would find
the profile taken.

An update comes from `latest.json` (D26), checked against the minisign key before it is kept.
Only an `AppImage` or a folder holding the NSIS uninstaller offers one.

### The notes index

`index::NoteIndex`, in the `Engine` and touched on the db thread alone, holds the live notes of
the open library decrypted, with their folded text (`view::Folded`: title, tags, body, items,
source), and the decorations a card needs (attachment counts, every folder's chip, the global
`{{field}}` values). An entry is an `Arc` never changed in place, and wipes its texts when it
goes (`zeroize`); nothing of the index reaches the disk.

It fills after an unlock (`index::fill`, spawned by the shell's `unlock_vault` and
`create_vault`): newest first, a slice of 2 000 notes a job of the queue, opened and folded in
parallel (rayon), `IndexProgress` after each slice and `IndexReady` at the end. ⚠️ A slice is
read in the order of `notes_updated_at` (`store::newest`, a keyset on `updated_at` then `id`):
sorting itself, SQLite would read every sealed body before the first row. A slice read for a
library closed since stops (`Library::number`); opening a library or restoring a copy empties
the index first.

**Who reads it.** `query_notes` (the list and the palette), `board_view` and `list_tags` read the
index, never a sealed column: `NoteIndex::select` keeps what `store::fetch` kept (space,
folders, quick filter, rails) in the same order, `facets` counts what the SQL counted,
`index::search` runs `view::answers` over the folded text in parallel and answers shared cards,
and `view::arrange` is `view::build` past its search — the one definition of sections, ranking
and quotes. A view holds its `Arc`s, so it is drawn without any lock, and an entry a write
replaced is freed (and wiped) when the last view holding it goes. Only the
folders under an opened one are still asked of SQLite (plain ids). A read waits for no slice:
one that arrives while the index fills finishes it first (`NoteIndex::ready`), since the views
cannot yet say they are partial. ⚠️ Tags that differ only in case count as one, as under
`COLLATE NOCASE`, named by their smallest spelling. `count_notes_tagged` stays in SQL: it counts
the trashed notes too, which a rename touches. The path the index replaced (SQL, every body
opened, `view::build`) is kept as a `#[cfg(test)]` oracle: `index/oracle.rs` chains random
writes through the service functions and compares both answers to random queries after each.

**One path keeps it true.** A service function that writes what the index holds goes through
`Engine::write(|db| …)`, whose closure answers its value and an `index::Changed`: the notes it
touched (re-read, or dropped when no longer live), and whether the attachment counts, the
folders or the global values moved. `write` refreshes the index once the closure returned —
its transactions committed. A corpus-wide write (renaming or dropping a tag, deleting a space or
a folder, an import, the first launch's samples) says `Changed::everything()`: the index is
emptied and the next read builds it whole. No service function refreshes the index itself.
⚠️ A write that forgets to declare leaves the index silently wrong: `tests/commands/index.rs`
checks the index against one rebuilt from the database right after each write
(`Engine::index_matches_library`).

## Persistence (Rust)

Storage is **SQLite**, queried through **Diesel** and embedded via `libsqlite3-sys` with the
`bundled` feature — SQLite is compiled from source and statically linked, so nothing has to be
installed or shipped alongside the executable. The database file lives under the profile
(`Paths::profile`, the profile `platform::paths` resolves).

- **The store is plain functions.** `notes::store` and `spaces::store` take a
  `&mut SqliteConnection`; the service functions sit on top. That is what makes persistence
  testable against `SqliteConnection::establish(":memory:")` without an engine. A store
  holds **no business rule** — it reads and writes the model defined in its sibling
  `model.rs`, which it depends on. What a write needs decided is asked of the model:
  `revision::worth_keeping` for a kept body, `Note::normalized` for an imported note,
  `NotesQuery::selected_tags` for a query, `name::is_taken` for a duplicate name. No
  `store.rs` calls a `normalize_*` function.
- **One row type per table, opened in one place.** `NoteRow`, `SpaceRow` and `FolderRow`
  each carry an `open(vault)`, and a write that answers the entity reads it back with the
  same `find` — which is also what answers an id that matched nothing, so no store checks
  `exists` before updating.
- **`db/schema.rs` is the typed mirror of the schema**, written by hand rather than
  produced by `diesel print-schema`, which would make `cargo check` depend on an up-to-date
  database sitting outside the repository. What it deliberately does not model — `CHECK`
  constraints, `ON DELETE CASCADE`, and the `NOCASE` collation on `note_tags.tag` — stays in
  the migration SQL. Diesel obeys those; it does not own them. Adding a column means editing **both** the migration and this file; `check_for_backend` on
  `NoteRow` turns a divergence into a compile error.
- **Concurrency.** A `SqliteConnection` is not `Sync`, and Diesel takes it exclusively for
  every query, reads included. A single connection is held by the `Engine`
  (`Db = Mutex<Option<Library>>`, the connection and the key together) — never a global, and
  empty until the library is unlocked. Each service function holds `db::lock` from its
  first read to its last write, so a check and the write that depends on it cannot be
  interleaved. A read lets it go before the work that needs no more rows: `view::build`,
  `board::build`, reading an attachment's file. Whether one lock is enough was measured rather
  than assumed: see "Who holds the lock" under Benchmarks.
- **⚠️ Every data function runs on the engine's one db thread** (D11). `engine::db::submit`
  queues a job on it, which the interface does at the call (`Backend::db`), and `db::run_here`
  is what a test or the queue itself calls. A job that panics ends the process (D18): no lock
  is ever found poisoned.

  **One thread, in order.** The queue is one thread that runs its jobs in the order they
  arrive: two writes sent one after the other land in that order , and the `Mutex` is never contended. ⚠️ `db::lock` asserts
  in debug builds that it runs on that thread; the crate's unit tests, which lock in-memory
  libraries on their own thread, are exempt. A job never waits on another job, nor on the
  network. Async code that holds the engine reaches the queue through `db::run`. Sends
  and sockets run on the runtime the shell passes to `Engine::new`.

  **A send in three steps.** It _reads_ in a job (inheritance, variables, the jar, and the
  number of the library open), _sends_ on the runtime without coming back to the queue, then
  _writes_ in a job: history, cookies, the variables the scripts wrote — merged into what is
  there by then, never overwritten, so two sends at once keep both. Each `Library` gets a
  number from a process counter when it is opened (`Library::number`); the write step goes
  through `db::lock_library` and writes nothing, and says so in the log, if another library was
  opened since the read.

- **Migrations.** They live as SQL files in `crates/engine/migrations/`, are compiled into the
  binary by `embed_migrations!`, and are tracked in the `__diesel_schema_migrations` table.
  Evolving the model means adding a `YYYY-MM-DD-HHMMSS_name/` directory — never editing a
  shipped migration, it has already run on user machines. Each migration is atomic. A database
  carrying a migration this binary does not know is refused rather than misread.
- **The board geometry is columns nothing else reads.** `folders.x/y/w/h` are nullable and
  move together — `NULL` means "never laid out", which every folder made before the board
  existed is. `note_positions` is keyed on `note_id` alone and holds a row only for an
  **unfiled** note; filing one deletes its row. ⚠️ None of it is on the `Note` or `Folder`
  model, and that is what makes `#134` free: `transfer::Bundle` deserialises both, so a
  coordinate there would travel in every export and land on top of the arrangement the
  receiving machine already has.
- **A folder is a row, and membership is a column.** `folders` holds `(id, space_id, name,
colour, created_at)` and `notes.folder_id` points into it. ⚠️ The column was added with no
  `DEFAULT`, because SQLite only accepts an added `REFERENCES` column whose default is `NULL`
  — which is what every existing note needs anyway. `folders.name` is sealed like
  `spaces.name`, so uniqueness leaves SQL exactly as it did there: two seals of the same name
  differ, and a unique index on ciphertext catches nothing. The order does not move —
  `created_at` stays in the clear, and reading order is the order a board lays its zones out
  in. `colour` carries no `CHECK`, following `language`: the list lives in the domain, and a
  value a build cannot name degrades to the default rather than failing the read.
- **A checklist's items are a child table, not a serialised column.** `note_items` is keyed
  `(note_id, position)` and written by wiping the note's rows and re-inserting them in order —
  the same shape as `note_tags`, for the same reason. It is _not_ read back after writing, and
  that asymmetry with tags is deliberate: `position` orders numerically, which the insertion
  order reproduces exactly, whereas `note_tags.tag` is `COLLATE NOCASE` and only a read gives
  its order. `notes.kind` carries no `CHECK`, following `language` rather than `lifecycle_kind`:
  the list of kinds lives in the domain and can move between versions. Its `DEFAULT 'snippet'`
  is not a convenience either — SQLite refuses an `ADD COLUMN NOT NULL` without one, and it is
  what gives every note already in the database its value.
- **Filled `{{fields}}` are a child table too.** `note_placeholders` is keyed `(note_id, name)`
  and rewritten whole, like `note_tags` and `note_items` — what is no longer sent is what the
  user cleared, and a partial write would leave an emptied value still filling the text. Its
  key is **case-sensitive**, unlike `note_tags.tag`: `notes::placeholder` distinguishes
  `{{Host}}` from `{{host}}` in the text, and folding here would fill one with the other's value.
- **Schema choices that made filtering movable to the back-end.** `lifecycle` is split into
  `lifecycle_kind` + `lifecycle_expires_at` columns rather than stored as JSON, and tags live
  in their own `note_tags` table rather than in a serialised column. Both exist so that
  filtering by tag, or querying what expires before a date, is a `WHERE` clause instead of a
  full re-read — which is why `query_notes` needed no migration. `PRAGMA foreign_keys` is set
  per connection, which is what makes the `ON DELETE CASCADE` on notes and tags actually fire.
- **The five pragmas in `db::configure` are each a decision, and each has a test.**
  `foreign_keys` because the cascades are inert without it; `journal_mode = WAL` so a reader
  never blocks the writer; `busy_timeout = 5000` because SQLite's own default is **zero**,
  which turns a file another process holds for twenty milliseconds — a checkpoint, an
  antivirus, a second instance — into a storage error on the first write; and
  ⚠️ `synchronous = NORMAL`, WAL's default, written down because it is a durability choice:
  a power cut can cost the last committed transaction and cannot corrupt the file. `FULL`
  would fsync every commit to protect a note the user can retype. `mmap_size = 1 GiB`, 64 MiB once the
  index is whole, reads pages in place rather than copying each one through SQLite's 2 MB cache: against the same
  build without it, `list_tags` and a pinned-only query halve and the whole-corpus queries
  gain 7–13 % at 8000 notes. ⚠️ An I/O error or a truncation under the mapping is a `SIGBUS`,
  not an error code: a library's files live in the profile, and nothing moves them while its
  connection is open (`recovery::set_aside` refuses an open library, a restore empties the
  `Mutex` first).
- **Every open runs `PRAGMA quick_check`, and a damaged file is its own answer.** Nothing
  checked the database was still readable, so the first symptom was a query failing somewhere
  in the interface, reported as a storage error — "try again" about a file that will never get
  better on its own. `db::quick_check` runs in `db::open` ⚠️ **before the migrations**: they
  write, and running them over a damaged file is how a salvageable database becomes an
  unsalvageable one. `quick_check` and not `integrity_check` — the quick one skips the most
  expensive cross-checks and reads the file once, milliseconds at this size; the full check
  belongs behind a button, never on the path to a window. SQLite answers a single `ok`, or one
  row per problem, and those rows become `StorageError::Damaged` → `ErrorCode::LibraryDamaged`.
- **Detecting it without a way out would be a loop.** An application that refuses to start and
  explains why, every launch, leaves deleting a file by hand as the only move — so
  `recovery::set_aside` is the other half of the check. It tries `VACUUM INTO` first (best
  effort, and deliberately so: a partly readable database usually gives most of itself back,
  and a failure there must not stop the user getting a working application), then moves the
  database, its `-wal` / `-shm` sidecars and ⚠️ **`attachments/`** into `damaged/<timestamp>/`.
  The attachments are not a detail: a fresh library calls every file there an orphan, so the
  next launch's sweep would delete the pictures of the notes just set aside — the one way this
  recovery could destroy what it exists to save. ⚠️ `vault.json` stays where it is. The
  passphrase does not change, the rescued copy needs that exact key, and asking someone to
  choose a new passphrase in the middle of losing their library would be its own small cruelty.
  `set_aside_damaged_library` refuses while the library is open — moving the file under a live
  connection is how a damaged database becomes a lost one — and answers the folder it wrote,
  because "set aside" is only true if the user can be told where.
- **A forgotten passphrase is final, and the gate now says so with something to do about
  it.** It used to offer nothing but the field: the phrase wraps the library's key,
  opening `vault.json` is the only check there is, and the only way past was finding the
  profile directory in `%APPDATA%` and moving files by hand. `recovery::Reason` is what
  splits the two cases, because ⚠️ **the answers are opposite and getting either wrong
  loses the library for good**:

  |             | `vault.json`                                                                 | rescue                                                                  | goes to                 |
  | ----------- | ---------------------------------------------------------------------------- | ----------------------------------------------------------------------- | ----------------------- |
  | `Damaged`   | **stays** — the phrase still works and the rescued copy needs that exact key | `VACUUM INTO`, best effort                                              | `damaged/<timestamp>/`  |
  | `Forgotten` | **travels** — it is the only thing that phrase would ever open again         | none: the file is sealed and SQLite has nothing to give without the key | `archived/<timestamp>/` |

  `attachments/` goes along either way, for the same reason as before. `archive_locked_library`
  refuses on an open library like its neighbour, and answers where it wrote.

  ⚠️ With the key file gone, `vault_state` answers `absent` rather than `locked`, which is
  what turns the gate into the one that asks for a **new** phrase — a gate still asking for
  the old one would be the same dead end with extra steps. `VaultStore.moveAside` re-reads
  the state rather than assuming it, and forgets `devnotes.notes.samplesSeeded` so the fresh
  library seeds.

  On screen it is a small, quiet link under the unlock button, ⚠️ shown only on a library
  that exists — a fresh one has no phrase to have forgotten. It opens a panel **instead of**
  the form, never beside it: the field is the one thing that cannot help, and an offer to
  give up standing next to it reads as a shortcut. The panel names what is lost — the notes
  are not recovered, they leave sealed and unreadable — and ⚠️ its confirm is `destructive`
  rather than the amber fill, which is the button you are _meant_ to press.

  ⚠️ `24-forgotten-passphrase.e2e.ts` runs **after `23-backups`** and depends on it: that
  one ends by restoring a copy, which closes the library and leaves the gate on screen.
  There is no other way to meet a locked gate inside one run — the unlocked state lives in
  the process, and the process outlives every page reload. Nothing may be filed after it.

- **Ordering is the back-end's call.** `notes::store::fetch` orders by `updated_at DESC, id`;
  the front-end preserves the order it receives, so this one query decides what the user sees
  first. Note the deliberate asymmetry: the order is by `updated_at` while sections group by
  `created_at`. The section answers "when was this note born", the order within it answers
  "which did I touch last", so an old note reopened today tops the "older" section.
- **Querying splits the work by what each tool does well.** SQL handles what it indexes —
  space, pin state, lifecycle, language, and tag membership through a `note_tags` subquery
  (`notes::id.eq_any(...)`). The conditional criteria are assembled on a Diesel `into_boxed()`
  query, which is what replaced hand-numbered `?N` placeholders and their bound-parameter
  bookkeeping.
  Full-text
  matching is done **in Rust** (`notes::view`), because SQLite's `LOWER()` only folds ASCII
  without ICU, so `Étape` would not match `étape`. Grouping is `notes::view`, which
  touches no connection and is therefore testable without a database.
- **The search fold drops the accents as well as the case, on both sides.** `view::fold`
  lowercases and strips the combining marks, so `etape` finds `Étape` and `Étape` finds
  `etape` — the needle goes through the same function as every haystack. It decomposes one
  character at a time (`unicode_normalization::char::decompose_canonical`) rather than
  streaming the whole string through `nfd()`: on 800 notes of 13 kB of accented text, in
  release, that is 15 ms against 76 ms, and against 27 ms for the `to_lowercase()` it
  replaces — which folded no accent at all. Pure ASCII, which is what a snippet of code is,
  never leaves the fast path. Only what a **canonical** decomposition separates is folded:
  `ø` and `ß` are letters in their own right and stay. ⚠️ Tag normalisation
  (`notes::model::normalize_tags`) deliberately does **not** fold accents — `Étape` and
  `etape` are two tags, and merging them would lose one.
- **Tag normalisation lives in `notes::model::normalize_tags`, and only there.** Trimming,
  stripping leading `#`, dropping blanks and collapsing case-insensitive duplicates (first
  spelling wins) all happen on write, so the front sends what the user typed. The returned
  tags are sorted to match what a read gives back — otherwise a note's tags would reorder
  themselves on the next reload.
- **Tag case folds at the storage level too.** `note_tags.tag` is `COLLATE NOCASE`
  (the `fold_tag_case` migration). Without it `normalize` only deduplicated _within_ one note: `Urgent` and
  `urgent` carried by two different notes produced two facets in the rail, of which
  `tag IN (…)` — running in BINARY — matched only one, while the text search confused them.
  Three behaviours for one concept.
- **`notes.language` is indexed** (the `index_language` migration), since it became a filtering facet: both
  `language IN (…)` and the `SELECT DISTINCT language` that feeds the rail would otherwise
  scan the table on every query. No `CHECK` constraint on the column, though — the list of
  known languages lives in `notes::language` and moves between versions; freezing it in the
  schema would mean a migration per addition.
- **Timestamps are injected, not read.** `notes::store` takes `now` as a parameter and the
  command passes `Utc::now()` — the same reason `ClockService` exists on the front.
  Millisecond precision is deliberate: two notes saved within one second would otherwise be
  impossible to order.
- **Deletion is a column, not a `DELETE`.** `notes.deleted_at` (the `trash_and_attachments`
  migration) is `NULL` for a live note, which lets the index be partial and every read filter
  on `deleted_at IS NULL`. See [The trash](notes/editing.md#the-trash-and-undoing-a-deletion) for what that
  costs and buys.
- **Attachment bytes are not in the database.** The `attachments` table holds a record; the
  file sits in the library's `attachments/`. A base growing by 10 MB per screenshot would
  make every note read slower, for data no query ever looks inside.
- **`updated_at` is not touched by operations the user did not aim at a note.** Deleting a
  space moves its notes, a global retag rewrites their tags, restoring pulls one back out of
  the trash, filling a `{{field}}` records a value — none of the four refreshes it. The canvas
  sorts on that column, and touching it would float notes nobody reopened to the top. It is
  also why the field values are a command of their own rather than a `NotePatch` field: the
  patch path exists to refresh that column. A patch that changes nothing refreshes nothing
  (`NotePatch::apply` compares the note before and after): closing the editor sends a body
  compared with the list's preview of it, once the note it held is gone, and a drawing's
  pictures may be taken of a scene left as it was.

## Cross-cutting services

What has no place on screen is `ui::services`, one module per subject, and what is asked of the
operating system is `platform`, one module per subject with a trait a test fakes
(→ "The binary, its profile and its window"):

- **`services::time`** — an injectable `Clock` and `relative(at, clock)`, which answers the label
  and **how long it holds**: the next frame is asked for exactly then, so « 4 min ago » ages on
  its own and nothing repaints every frame.
- **`services::preferences`** and **`services::settings`** — the two `preferences.json` and the
  typed settings over them (→ "Preferences, settings and the notifiers"). A key this version does
  not know is kept and written back; the files are written staged then renamed, on the db queue.
- **`services::errors::ErrorNotifier`** and **`services::status::StatusNotifier`** — the banner's
  failure and the toast's report. On a desktop application the log is not an interface: a failed
  write has to be visible, or the window just looks unresponsive. A panic is logged without its
  message, said in a dialog, and ends the process (D18).
- **`platform::clipboard`** — what the clipboard holds beyond the text egui hands a field (a
  page's HTML, for a paste into a Note); a clipboard that cannot be opened answers `None`, and a
  copy that failed only withholds its acknowledgement. ⚠️ It reaches `AppState` through
  `ui::Desktop`, like the opener: `AppState::new` starts with `NoClipboard` and `NoOpener`, so a
  screen test never pastes the machine's clipboard nor starts one of its programs.
- **`platform::dialog`** — the file dialog: `None` covers a cancel **and** a dialog the desktop
  could not show, since there is nothing to open either way. Under Linux the XDG portal is asked
  first (D29).
- **Closing and quitting** stay distinct: the close button **hides** while « Close to tray » is
  on, tray icon or not, the palette hides after copying, and « Quit » is the only path that ends
  the process (→ "Closing is not quitting").
