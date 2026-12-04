# Overview

The crates, the source tree, and how one feature is laid out across them. [Home](README.md)

DevNotes is a desktop application in **one Rust process**: an **egui** window over a core that
owns everything that is not drawing. Since 1.0.0 there is no WebView, no JavaScript in the
interface and no IPC (→ "Decisions"). The core,
`crates/engine`, holds storage, encryption, the in-memory index of notes, HTTP, the tools; the
interface, `crates/ui`, calls it directly, through one façade and three queues, with no
serialisation in between (→ "Backend and events"). The one other process is the application
relaunched as a **script host**, which runs a request's scripts in QuickJS (→ "Request scripts, in
a process of their own"). The Angular + Tauri application it replaced stays whole at the
`angular-reference` tag: where a section below names one of its files, it is the behaviour the
egui screen was ported from, read there.

**Where the work happens.** Data processing belongs to Rust. Filtering (space, full-text,
tags, languages, quick filters), grouping into display sections, facet aggregation and tag
normalisation, and the choice of what a card's footer shows all run in `crates/engine/src/notes/`.
The interface describes what the user asked for and draws the view it gets back — it does not
filter, sort or group. The deliberate exceptions are relative-time **formatting** (labels must age
on their own, without a round trip), syntax highlighting (it colours the in-flight editor draft,
which is not persisted yet), and plain UI concerns like keyboard shortcuts and drafts.

```
Cargo.toml          the workspace: one version, every dependency once, lints, release profile
crates/engine/      the core (migrations/, resources/, sandbox/, tests/, benches/)
├── src/notes/      the notes feature: model, language, view, placeholder, trash, store/
├── src/index/      the decrypted, folded notes of the open library, in memory
├── src/folders/    folders, the board, their geometry
├── src/http/       requests, collections, environments, sends, sockets, scripts, history
├── src/spaces/     the spaces feature: model, SQL
├── src/attachments/ the attachments feature: model, SQL (the bytes live on disk)
├── src/transfer/   import, export and share: bundle rules, the file, the exchange format
├── src/tools/      the Outils area: one pure module per group of tools, no lock, no store
├── src/host.rs     what the core asks of its shell: paths and an event sink
├── src/db.rs       connection, migrations, schema, stored-instant format, the db queue
├── src/error.rs    the three errors and the translation between them
└── src/lib.rs      the modules and the `Engine`
crates/text/        the editing core, egui-free: rope, undo, search, indent, highlighting, Prettier, {{…}} shield
crates/richtext/    a Note's document: blocks and marks, read from Markdown and written back
crates/drawing/     a Dessin, egui-free: the stored scene, its geometry, text lines, SVG and pictures
crates/i18n/        the interface's strings (translations/fr.json, en.json), plurals, formats
crates/brand/       the application's names, read from the root `Cargo.toml` (D36)
crates/platform/    what is asked of the operating system: paths, window, instance, tray,
                    shortcuts, clipboard, dialogs, notifications, autostart, updater
crates/ui/          the egui interface: the frame, its state, its screens, its widgets
crates/app/         the `devnotes` binary (main), its icons (`--example icons`) and packages
e2e/                the end-to-end driver, its SDK and the journeys, on the assembled window
golden/             test data: exact outputs the tests compare with (its README says which)
```

## The application's names

The names are written once, as six values of the root `Cargo.toml`'s `[workspace.metadata]` (D36),
beside the version (D27):

| Value            | Today                 | What is named after it                                                                       |
| ---------------- | --------------------- | -------------------------------------------------------------------------------------------- |
| `display-name`   | `DevNotes`            | what a person is shown: the window, the menus, `{{app}}`, the request header                 |
| `author-handle`  | `@vmillet-dev`        | the about card                                                                               |
| `slug`           | `devnotes`            | the technical names: the binary, the library's file, the preference keys, the system's names |
| `identifier`     | `com.devnotes.app`    | the profile's folder, the packages' bundle identifier                                        |
| `file-extension` | `devnotes`            | an exported library's file                                                                   |
| `site`           | `https://devnotes.fr` | the website                                                                                  |

`crates/brand` is their one reader: its `build.rs` reads them, refuses one that could not name a
file, a folder, a key or a URL, and hands them to `brand::NAME`, `AUTHOR_HANDLE`, `SLUG`,
`IDENTIFIER`, `EXTENSION` and `SITE`; each is also a macro expanding to its literal, for a
constant another crate builds with `concat!` (`concat!(brand::slug!(), ".sqlite3")`). A leaf
crate, so that `engine`, `i18n`, `richtext`, `platform`, `ui` and `app` take a name from it,
never from one another (D10). The `DEVNOTES_` prefix of the environment variables stays as it is
for now: the owner's choice.

**A few names stay literal**, where Cargo and the file system read no variable: the binary's
`[[bin]] name` and `CARGO_BIN_EXE_…`, the packager's `product-name`, `identifier` and `binaries`,
the deb's `package-name` and file paths, the rpm's `name` and paths, `packaging/<slug>.desktop`
(`Exec=`, `Icon=`, `Name=`), `Upstream-Name` in `packaging/copyright` and `icons/<slug>.svg`. A
rename edits them by hand, and `crates/app/tests/names.rs` fails while one differs from the values.
The names nobody outside the process reads carry none: the `--script-host` argument, the
`__prelude` of the request scripts, the `network` thread.

**What a rename costs**, accepted and not migrated: an archive exported under the previous
extension is no longer offered by the import's filter, and a request history holding the previous
User-Agent shows it as a header of its own; a library, its preferences and its arrangement are not
found under the new identifier and file names, though their files stay on the disk untouched; a
Note holding a drawing no longer finds it; the autostart entry and the shortcuts of an installed
copy stay behind; an installed copy keeps the update address it was built with. Before a release
under a new name, the owner sees to what is not code: the new domain and its certificate, with
redirects from the previous one, the GitHub repositories, and the website's deploy key.

## Feature-first, not layer-first

The core is filed by **subject**. `notes.rs`, `spaces.rs`, `folders.rs`, `attachments.rs`,
`http.rs`, `tools.rs` and `transfer.rs` are the features, and each owns everything about itself:
its model, its SQL, and the service functions that expose it. Deleting `src/notes/` deletes the feature.

`changelog.rs` is the smallest of them, and the odd one out: it owns no table and reads no
database — the repository's `CHANGELOG.md` is baked into the binary by `include_str!` and
parsed by `changelog/model.rs`. It keeps the convention all the same, the service function in the file
and the rules in the module, which is what lets the parser be tested on its own.
`json.rs` is the other one without a table: it takes a text and answers what the JSON
visualiser draws — see [The JSON visualiser's model](tools/tools.md#the-json-visualisers-model).

`transfer` is the one without a `store.rs`: import and export read and write **whole
libraries**, so they compose the two other stores rather than owning a table. That is also why
it is the only feature allowed a `notes::store::all` — a raw note list, which no service function ever
returns to the interface (see [Data access](interface/backend.md#data-access)). Its rules sit in two modules of its
own instead: `transfer/bundle.rs` (what travels with an export, how an import merges) and
`transfer/file.rs` (reading and writing the file, staged then renamed).

Both follow the same three-part convention:

| File                 | Holds                                                                 |
| -------------------- | --------------------------------------------------------------------- |
| `<feature>.rs`       | the service functions — validate, lock, delegate, translate           |
| `<feature>/model.rs` | the types and the business rules, testable without opening a database |
| `<feature>/store.rs` | the SQL, and nothing else                                             |

`notes/` carries extra modules, all of them notes-specific vocabulary: `language.rs`
(the closed `Language` enum and the heuristics that guess one from pasted content),
`view.rs` (what is asked — `NotesQuery`, `NoteFilter` — what comes back — `NotesView`,
`NoteSection` — plus the search matching and chronological placement that produce it),
`trash.rs` (the 30-day retention, `TrashedNote`, and the purge that erases the attachment
files with the rows) and `checklist.rs` (the closed `NoteKind` enum, `ChecklistItem`, the
normalization of a list and its Markdown rendering).

Its SQL is the one store large enough to be split, into `notes/store/`: `related.rs` for the
three side tables a note owns — tags, checklist items, `{{field}}` values, each keyed on
`note_id` and rewritten whole, so each read, replaced and bulk-loaded the same way — and
`trash.rs` for the queries that reason about `deleted_at`. ⚠️ `notes::trash` and
`notes::store::trash` are the retention's **rules** and its **SQL**; they are the same split
as `model.rs` and `store.rs` everywhere else.

⚠️ `notes::store::trash` is a **soft** delete — it stamps `deleted_at` — where
`spaces::store::delete` and `attachments::store::delete` erase. `notes::store::trash::purge`
is the destructive one, and it is restricted to rows already in the trash.

What is left at the root is what belongs to no single feature:

| Module           | Holds                                                                                             |
| ---------------- | ------------------------------------------------------------------------------------------------- |
| `error.rs`       | `ValidationError`, `StorageError`, and the `AppError` a service function answers                  |
| `db.rs`          | the connection and its `Mutex`, `open`/`open_in_memory`, plus `db::schema` and `db::migration`    |
| `db::iso8601`    | the stored-instant format — millisecond-exact, because the canvas sorts on a TEXT column          |
| `host.rs`        | what the core asks of its shell: `Paths` and an `EventSink`                                       |
| `app_info.rs`    | what the application says about itself: its names from `brand`, its author and toolchain by `build.rs` |
| `name.rs`        | what a space and a folder share about their names: trimmed, never blank, unique whatever the case |
| `closed_enum.rs` | the `closed_enum!` macro: one literal per variant for serde, the column, `Display` and `FromStr`  |
| `count.rs`       | `saturating_u32`, the one conversion a count takes                                                |
| `layout.rs`      | the names on disk — a library's directory and the profile beside it                               |

The library plumbing sits at the root too, and follows the features' split: the service functions in
`vault.rs`, `libraries.rs` and `backup.rs`, the work in a module of each — `vault::gate` (a
library opened under its key and handed to the `Mutex`), `vault::key` and `vault::file`,
`libraries::registry` (the registry and the directories it names) and `backup::copies`
(taking, listing, putting back and rewrapping the copies). `recovery.rs` is small enough to
hold its two functions and `set_aside` together. `attachments` does the same with
`attachments::files`, the bytes on disk beside their records.

This replaces an earlier split into three technical layers (`commands/ → domain/ ← storage/`),
which cost three files and three modules per subject and a `check-layers.sh` script in CI to
hold the direction — for a back-end whose whole job is a CRUD over two entities.

The property that split was really protecting survives on its own: `notes/model.rs`,
`notes/view.rs`, `notes/language.rs` and `spaces/model.rs` import no Diesel,
so their tests run without opening a database — section placement, timezone boundaries, tag
normalisation, search folding, footer choice and expiry thresholds, in a few milliseconds
with no fixture setup.

The features are not fully independent, and that is visible rather than hidden:
`notes/store.rs` calls `spaces::store::exists` before filing a note, `spaces/store.rs`
moves notes out before dropping a space, and `folders/store.rs` writes `notes.folder_id`. The Diesel schema therefore stays shared in
`db/schema.rs` — splitting it per feature would break `allow_tables_to_appear_in_same_query!`.

Serde attributes sit on the model types rather than on a separate DTO family: they shape the
export bundle and the stored JSON, and at this size a second set of types and their mapping
would cost more than it protects. The interface takes the same types, in the same process.
