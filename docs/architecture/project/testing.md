# Testing

The benchmarks and their figures, the Rust tests, the interface tests and the journeys. [Home](../README.md)

**In short**

- `cargo test --workspace --exclude e2e` runs everything but the journeys; clippy (pedantic,
  `--all-features`) and rustfmt gate the code.
- State is tested against the real core on a temporary library; only the platform is faked.
- Tests wait on conditions, never on durations or frame counts.
- Fourteen journeys drive the real binary through egui's inspection protocol, one after the other.
- Benchmarks run locally, never in CI; their figures are kept here.

## Benchmarks

`cargo bench -p engine`. They are **not in CI**: a timing on a shared runner flaps, and a suite
that flaps is one everyone learns to ignore. They run locally, on demand, compared with a
baseline:

```bash
cargo bench -- --save-baseline main   # before
cargo bench -- --baseline main        # after
```

That comparison is why the harness is criterion. ⚠️ The baseline lives in `target/criterion/`,
local to one machine; the tables below are the durable record.

- **They run at the service functions, without a window**: a service function is four lines, so
  the store and the view hold nearly all the cost; the interface adds a queue hop.
- ⚠️ **The corpus is file-backed, never `open_in_memory`**: an in-memory database has no pager
  and no I/O, and measures something the application never does. `benches/corpus.rs` writes 8 000
  notes of ~13 kB (about 104 MB) once a group, accented on purpose, or only `fold`'s ASCII path
  would be measured.
- ⚠️ **`Corpus` does not implement `Drop`; its `TempDir` field does, and is declared last**: a
  `Drop` on the struct would run before the fields, while SQLite still holds the file, which
  Windows refuses to delete.
- `autobenches = false` (or the shared corpus module is taken for a benchmark) and `bench = false`
  on the lib and the bins (or their built-in harness rejects criterion's flags).

### The core's commands

`cargo bench -p engine --bench commands`: the store and the view a service function calls, on 8 000
notes of ~13 kB, without the index's refresh. Run in a Linux container (4 vCPU, Xeon at 2.3 GHz),
release profile, 4 December 2026: orders of magnitude, to compare with a baseline on one machine,
not between machines.

| Group                      | Measure                                   | Median      |
| -------------------------- | ----------------------------------------- | ----------- |
| whole-corpus read (SQL)    | `query_notes`, unfiltered                 | 620 ms      |
|                            | search matching nothing                   | 537 ms      |
|                            | search folding accents                    | 602 ms      |
|                            | pinned only (160 notes)                   | 41 ms       |
|                            | the locked part (fetch and decorations)   | 396 ms      |
| single write               | `update_note`, a title                    | 59 µs       |
| body writes                | a body, with a full history               | 319 µs      |
|                            | a pin toggled                             | 74 µs       |
| bulk over 100 notes        | `tag_notes`                               | 153 µs      |
|                            | `move_notes`                              | 2.9 ms      |
|                            | `delete_notes` then `restore_notes`       | 8.6 ms      |
| corpus-wide aggregation    | the tags' usage (SQL)                     | 13.9 ms     |
|                            | `list_trash`, nothing trashed             | 3.0 µs      |
|                            | `list_global_placeholders`                | 0.8 µs      |
| corpus-wide rewrite        | `rename_tags`                             | 6.6 ms      |
| disk                       | `export_notes`                            | 696 ms      |
| attachment                 | `read_attachment`, 256 kB                 | 91 µs       |
| unlock                     | `Vault::derive` at the shipped cost       | 95 ms       |
| cookie jar, 500 cookies    | read and unsealed                         | 0.49 ms     |

⚠️ `import_notes` does not run on this corpus: its export, repetitive text, compresses past the
hundredfold the import's ceiling allows (→ "Import, export and copying out"), and is refused as a
decompression bomb.

⚠️ **The whole-corpus read is the SQL path the index replaced**: `store::fetch` then `view::build`,
every sealed body opened. No keystroke pays it any more — a list reads the index, about 10 ms
(below) — but it is what the index's oracle runs, and the order of what the fill reads.

- **A write is under a millisecond**; a batch of 100 a few. A pin toggled seals only what moved
  (`NoteChanges::between`); a body saved opens the newest kept body alone to compare.
- **`Vault::derive` is measured in release**, as the shipped binary pays it: a debug build runs
  Argon2 unoptimised, twenty times slower. 64 MiB is three times OWASP's floor; it is the memory,
  not the time, that bounds an attacker with a GPU.

### Who holds the lock

Every service function takes the one connection `Mutex` on the db thread, so a long one keeps the
others waiting behind it (→ "One thread, one lock").

- **A list no longer holds it**: `query_notes`, `board_view` and `list_tags` read the index, which
  has a lock of its own and hands out `Arc`s.
- **The index's fill holds it a slice at a time** (2 000 notes a job), so a search typed meanwhile
  waits for one slice, not for the whole corpus.
- **What holds it longest is a gesture, not typing**: an export reads its rows there (its files are
  written off the queue), an import merges there, a restore and a passphrase change take their
  time. Every single-note write is under a millisecond.

The day the lock matters, the answer is a read connection beside the writer, not a shorter critical
section; the key already travels apart from the connection (`Library::shared_vault`).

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
  Unicode search folding, footer choice, expiry thresholds, and the JSON written to disk.
- **The stores** — against `open_in_memory()`, which applies the **real** migrations, so the
  tests exercise the actual schema, constraints and cascades rather than a stand-in. They pass
  timestamps explicitly instead of reading the clock, which makes assertions on `created_at` /
  `updated_at` deterministic. A `query` helper in the test module recomposes
  `fetch` + `notes::view::build` so the whole read path stays covered end to end.
- **`db` and `error`** — the pragmas each connection is opened with, the db queue's order, and
  that each error variant maps to the right code and params.
- **The service functions** — `tests/commands/`, one module per feature, on an `Engine` over a
  temporary profile, the way the interface calls them: what a service function adds to the store
  is what they check — the lock, the validation before it, and the code a failure answers.

Test names and comments are in English. `notes::store::list` survives only as a `#[cfg(test)]`
helper — no service function returns a raw list.

## The interface

`crates/ui` is tested with `egui_kittest`, inline like the rest. `testing::harness()` is a
harness drawing with the application's fonts; `testing::backend()` a real core over an empty
temporary profile, `testing::unlocked()` the same with a library created through the gate's
calls; `services::time::fake::FakeClock` the time; `testing::listen` hears the log lines. A
control is found by its `author_id` (set by `widgets::address`). **No fake reimplements a core
rule**: only the platform (dialogs, window,
clipboard, notifications, the clock) is faked. The harness refuses a control without an accessible name (kittest's check,
on by default and left on).

**A test waits on conditions, never on a number of frames.** `testing::settle` waits until the
core has nothing in flight — answers, and the work it goes on with after one, such as the index
filling behind an unlock (`Backend::background`) — then lets the window draw, and goes round
again while drawing launches more. It returns once a drawing launched nothing: everything
answered is then on screen. A window that still repaints at that point repaints forever, and the
test fails. `testing::locked()` closes a library before a second core opens its profile, as a
process that ended leaves it. The widget bench runs with reduced motion, so its spinner rests.

`app::captures` drives the whole window (`App`) through the gate's states, the title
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

**The suite blocks.** No job carries `continue-on-error`: a job whose failure reads as a pass
is not a weak signal, it is a false one. A flaky run blocking a merge until it is re-run is the
price worth paying.

**macOS, once: on the pull request into main.** Its hosted runners are often missing (« not
acquired … even after multiple attempts »): a leg that never gets one ends « cancelled » after a
quarter of an hour and turns the run red, `continue-on-error` or not, and a re-run each time was
the cost. So the macOS legs of `test-rust` and `e2e` run on a pull request into main alone, where
they decide as the others do; a push, to main or a milestone branch, and a pull request into a
milestone branch run Linux and Windows. The push that follows a pull request into main checks
again the tree that pull request checked (its run is on the merge result): a macOS regression
still cannot reach main, and the release, which builds and checks its two macOS packages, waits
on no macOS run of CI.

**What the journeys do not reach**: the system's file dialog (the flavour answers the path the
journey fixed), the tray's icon outside Linux, a global accelerator pressed on the machine (a second launch's
`--action` stands for it), and the packages themselves — installed and updated by
`packages.yml` (→ "Releasing").
