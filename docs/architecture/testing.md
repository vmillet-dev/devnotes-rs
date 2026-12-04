# Testing

The benchmarks and their figures, the Rust tests, the interface tests and the journeys. [Home](README.md)

## Benchmarks

`cargo bench -p engine`. They are **not in CI**: a timing assertion on a shared
runner flaps, and a suite that flaps is a suite everyone learns to ignore. They run
locally, on demand.

```bash
cargo bench -- --save-baseline main   # before
cargo bench -- --baseline main        # after
```

That comparison is the whole reason the harness is **criterion** and not divan, which is
lighter and pleasanter but does not offer it out of the box. ⚠️ The baseline it writes lives
in `target/criterion/`, which is gitignored: it is local to one machine and dies
with `cargo clean`. The table below is the durable record.

⚠️ **They run at the service functions, without a window.** A service function is four lines —
validate, lock, delegate, translate the error — so `store::*` plus `view::*` captures nearly all
of the cost; the interface adds a queue hop and nothing serialised. The figures below up to
0.19.0 include a `serde_json` round trip that the Tauri bridge paid on every keystroke and that
no longer exists: they are kept as the record of that application.

⚠️ **The corpus is file-backed, never `open_in_memory`.** An in-memory database has no pager
behind a file, no page cache doing real work and no I/O at all — it measures something the
application never does. `benches/corpus.rs` writes 8000 notes of ~13 kB into a temporary file
database — about 104 MB, seeded once per group — and its bodies are accented on purpose: a
pure-ASCII corpus would exercise only `fold`'s fast path.

⚠️ **`Corpus` does not implement `Drop`; its `TempDir` field does, and is declared last.**
Fields drop in declaration order but a `Drop` on the struct runs before all of them, so the
erasure fired while SQLite still held the file open — which Windows refuses to delete over,
and `let _ =` swallowed the error. Six groups leaked a corpus each, 600 MB a run.

Two Cargo details exist solely to make this work, and they are documented here rather than in
`Cargo.toml`: `autobenches = false` (or the shared corpus module is discovered as a benchmark
of its own and reported as entirely unused) and `bench = false` on the lib and both bins (or
cargo runs their built-in harness first, which rejects criterion's own flags).

### The baseline

8000 notes, Windows, release profile with `lto = true`. The last column is the same benchmark
against the 800-note corpus this suite started on, which is what says whether a cost is linear
in the corpus or worse.

| Command                                        | Cost            | 800 → 8000    |
| ---------------------------------------------- | --------------- | ------------- |
| `query_notes`, search matching nothing         | 406 ms          | ×15.1         |
| `query_notes`, unfiltered                      | **403 ms**      | ×14.7         |
| `query_notes`, search folding accents          | 392 ms          | ×15.2         |
| `export_notes` / `import_notes`                | 377 ms / 98 ms  | ×14.1 / ×11.8 |
| `list_tags`                                    | 37.9 ms         | **×64**       |
| `delete_notes` then `restore_notes`, 100 notes | 10.4 ms         | ×1.2          |
| `rename_tags` across the corpus                | 8.2 ms          | ×2.2          |
| `move_notes` / `tag_notes`, 100 notes          | 5.1 ms / 4.2 ms | ×1.9 / ×1.8   |
| `list_trash`                                   | 4.5 ms          | ×10.5         |
| `update_note`                                  | 1.5 ms          | ×1.0          |
| the cookie jar read and unsealed, 500 cookies  | 0.48 ms         | —             |
| `list_global_placeholders`                     | 1.5 µs          | ×1.0          |

One row does not belong to that shape and is measured for a different reason:

| Bench                                 | Cost        | Corpus |
| ------------------------------------- | ----------- | ------ |
| `Vault::derive` at the shipped `Cost` | **52.6 ms** | none   |

⚠️ It seeds no corpus — deriving a key touches no database — and it is here rather than in a
comment because **that number had been taken in a debug build**, where Argon2 is unoptimised:
`vault::key::Cost::default` claimed ~1.2 s, twenty times what the shipped binary pays, and
every argument about the margin rested on it. Criterion builds in release, so a benchmark
cannot be read off the wrong profile by accident, which a hand-run measurement could. The
parameters were left where they are: 64 MiB is three times OWASP's floor and it is the memory,
not the time, that bounds an attacker with a GPU.

The `attachment` group measures one thumbnail, which the editor asks for once per attachment
on the note it opens:

| Bench                                                                | Cost       |
| -------------------------------------------------------------------- | ---------- |
| `read_attachment`, 256 kB                                            | **109 µs** |
| the registry lookup it paid before the library carried its directory | 102 µs     |

The second row is not a command: it is `libraries::registry::open_directory_in` plus the
`create_dir_all` of `attachments/`, which every read paid on top of the first until the open
`Library` carried its directory — nearly half of what a thumbnail cost.

The `body writes` group, and three rows of the first table, measured before and after the write
paths stopped doing per-row work SQLite does once (one run, same machine):

| Bench                                    | Before  | After      |
| ---------------------------------------- | ------- | ---------- |
| `update_note`, body, with a full history | 362 µs  | 299 µs     |
| `update_note`, pin toggled               | 95 µs   | 71 µs      |
| `list_trash`, nothing trashed            | 4.57 ms | **4.5 µs** |
| `tag_notes`, 100 notes                   | 142 µs  | 144 µs     |

A body save read and opened the twenty kept bodies to compare with the newest; it now opens
that one and reads the others' ids. A pin toggled sealed the title, the body and the source to
write a boolean; `NoteChanges::between` seals only what moved. `list_trash` read the tags of
the whole library to decorate an empty list. `tag_notes` did not move: a hundred notes and two
tags is too few comparisons for the set to matter, and it is there for the case with more.

**A filtered query reads the side tables of the notes it fetched.** Up to `BIND_AT_MOST` (500)
notes, `attach_related` binds their ids; past it, it keeps the space's subquery, which is what
the unfiltered read needs and what binding thousands of parameters lost to. Measured on the
160 pinned notes of the corpus (`query_notes, pinned only`): 84 ms before, **73 ms** after,
with the three unfiltered rows unchanged. What is left is not the side tables: the pinned filter
scans the notes table, and the facets are read for the whole space by design.

**A list sends previews** (#21). One run, same machine — slower that day than the baseline
above, so read the ratios: `query_notes` unfiltered went from 648 ms to **549 ms** (−15 %), a
search folding accents from 629 ms to 539 ms, and a search matching nothing did not move, having
nothing to serialise. The larger half is not in those figures: an unfiltered query used to put
~100 MB of bodies on the bridge and now puts **7.3 MB**, and the IPC hop and the WebView's
`JSON.parse` that paid for the difference sit past where the harness stops. What remains is
upstream — reading and opening 8000 sealed bodies, which a preview cannot spare, since the
matching and the fields need them whole.

**Who holds the lock** (#222). Every command takes the one connection `Mutex`, so a slow one
keeps the palette, the editor's commits and the board's saves waiting behind it. Measured after
the previews and the side-table reads, in one full run:

| Command, 8000 notes of ~13 kB          | Holds the lock                   |
| -------------------------------------- | -------------------------------- |
| `export_notes`                         | 639 ms — a gesture, not a typing |
| `query_notes`, unfiltered              | **483 ms** of its 536            |
| `import_notes`, every id already there | 118 ms                           |
| `list_tags`                            | 41 ms                            |
| `delete_notes` + `restore_notes`, 100  | 9.2 ms                           |
| `rename_tags`, `move_notes` (100)      | 7.0 ms, 4.0 ms                   |
| every single-note write                | under 0.3 ms                     |

`query_notes, the locked part` is the fetch and the decorations: 90 % of the command. The lock
is released before `view::build` (and `board::build`), which frees the last 50–80 ms and was the
only cheap half. What it still covers is reading and opening every sealed body, and that follows
the total bytes: half a second for ~104 MB of bodies, a few milliseconds for the few hundred
~1 kB snippets a library actually holds. The day that row matters, the answer is a read
connection beside the writer, not a shorter critical section; the key already travels apart
from the connection (`Library::shared_vault`).

Three things worth reading off the first table.

**`query_notes` has gone past the debounce.** It runs on every keystroke behind a 150 ms
debounce, and at 800 notes its 27 ms sat comfortably inside it. At 8000 it costs 403 ms: the
query fired for one keystroke is still running when the third one after it arrives. That is
what #21 is about, and this is the number that says the problem has stopped being theoretical.
The interface sends the query in flight and the newest, never the ones in between (`QueryCell`,
under "State between frames"), which bounds the wait to two queries rather than shortening one.

**The search is still not what costs.** Folding accents is the _cheapest_ of the three
variants (392 ms against 403 ms unfiltered) — fewer notes survive to be serialised. Fetching
8000 × 13 kB out of SQLite and turning the view into JSON is the whole cost, and work aimed at
making the match faster would be aimed at the wrong half.

**`list_tags` is the one that degrades faster than the corpus.** ×64 for ×10 the data, the only
entry on the table that is markedly super-linear, and invisible at 800 notes where it cost
591 µs. It joins `note_tags` to `notes` to read one nullable column, so each of the 16 000 tag
rows dereferences a ~13 kB note row; the notes table was 10 MB at 800 notes and is ~104 MB at 8000. ⚠️ That is the likely cause and it is **not confirmed** — no query plan was taken. Reading
the file through a mapping (`mmap_size`) halved it, which points the same way: the cost is
pages copied, not tags compared.

### The index on the reference corpora

`cargo bench -p engine --bench index` (`benches/reference.rs` builds two reference libraries
on disk first). Windows 11, Ryzen 7 9800X3D, release profile, the machine
in use meanwhile — orders of magnitude, not a record. **Realistic**: 30 000 notes (20 000
snippets of ~1.5 kB, 5 000 Notes of ~4 kB, 3 000 lists of 20 items, 1 500 Calcul sheets, 500
Dessins of ~20 kB), 4 spaces, 300 folders, 600 tags, 2 000 attachments, and the HTTP side (2 000
requests, 20 000 history entries, 500 cookies). **Stress**: 30 000 snippets of ~13 kB and the same
HTTP.

| Group, measure                             | Realistic | Stress  | Budget          |
| ------------------------------------------ | --------- | ------- | --------------- |
| `index_build`, every slice                 | 1.87 s    | 2.98 s  | ≤ 1.5 s / ≤ 4 s |
| `index_query`, search matching nothing     | 12.2 ms   | 22.4 ms | ≤ 50 / 120 ms   |
| `index_query`, space + tag + pinned        | 2.6 ms    | 2.6 ms  | —               |
| `index_query`, unfiltered                  | 10.5 ms   | 10.9 ms | —               |
| `index_query`, search `etape` (most match) | 10.9 ms   | 10.9 ms | ≤ 50 / 120 ms   |
| `index_query`, `list_tags`                 | 7.6 ms    | 7.7 ms  | ≤ 5 / 10 ms     |
| `index_refresh`, `update_note` (title)     | 0.44 ms   | 0.56 ms | ≤ 5 ms          |
| `index_refresh`, tag then untag 100 notes  | 4.2 ms    | 10.1 ms | ≤ 30 ms         |

**Neither the search nor the view costs any more.** Finding nothing reads every folded text and
stays inside its budget. A query that keeps most notes used to cost what the view cost — every
kept note copied, decorated and cut to its card, 661 ms on the realistic corpus — until the view
held the index's `Arc` entries and computed a card only for the cards shown (`NotesView::display`):
what is left is sorting and sectioning 30 000 shared entries. Two measures are over their budget on this run: the realistic build
(the 60 000 checklist items and the side tables, read per slice) and `list_tags`, which walks
every note's tags at each call.

### The window on the reference corpora

Three tools, none in CI. `benches/reference_profile.rs` writes a reference library into a real
profile; `app::perf` (`DEVNOTES_PERF=<profile> cargo test --release -p ui --lib app::perf --
--nocapture`) replays the journeys below through the real application without a window;
`e2e/examples/footprint.rs` reads memory and idle CPU of the running process from outside,
on the machine's GPU (`DEVNOTES_E2E_GPU`) and painting every frame (`DEVNOTES_E2E_PAINT_ALL`). The
`e2e` flavour cannot be a release build, so that one runs at `CARGO_PROFILE_DEV_OPT_LEVEL=3`.
`app --features profiling` serves egui's frames to `puffin_viewer` (a debug build at
`CARGO_PROFILE_DEV_OPT_LEVEL=3`: a release build refuses it); `puffin_egui` stops at egui
0.33. Each call to the core is logged at `debug` with its duration (→ "What the core was asked").

⚠️ The budgets are for a four-core laptop on integrated graphics; this machine is Windows 11,
Ryzen 7 9800X3D, RTX 5070 Ti. A frame here is a CPU frame (pass and tessellation, the
AccessKit tree included, no GPU). Release without LTO, 6 November 2026.

| Measure                                     | Realistic         | Stress            | Budget                   |
| ------------------------------------------- | ----------------- | ----------------- | ------------------------ |
| Launch → window shown (release)             | **~500 ms**       | **~500 ms**       | ≤ 400 ms                 |
| Unlock → past the gate                      | 140 ms            | 220 ms            | —                        |
| Unlock → first cards                        | 290 ms            | 335 ms            | ≤ 600 / 800 ms           |
| Unlock → first cards, the real window       | 390 ms            | 480 ms            | ≤ 600 / 800 ms           |
| Unlock → index whole                        | **1.67 s**        | 1.96 s            | ≤ 1.5 s / ≤ 4 s          |
| Canvas scrolled, frame p50 / p99            | 5.9 / 8.4 ms      | 5.0 / 6.5 ms      | p99 ≤ 12 ms              |
| Search, asked → drawn, p95                  | 21 ms             | 16 ms             | ≤ 50 / 120 ms            |
| A note opened, window at rest, p50 / p95    | 48 / **87 ms**    | 41 / 45 ms        | ≤ 50 ms                  |
| 1 MB snippet: coloured, window at rest      | 33 ms             | 31 ms             | ≤ 300 ms                 |
| A key typed, 100 kB / 1 MB, p99             | 2.8 / 7.4 ms      | 3.4 / 7.7 ms      | ≤ 16 / 33 ms             |
| Board of ~5 000 cards: first opening        | 316 ms            | 149 ms            | —                        |
| Board scrolled, frame p99                   | 4.9 ms            | 4.8 ms            | 60 frames a second       |
| HTTP rail: loaded / unfolded / scrolled p99 | 19 / 1.3 / 0.9 ms | 16 / 1.3 / 0.7 ms | ≤ 50 ms, 1 frame, 60 f/s |
| Requests searched                           | 9 ms              | 9 ms              | ≤ 30 ms                  |
| HTTP history, first page                    | 1.3 ms            | 1.4 ms            | ≤ 50 ms                  |
| `list_tags` (`cargo bench`)                 | 14 µs             | —                 | ≤ 5 / 10 ms              |

Not measured: a 1 MB response body. A list answers from the first slice of the index and is asked
again when it is whole; a board waits for it. The file stays mapped at 1 GiB until then, as the
fill reads every page, and at 64 MiB after: from the start, the fill took 30 to 50 % longer.
That is what the p95 of a note opened pays, the note read through SQLite's own cache.

| Process, MiB                  | Working set | Private | Dedicated GPU | Idle CPU |
| ----------------------------- | ----------- | ------- | ------------- | -------- |
| At the gate                   | 248         | 445     | 254           | < 0.3 %  |
| Few notes (samples), unlocked | 258         | 450     | 254           | < 0.3 %  |
| Few notes, every area visited | 266         | 453     | 254           | < 0.3 %  |
| 30 000 realistic, unlocked    | 439         | 632     | 254           | < 0.3 %  |
| Realistic, canvas scrolled    | 533         | 721     | 254           | < 0.3 %  |
| 30 000 stress, unlocked       | 1 141       | 1 348   | 254           | < 0.3 %  |
| Stress, canvas scrolled       | 1 221       | 1 423   | 254           | < 0.3 %  |

The budgets are ≤ 350 and ≤ 900 MB resident, read without the GPU driver, which DevNotes does not
ship: `app::perf` prints that figure, 235 MiB on the realistic corpus and **945 MiB on
the stress one**, canvas scrolled. The ~220 MiB between the two tables at the gate are the driver's.
What grows with the text is the index, which keeps each note and its folded copy in clear: the
stress budget holds only if it stops keeping the bodies.

## Rust

`cargo test --workspace --exclude e2e` runs everything but the journeys.
`cargo clippy --workspace --all-targets --all-features -- -D warnings` (`--all-features` is what
compiles the `e2e` flavour) and `cargo fmt --all --check` gate the code; `rustfmt.toml` sets lines
of 110 columns, filled before they are cut, a chain of calls past 80 cut at each call. A commit that
only reformats is named in `.git-blame-ignore-revs`, which GitHub's blame leaves out, and a local one
after `git config blame.ignoreRevsFile .git-blame-ignore-revs`. The workspace `Cargo.toml` sets
`unsafe_code = "forbid"` (D7) and denies `clippy::all` and `clippy::pedantic`.

Unit tests are inline `#[cfg(test)] mod tests` blocks at the bottom of the file they cover —
the idiomatic Rust form, and the one that keeps a test next to what it asserts. Shared
fixtures for the notes tests live in `notes::fixtures`, a `#[cfg(test)]` module in `notes.rs`.
`crates/engine/tests/` holds the integration binaries, which see only the crate's public API. Their
instants, the space and the plain snippet they build on are `tests/common/mod.rs`, once;
`notes` is a directory (`tests/notes/main.rs` and one module per subject — writes, trash,
tags, fields, queries, revisions…) rather than one file of a hundred tests. A test that writes
to disk holds a `tempfile::TempDir`, which removes itself on drop — a failing assertion
included, where a `remove_dir_all` on the last line never ran. The crate's test-only
constructors (`db::open_in_memory`, `db::test_vault`, `Cost::FOR_TESTS`) are public for
`tests/` and `benches/`, and `#[doc(hidden)]` so the API says what they are for.

The tests split by what they need in order to run:

- **Model, view and language** — pure, no database, milliseconds to run. Section placement and
  exhaustiveness, local-midnight boundaries, absurd timezone offsets, tag normalisation,
  Unicode search folding, footer choice, expiry thresholds, the refusal of an unreadable
  `now`, and the JSON wire shape.
- **The stores** — against `open_in_memory()`, which applies the **real** migrations, so the
  tests exercise the actual schema, constraints and cascades rather than a stand-in. They pass
  timestamps explicitly instead of reading the clock, which makes assertions on `created_at` /
  `updated_at` deterministic. A `query` helper in the test module recomposes
  `fetch` + `notes::view::build` so the whole read path stays covered end to end.
- **`db` and `error`** — that a poisoned mutex is taken back with its transaction rolled
  back, and that each error variant maps to the right code and params.
- **The service functions** — `tests/commands/`, one module per feature, on an `Engine` over a
  temporary profile, the way the interface calls them: what a service function adds to the store
  is what they check — the lock, the validation before it, and the code a failure answers.

Test names and comments are in English. `notes::store::list` survives only as a `#[cfg(test)]`
helper — no service function returns a raw list.

## The interface

`crates/ui` is tested with `egui_kittest`, inline like the rest. `testing::harness()` is a
harness drawing with the application's fonts; `testing::backend()` a real core over an empty
temporary profile, `testing::unlocked()` the same with a library created through the gate's
calls; `services::time::fake::FakeClock` the time. A control is found by its `author_id` —
the `data-testid` its Angular twin had, set by `widgets::address` — so a ported scenario reads
like the old one. **No fake reimplements a core rule**: only the platform (dialogs, window,
clipboard, notifications, the clock) is faked. The harness refuses a control without an accessible name (kittest's check,
on by default and left on).

**A test waits on conditions, never on a number of frames.** `testing::settle` waits until the
core has nothing in flight — answers, and the work it goes on with after one, such as the index
filling behind an unlock (`Backend::background`) — then lets the window draw, and goes round
again while drawing launches more. It returns once a drawing launched nothing: everything
answered is then on screen. A window that still repaints at that point repaints forever, and the
test fails. `testing::locked()` closes a library before a second core opens its profile, as a
process that ended leaves it. The widget bench runs with reduced motion, so its spinner rests.

`app::captures` drives the whole window (`DevNotesApp`) through the gate's states, the title
bar and the banners, and renders each in both themes on a software adapter — WARP on Windows,
lavapipe on Linux — into `DEVNOTES_CAPTURES` when it is set. `test-rust` sets it and uploads
the PNGs as `captures-<os>`, to be looked at beside the reference's captures. Nothing compares
pixels (D24).

`app::screens` replays the reference's own screens, its data, gestures, file names and window
sizes: `DEVNOTES_SCREENS=<dir> cargo test -p ui --lib app::screens` writes the PNGs to set beside
the `angular-reference` zip, one profile copy a screen since a board shown or a rail put away is
remembered. Without the variable it does nothing, and CI does not set it. The three tours of the
README (`docs/gifs/tour-notes.gif`, `tour-tools.gif`, `tour-http.gif`) are frames of those
screens, two seconds each, assembled by `cargo run -p app --example tours -- <dir>`: in the dark
theme throughout, with one palette a loop. A frame of another theme, or a file of a megabyte,
fails `crates/app/tests/tours.rs`.

## The journeys, on the assembled window

A journey drives the **real application** — the built binary, a real window, real `wgpu`, a
real SQLite file — on a blank profile, and knows of it only what it shows. The binary is the
`e2e` flavour, `cargo build -p app --features e2e --target-dir target/e2e`: eframe's
`inspection` feature, the software adapter whatever the machine offers (WARP, lavapipe, as on
the runners), a window painted only on the frames a capture asks for (`app::unpainted`: the
driver reads the AccessKit tree, which every pass builds, and a painted frame cost up to 300 ms
on WARP; `DEVNOTES_E2E_PAINT_ALL` paints every frame, to watch a journey run), and the doors the
protocol has no way through — `--action <name>` from a second launch for a global action (any
flavour hears it, a desktop's shortcut runs it), and in this flavour alone `--action close`, the
event the close button sends (`ViewportCommand::Close` is pushed as the same
`ViewportEvent::Close`), and `--action tray:<entry>`, what the tray's menu hands over;
`platform::dialog::from_scenario`, a file dialog answering the path `DEVNOTES_E2E_DIALOG`'s file
holds; `DEVNOTES_E2E_UPDATES`, where a new version is looked for
(`platform::updater::scenario`); `platform::desktop::from_scenario`, an « open with » that starts
no program, so an attachment opened leaves its plain copy for the journey to read under the
profile. Whether the window is out of sight is `window-shown` or
`window-hidden` in the tree (`app::sight`), and `window-put-away` how many times it went, read
from the commands the application sent: the same answer on every system, whatever its window
manager does. ⚠️ macOS minimises a closed window, and a minimised window paints nothing: eframe
runs `logic` alone then, outside any pass, so a wrapper of the application reads the commands
after `logic` and after `ui`, where a plugin would miss the window brought back; a journey reads
nothing while it is away, `Driver::settle_out_of_sight` takes the « not painting » answer there
as the window gone, and the count is read once it is back. Under Linux, journey 7 serves a session
bus and a StatusNotifierWatcher of its own, and clicks the tray's real menu. ⚠️ **Its inspection
port has no authentication**: a release build of the flavour does not compile
(`compile_error!`), and `lint-rust` checks that the default build does not link
`egui_inspection`. Its own target directory keeps every other build from overwriting it.

`e2e/`, at the root beside the product's crates, holds the driver (`driver.rs`) and on it the
**SDK of the person's acts** (`sdk/`, one file per area), the only thing a journey is written on:
`CONTRIBUTING.md` → "The end-to-end journeys". The driver starts the flavour with
`--profile <dir>` and `EGUI_INSPECTION=127.0.0.1:<free port>`, and speaks egui's inspection
protocol: it reads the AccessKit tree, finds a control by its `author_id`, clicks the middle of its
box, types, presses a key at its place (the area keys read the position), captures the window.
`App::expect` and `App::expect_eq` read the `Screen` — the reads of each area, plain values taken
from the tree — until their condition holds, with no `Settle` between reads: `Settle`
waits for egui to be idle, not for the core, whose answer arrives frames later, and each read
already renders a frame (up to 300 ms on WARP). A click is a press and a release in two frames:
in one, a menu opened by it is closed by it. The flavour hears the driver's pointer alone, and
takes a press of any length for a click (`app::pointer`): the system's pointer moving between
the two, or a frame of a busy runner outlasting egui's 0.8 s, would make the click a drag. `App::relaunch` asks `--action quit`, waits for the
process to end its queue drained, and starts it again on the same profile. The journeys' requests
go to a server of the suite's own (`server.rs`), never to the network. A failed journey leaves its
last screen and the application's log, from `debug` up (→ "The three outputs"), in
`target/e2e/scenarios/<journey>/`, beside its captures.

| Journey                           | What is walked                                                              |
| --------------------------------- | --------------------------------------------------------------------------- |
| `01_first_day`                    | the first launch, the library made, the samples, the documentation          |
| `02_snippet_to_paste`             | a snippet written, found, filled and copied, a JSON explored                |
| `03_keeping_a_note`               | attachments, versions, the trash and undo, drafts over a relaunch           |
| `04_other_kinds`                  | a Note, a todo list, a calculation and a drawing                            |
| `05_finding`                      | the search, the filters, the selection and the tags                         |
| `06_spaces_and_board`             | spaces, folders and the board                                               |
| `07_reaching_from_anywhere`       | a second launch, the palette, the clipboard, the tray, the window put away  |
| `08_tools`                        | the tools' home, the catalogue as one table, what is kept, the files        |
| `09_calling_an_api`               | collections, requests, answers, environments, code, the history             |
| `10_scripts_and_runs`             | scripts, tests, what stops a send, a collection run                         |
| `11_libraries_and_transfer`       | several libraries, exports and imports                                      |
| `12_looking_after_the_library`    | the phrase, the copies, a damaged file, a forgotten phrase                  |
| `13_making_it_mine`               | the preferences, the keys, the areas, the window, an update                 |
| `14_nothing_readable_on_the_disk` | every sealed kind written, the profile read from outside, a plain copy gone |

One file per journey, one `#[test]` of named steps (`e2e::step`):
`cargo test -p e2e --test 01_first_day` runs one, `cargo test -p e2e` all of them, one file after
the other. Each launches its own application on its own profile, so the files never share a
process. `cargo test --workspace` is run with `--exclude e2e`. `e2e/clippy.toml` refuses
`std::thread::sleep`: a journey waits on conditions, never durations.

In CI, the `e2e` job of `ci.yml` runs once per platform from `changes` on, beside the Rust
tests: it builds the flavour into its cached `target/`, runs `cargo test -p e2e` — under
`xvfb-run` with lavapipe and openbox on Linux (maximising a window is a window manager's answer,
which journey 13 reads), on WARP on Windows — and uploads `scenarios/`. The journeys are not split
into groups (plan, D31): were the suite to grow long, it is split by file name, never by a list
kept by hand.

**The first job that fails stops everything**, whichever it is: lint, a Rust leg, Sonar, an e2e
leg, an advisory. Its last step, `if: failure()`, dispatches `stop.yml` with the run's id, and
that workflow cancels every unfinished run of the commit. ⚠️ Not `gh run cancel` from the failing
job itself: cancelled from inside, the job ends « cancelled » and hides what failed. A run
Dependabot started has a read-only token and cannot dispatch: it runs to the end.

**The suite blocks.** It once carried `continue-on-error: true` while it earned its keep, and a
real bug — a note keeping its title and losing the body typed after it — sat red on one platform
across three merges while the run read `success`. A job whose failure reads as a pass is not a
weak signal, it is a false one: a flaky run blocking a merge until it is re-run is the price
worth paying.

**What the journeys do not reach**: the system's file dialog (the flavour answers the path the
journey fixed), the tray's icon outside Linux, a global accelerator pressed on the machine (a second launch's
`--action` stands for it), and the packages themselves — installed and updated by
`packages.yml` (→ "Releasing").
