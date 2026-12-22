# The core

`crates/engine`: the `Engine`, its one database thread, the in-memory index of notes, and how
SQLite is used. [Home](../README.md)

**In short**

- One `Engine` per process, shared as an `Arc<Engine>`; no library is open until
  `vault::unlock` fills its `Db` slot.
- Every data function runs on **one db thread**, in the order the calls arrive. The network
  runs beside it, on the shell's tokio runtime, and never holds the lock.
- Lists, boards and tags are read from **`index::NoteIndex`**, the open library decrypted in
  memory. A write declares what it changed, and the index follows.
- SQLite through Diesel, bundled in the binary; migrations are append-only SQL files.
- The engine names no egui, eframe or platform crate.

## The engine and its host

`Engine::new(paths, events, runtime)` starts the db thread and holds, behind its own locks:

| Field                         | What it is                                                                 |
| ----------------------------- | -------------------------------------------------------------------------- |
| `db`                          | `Db = Mutex<Option<Library>>`: the open library's connection and key        |
| `index`                       | `NoteIndex`, the open library's notes decrypted (below)                     |
| `queue`                       | the db thread (`db::queue::DbQueue`)                                        |
| `sending`, `runs`, `sockets`  | the HTTP sends, collection runs and WebSockets under way                    |
| `launch_copies`               | whether an unlock takes the day's copy: a setting the interface hands over  |
| `paths`, `events`, `runtime`  | what the shell gave (`host.rs`)                                             |

The core asks its shell for two things only (`host.rs`):

- **`Paths`**: `profile`, the folder of the registry, `libraries/` and the application's
  `preferences.json`. Nothing else is read beside the executable: the identity tool's lists are
  compiled in.
- **`EventSink`**: what the core says unasked, as an `EngineEvent` — a socket's traffic, a
  script's console, a run's steps, the index filling (`IndexProgress`, `IndexReady`), a send
  whose history could not be written (`SendNotKept`). The interface's `Inbox` posts each on its
  input channel and wakes the window; tests keep them in a `RecordingSink`.

What reaches the operating system stays in the interface: the clipboard is read before an
attachment is stored and written after a QR code is drawn, a decrypted attachment is opened once
its copy is written. Opening a library or restoring a copy first closes the sockets and cancels
the sends and runs (`Engine::let_go_of_the_network`).

## The notes index

`index::NoteIndex` holds the live notes of the open library, decrypted, with their folded text
(`view::Folded`: title, tags, body, items, source) and what a card needs beside them (attachment
counts, every folder's chip, the global `{{field}}` values). An entry is an `Arc` never changed
in place, and wipes its texts when it goes (`zeroize`). Nothing of the index reaches the disk.

**Filling it.** After an unlock, `index::fill` reads the notes newest first, 2 000 a job of the
queue (`SLICE`), opens and folds each slice in parallel (rayon), and says `IndexProgress` after
each and `IndexReady` at the end, with whether a value met no longer opens (→ "What is sealed,
and what is not"). ⚠️ A slice is read in the order of `notes_updated_at`
(`store::newest`, a keyset on `updated_at` then `id`): asked to sort, SQLite would read every
sealed body before the first row. A slice read for a library closed since stops
(`Library::number`); opening a library or restoring a copy empties the index first.

**Who reads it.** `query_notes` (the list and the palette), `board_view` and `list_tags` read the
index, never a sealed column:

- `NoteIndex::select` keeps what SQL would keep (space, folders, quick filter, rails), in the
  same order; `facets` counts what SQL would count;
- `index::search` runs `view::answers` over the folded text in parallel;
- `view::arrange` places the answers in sections: one definition of sections, ranking and quotes.

A view holds its `Arc`s, so it is drawn without a lock. A read that comes while the index fills
waits for it (`NoteIndex::ready`): a view cannot say it is partial. Only the folders under an
opened one are still asked of SQLite, as plain ids. `count_notes_tagged` stays in SQL: it counts
the trashed notes too, which a rename touches. ⚠️ Tags that differ only in case count as one, as
under `COLLATE NOCASE`, named by their smallest spelling.

**One path keeps it true.** A service function that writes what the index holds goes through
`Engine::write(|db| …)`. Its closure answers its value and an `index::Changed`: the notes touched
(read again, or dropped when no longer live), and whether the attachment counts, the folders or
the global values moved. `write` refreshes the index once the closure returned, its transactions
committed. A corpus-wide write (a tag renamed or dropped, a space or folder deleted, an import,
the first launch's samples) says `Changed::everything()`: the index is emptied and the next read
builds it whole.

⚠️ A write that forgets to declare leaves the index silently wrong. Two tests watch for it:
`tests/commands/index.rs` compares the index with one rebuilt from the database after each write
(`Engine::index_matches_library`), and `index/oracle.rs` chains random writes and compares the
index's answers with SQL's to random queries.

## Persistence (Rust)

SQLite, queried through Diesel, compiled in (`libsqlite3-sys` with `bundled`): nothing to install
beside the executable. A library's database is `<slug>.sqlite3` in its folder under the profile
(→ "Several libraries, and the registry beside them").

### Stores, rows and the schema

- **A store is plain functions** taking a `&mut SqliteConnection`, so it is tested against an
  in-memory database without an engine. It holds no rule: what a write needs decided is asked of
  the model (`revision::worth_keeping`, `Note::normalized`, `NotesQuery::selected_tags`,
  `name::is_taken`).
- **One row type per table, opened in one place.** `NoteRow`, `SpaceRow` and `FolderRow` each
  have an `open(vault)`; a write that answers the entity reads it back with the same `find`, which
  also answers an id that matched nothing.
- **`db/schema.rs` is written by hand**, so that `cargo check` needs no database. What it does
  not model — `CHECK`, `ON DELETE CASCADE`, `COLLATE NOCASE` — stays in the migrations' SQL.
  Adding a column means editing both; `check_for_backend` on `NoteRow` turns a divergence into a
  compile error.
- **Migrations** are SQL folders in `crates/engine/migrations/` (`YYYY-MM-DD-HHMMSS_name/`),
  compiled in by `embed_migrations!`. ⚠️ Never edit one that shipped: it already ran on someone's
  machine. A database carrying a migration this binary does not know is refused, not misread
  (→ "How far back an upgrade reaches").

### One thread, one lock

The connection is not `Sync`, and Diesel takes it for every query, reads included. One
connection is held by the `Engine`, empty until the library is unlocked.

- ⚠️ **Every data function runs on the engine's one db thread** (D11): the interface queues it
  there (`Backend::db` → `db::submit`), tests call `db::run_here`. The jobs run in the order they
  arrive, so two writes sent one after the other land in that order and the `Mutex` is never
  contended. `db::lock` asserts in debug builds that it runs on that thread (the crate's unit
  tests are exempt).
- A service function holds `db::lock` from its first read to its last write, so a check and the
  write that depends on it cannot be interleaved. A read lets go before work that needs no more
  rows (`view::build`, `board::build`, reading an attachment's file).
- A job never waits on another job, nor on the network. A job that panics ends the process
  (D18), so no lock is ever found poisoned.
- **A send in three steps** (`Arc<Engine>`, on the runtime): it _reads_ in a job (inheritance,
  variables, the jar, the open library's number), _sends_ without coming back to the queue, then
  _writes_ in a job — history, cookies, the variables its scripts set, merged into what is there
  by then. The write goes through `db::lock_library` and writes nothing, and says so, if another
  library was opened since the read (`Library::number`).

Whether one lock is enough was measured, not assumed (→ "Who holds the lock").

### The schema's choices

| Choice                                                                    | Why                                                                                                                          |
| ------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| tags in `note_tags`, lifecycle in two columns                             | filtering by tag or by expiry is a `WHERE`, not a re-read                                                                    |
| `note_tags.tag` is `COLLATE NOCASE`                                       | `Urgent` and `urgent` on two notes are one tag in the rail, in `IN (…)` and in the search alike                              |
| `note_items (note_id, position)`, `note_placeholders (note_id, name)`     | child tables rewritten whole, like the tags; ⚠️ a field's name is case-sensitive (`{{Host}}` ≠ `{{host}}`)                   |
| `notes.language`, `notes.kind`, `folders.colour` carry no `CHECK`         | the lists live in the model and move between versions; a value a build cannot name degrades to the default                   |
| `notes.deleted_at`                                                        | the trash is a column: every read filters `deleted_at IS NULL` (→ "The trash, and undoing a deletion")                       |
| board geometry (`folders.x/y/w/h`, `note_positions`) off `Note`/`Folder`  | an export carries no coordinate onto the receiving machine's board (→ "A folder travels; its coordinates do not")            |
| attachment bytes in `attachments/`, not in the database                   | a library growing by 10 MB a screenshot would slow every read (→ "Attachments")                                              |
| instants as TEXT with milliseconds (`db::iso8601`)                        | two notes saved within a second still order                                                                                 |
| `folders.name`, `spaces.name` sealed                                      | uniqueness is checked in the model: two seals of one name differ                                                             |

**`updated_at` moves only when the person edited the note.** Deleting a space, a retag, a
restore, a field filled, a priority: none touches it, since the canvas sorts on it. A
`NotePatch` that changes nothing refreshes nothing (`NotePatch::apply` compares before and after).

### The connection

`db::configure` sets five pragmas, each held by a test:

| Pragma                                | Why                                                                                          |
| ------------------------------------- | -------------------------------------------------------------------------------------------- |
| `foreign_keys = ON`                   | per connection; without it the cascades never fire                                           |
| `journal_mode = WAL`                  | a reader never blocks the writer                                                             |
| `busy_timeout = 5000`                 | SQLite's default is zero: a checkpoint or an antivirus would fail the first write            |
| `synchronous = NORMAL`                | a power cut can cost the last transaction, never the file                                    |
| `mmap_size` 1 GiB, 64 MiB once filled | pages read in place; ⚠️ a file truncated under the mapping is a `SIGBUS`, so nothing moves a library's files while it is open |

**A statement binds up to 250 000 values** (`SQLITE_MAX_VARIABLE_NUMBER`, set in
`.cargo/config.toml` as SQLite is compiled): an action on a whole library binds each note's id, and
the default, 32 766, refused it past that many notes.

⚠️ **Every open runs `db::quick_check` before the migrations**: they write, and writing over a
damaged file is how a salvageable one is lost. A failure is `ErrorCode::LibraryDamaged`, and the
gate offers to set the library aside (→ "Damaged or forgotten: a library set aside").

### Reading notes: order, search, tags

- **The order is the core's.** `updated_at DESC, id` within a section, while sections group by
  `created_at`: « when was it born » places it, « which did I touch last » orders it.
- **The search folds in Rust** (`view::fold`): lowercase, combining marks stripped, one character
  at a time, ASCII on a fast path; the needle goes through the same function. `etape` finds
  `Étape`. Only canonical decompositions fold: `ø` and `ß` stay letters.
- **Tags are normalised in `notes::model::normalize_tags` alone**, on write: trimmed, leading `#`
  dropped, blanks dropped, case-insensitive duplicates collapsed (the first spelling wins),
  sorted as a read gives them back. ⚠️ Accents are kept: `Étape` and `etape` are two tags.
- **Time is passed in**, never read by a store: the service function takes `now`.

## Damaged or forgotten: a library set aside

`recovery::set_aside` moves a library out of the way, for one of two reasons with opposite
needs (`recovery::Reason`):

|             | the key file `vault.json`                                     | rescue                 | goes to                 |
| ----------- | ------------------------------------------------------------- | ---------------------- | ----------------------- |
| `Damaged`   | **stays**: the phrase still works, the rescued copy needs it  | `VACUUM INTO`, best effort | `damaged/<timestamp>/`  |
| `Forgotten` | **travels**: only that phrase could ever open it again        | none: it is sealed      | `archived/<timestamp>/` |

⚠️ `attachments/` goes along either way: a fresh library would call every file there an orphan,
and the next sweep would delete them. Both service functions (`set_aside_damaged_library`,
`archive_locked_library`) refuse an open library and answer the folder they wrote, which the
gate shows. With the key file gone, `vault_state` answers `absent`, so the gate asks for a
**new** phrase; the interface forgets `notes.samplesSeeded` so the fresh library is seeded.
