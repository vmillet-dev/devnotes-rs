# Overview

The crates, how a feature is laid out across them, and the application's names.
[Home](README.md)

**In short**

- **One Rust process**: an egui window (`crates/ui`) over a core (`crates/engine`) that owns
  everything that is not drawing. No WebView, no IPC: the interface calls the core in the same
  process, through one façade and three queues (→ "Backend and events").
- **One other process**: the application started again as a **script host**, to run a request's
  scripts in QuickJS (→ "Request scripts, in a process of their own").
- **Data processing belongs to the core**: filtering, grouping, facets, tag normalisation and
  what a card's footer shows run in `crates/engine/src/notes/`. The interface describes what was
  asked and draws the view it gets back. Its exceptions: formatting a relative time (it must age
  on its own), syntax highlighting (it colours a draft not yet stored), layout and pure UI.
- **Feature-first**: a feature is a file of service functions, a model and a store.

## The crates

```mermaid
flowchart LR
  app["app<br/>the binary"] --> ui["ui<br/>the egui window"]
  app --> engine
  app --> platform
  ui --> engine["engine<br/>the core"]
  ui --> platform["platform<br/>the OS"]
  ui --> text["text<br/>editing core"]
  ui --> richtext["richtext<br/>a Note's document"]
  ui --> drawing["drawing<br/>a Dessin's scene"]
  ui --> i18n["i18n<br/>translations"]
  engine & platform & i18n & richtext --> brand["brand<br/>the names"]
```

The core depends on none of the editing crates: `text`, `richtext` and `drawing` are the
interface's, and what they need decided comes from `engine` as an argument (D10).

| Crate              | Holds                                                                                                 | Names no |
| ------------------ | ----------------------------------------------------------------------------------------------------- | -------- |
| `crates/engine`    | the core: SQLite and the vault, libraries, the notes index, HTTP, the tools, the documentation, the changelog | egui, eframe, platform |
| `crates/ui`        | the window: the frame, its state, its screens, its widgets                                            | —        |
| `crates/app`       | the binary: `main`, the log, the renderer, the desktop it hands the window; its icons and packages    | —        |
| `crates/platform`  | what is asked of the operating system: paths, window geometry, one instance, tray, global keys, clipboard, dialogs, notifications, autostart, links, updater | egui, the core |
| `crates/text`      | the editing core: a rope, its selection, undo, search, indent, highlighting, Prettier, the `{{…}}` shield | egui |
| `crates/richtext`  | a Note's document: blocks and marks, read from Markdown and written back, its edits and undo          | egui |
| `crates/drawing`   | a Dessin: the stored scene, its geometry, text lines, SVG and pictures, its gestures                  | egui |
| `crates/i18n`      | the interface's strings (`translations/{fr,en}.json`), keys checked at build time, plurals, formats   | —        |
| `crates/brand`     | the application's names, read from the root `Cargo.toml` (D36)                                        | everything |
| `e2e/`             | the end-to-end driver, its SDK and the fourteen journeys, on the assembled window                    | —        |
| `golden/`          | exact outputs tests compare with (its README says which)                                              | —        |

A rule two crates need is decided in the core and handed to the others as a result: what a
`{{field}}`, an HTTP variable or a heading is lives in `engine`, and the editing crates take
ranges.

## Feature-first, not layer-first

The core is filed by **subject**. Each feature owns its model, its SQL and its service functions;
deleting `src/notes/` deletes the feature.

| File                 | Holds                                                                 |
| -------------------- | --------------------------------------------------------------------- |
| `<feature>.rs`       | the service functions — validate, lock, delegate, translate the error |
| `<feature>/model.rs` | the types and the rules, tested without opening a database            |
| `<feature>/store.rs` | the SQL, and nothing else                                             |

The features: `notes`, `spaces`, `folders`, `attachments`, `http`, `tools`, `transfer`, and the
small ones without a table — `changelog` (the baked-in `CHANGELOG.md`, parsed by
`changelog/model.rs`), `docs` (the compiled-in `docs/content`), `json` (what the JSON visualiser
draws, → "The JSON visualiser's model").

- **`notes/` carries its own vocabulary**: `language.rs` (the closed `Language` and detection),
  `kind.rs`, `view.rs` (`NotesQuery` in, `NotesView` out, and the search and placement between),
  `trash.rs` (the retention), `checklist.rs`, `placeholder.rs`, `revision.rs`, `priority.rs`,
  `markdown.rs`, `calc/`, `drawing.rs`, `convert.rs`, `duplicate.rs`. Its SQL is split into
  `notes/store/` (`related.rs` for the side tables rewritten whole, `trash.rs`, `revisions.rs`,
  `pictures.rs`).
- **`transfer` has no `store.rs`**: import and export read and write whole libraries, composing the
  other stores, and it is the one feature allowed a raw note list (`notes::store::all`), which no
  service function returns (→ "Data access"). Its rules are `transfer/bundle.rs` (what travels,
  how an import merges) and `transfer/file.rs` (the archive).
- ⚠️ `notes::store::trash` is a **soft** delete (`deleted_at`), where `spaces::store::delete` and
  `attachments::store::delete` erase; `notes::trash::purge` is the destructive one, restricted to
  rows already in the trash.
- **The features are not fully independent, visibly**: `notes/store.rs` checks a space exists,
  `spaces/store.rs` moves notes out before dropping a space, `folders/store.rs` writes
  `notes.folder_id`. The Diesel schema is shared (`db/schema.rs`): split per feature, it would break
  `allow_tables_to_appear_in_same_query!`.
- **Serde sits on the model types**: they shape the export bundle and the stored JSON, and a second
  family of types with its mapping would cost more than it protects.

What belongs to no single feature sits at the root:

| Module           | Holds                                                                                              |
| ---------------- | -------------------------------------------------------------------------------------------------- |
| `error.rs`       | `ValidationError`, `StorageError`, and the `AppError` a service function answers                   |
| `db.rs`          | the connection and its `Mutex`, the db queue, `db::schema`, `db::migration`, `db::iso8601`         |
| `index.rs`       | the notes index (→ "The notes index")                                                              |
| `host.rs`        | what the core asks of its shell: `Paths` and an `EventSink`                                        |
| `durable.rs`     | a file written durably: staged, flushed, renamed, its folder flushed                               |
| `app_info.rs`    | what the application says about itself: its names from `brand`, its author and toolchain           |
| `name.rs`        | what a space and a folder share about their names: trimmed, never blank, unique whatever the case  |
| `closed_enum.rs` | `closed_enum!`: one literal per variant for serde, the column, `Display` and `FromStr`             |
| `count.rs`       | `saturating_u32`, the one conversion a count takes                                                 |
| `layout.rs`      | the names on disk: a library's folder and the profile beside it                                   |

The library plumbing follows the same split: the service functions in `vault.rs`, `libraries.rs`,
`backup.rs` and `recovery.rs`, the work in `vault::gate`, `vault::key`, `vault::file`,
`libraries::registry` and `backup::copies` (→ "Libraries").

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

- **`crates/brand` is their one reader**: its `build.rs` refuses a value that could not name a file,
  a folder, a key or a URL, and hands them to `brand::NAME`, `AUTHOR_HANDLE`, `SLUG`, `IDENTIFIER`,
  `EXTENSION` and `SITE`; each is also a macro for a constant built with `concat!`
  (`concat!(brand::slug!(), ".sqlite3")`). The CI reads them through `scripts/names.mjs`.
- **A few names stay literal**, where Cargo and the file system read no variable: the binary's
  `[[bin]] name` and `CARGO_BIN_EXE_…`, the packager's and the deb's and rpm's names and paths,
  `packaging/<slug>.desktop`, `Upstream-Name` in `packaging/copyright`, `icons/<slug>.svg`. A
  rename edits them by hand; `crates/app/tests/names.rs` fails while one differs from the values.
- The names nobody outside the process reads carry none: `--script-host`, `__prelude`, the `network`
  thread. The `DEVNOTES_` prefix of the environment variables stays, the owner's choice.
- **The documentation and the site read them too**: a page of `docs/content` writes `{{app}}`,
  `{{slug}}`, `{{identifier}}`, `{{extension}}`, `{{site}}` and `{{repository}}`, filled by `engine::docs` and by
  `website/scripts/docs.mjs`, which also writes the site's `core/generated/names.ts` (the name, the
  slug, the address, the repository). Prose has no variable: the README, `CONTRIBUTING.md`, these
  pages, `CLAUDE.md`, `.claude/` and `website/package.json` are edited by hand at a rename;
  `CHANGELOG.md` is history, never rewritten.

**What a rename costs**, accepted and not migrated: an archive under the previous extension is no
longer offered by the import's filter; a request history holding the previous User-Agent shows it as
a header of its own; a library, its preferences and its arrangement are not found under the new
identifier and file names (their files stay on the disk); a Note holding a drawing no longer finds
it; the autostart entry and the shortcuts of an installed copy stay behind; an installed copy keeps
the update address it was built with. Before a release under a new name, the owner sees to what is
not code: the new domain and its redirects, the GitHub repositories, the website's deploy key.
