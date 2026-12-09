# Contributing to DevNotes

Thanks for taking the time. This file covers what the compiler and CI cannot tell you: the
handful of conventions that are load-bearing, and where the traps are.

DevNotes is licensed under the [GNU GPL v3.0](LICENSE). Opening a pull request means you agree
to have your contribution distributed under those terms.

DevNotes is Rust alone: an egui window over a core, in one process. The decisions taken for it
are in [docs/architecture/decisions.md](docs/architecture/decisions.md). It was an Angular +
Tauri application until 1.0.0, which stays whole, sources and scenarios, at the `angular-reference`
tag.

## Getting set up

You need Rust via `rustup` — the toolchain is pinned in `rust-toolchain.toml`, so a new stable
release cannot turn CI red on a commit nobody touched — and, on Linux, what the window opens
(on Ubuntu: `libxkbcommon-x11-0`, plus `mesa-vulkan-drivers` for a machine without a GPU
driver). Nothing else: no WebView, no Node, to build and run the
application.

```bash
cargo run -p app -- --profile ../devnotes-profile
```

`--profile` keeps the run apart from an installed DevNotes: its libraries, logs and window
geometry all go in that directory.

A debug build writes its log on the terminal from `debug` up, a release from `info`; the file under
the profile's `logs/` keeps warnings and errors, each after the lines that led to it. `DEVNOTES_LOG`
changes the levels for one run, in `flexi_logger`'s syntax
(`DEVNOTES_LOG=engine=trace,ui::backend=debug cargo run -p app -- …`); what a line may say is in
[docs/architecture/project/logs.md](docs/architecture/project/logs.md).

Node.js 24 runs the release scripts, which have no dependency; nothing is installed at the root.
The website has its own project in `website/`.

## What CI checks

Run these before pushing; they are exactly what the pipeline runs.

```bash
node --test "scripts/*.test.mjs"
```

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets --all-features -- -D warnings && cargo test --workspace --exclude e2e
```

`--all-features` is not optional: it is what compiles the `e2e` flavour, which nothing else
type-checks.

## The end-to-end journeys

A journey (`e2e/tests/`) is a person with a goal, walking the assembled application from one end to
the other: named steps, each opening on what they want and ending on what they see. The branches,
the edge cases and the error codes are the unit tests'. A journey is written on the SDK
(`e2e/src/sdk/`), the person's acts on the window, area by area:

```rust
step("a wrong phrase is refused and says so", || {
    app.gate().try_phrase("not the phrase");
    app.gate().expect_wrong_phrase("the gate says the phrase is wrong");
});
```

**Running them.** Build the flavour they drive first, every time `crates/` changed:

```bash
cargo build -p app --features e2e --target-dir target/e2e
```

then the suite with `cargo test -p e2e`, or one journey with
`cargo test -p e2e --test 01_first_day`. Each runs on a profile of its own, gone at its end. The
window takes the keyboard: leave the machine alone meanwhile.

**Watching one.** The window stays blank while a journey runs: a painted frame costs up to 300 ms on
the software renderer CI has, and what the SDK reads, the accessibility tree, is built without
painting. `DEVNOTES_E2E_PAINT_ALL=1` paints every frame, and `DEVNOTES_E2E_GPU=1` does it on the
machine's graphics card, which is smoother.

**What it leaves.** Captures go to `target/e2e/scenarios/<journey>/` (elsewhere with
`DEVNOTES_E2E_OUTPUT`), and a failed journey leaves there its last screen (`failure.png`), the
application's log — every level from `debug`, where a person's keeps warnings and what led to them —
and what it wrote in its terminal, errors alone. A journey that passes leaves neither, and the
console of a run shows the steps, never the application's log. CI keeps the same folder for each
system.

**When a change breaks a journey**, read the step that failed, then open its last screen and its log.
Run that journey alone and watch it. Then mend the application; or the step, if what the person does
or sees changed on purpose; or the SDK, if only a control's name or place did. A journey never waits
on a duration and is never run again until it passes.

**Checking what the screen shows.** A journey checks with `app.expect(|s| …, says)`, which reads
the screen until it holds, or `app.expect_eq(|s| …, wanted, says)`, whose failure says what was
read last: « wanted 7, still 6 after 30s ». `s` is the `Screen`, where each area adds its reads
as plain values — `s.cards()` and `s.card(note)` (title, pin, folder, progress…), `s.editor()`
(title, code, tags, footer…), `s.zones()`, `s.tabs()`, `s.request()`, `s.response()`… —, never
an id or a coordinate. `app.read(|s| …)` keeps a value for a later step, so that a count is
compared to the one before rather than written once; `app.expect_still` checks what must not
happen. The sentence comes last everywhere.

```rust
step("a word of a list is found, and quoted on its card", || {
    let before = app.read(|s| s.cards().len());
    app.notes().search("walrus");
    app.expect(|s| s.card(LIST).is_some_and(|card| card.says("warn the walrus")), "the card quotes it");
    app.expect(|s| s.cards().len() < before, "fewer notes answer");
});
```

The expectations written over and over stay as shortcuts of their area (`notes().expect_cards`,
`expect_card`, `editor().expect_code_holding`, `response().expect_body`…), and so do those of what
is not on the screen: `clipboard()`, `files()`, `disk()`, the preferences on disk, the window gone
and back.

**Adding to the SDK.** A journey defines no act of its own: one it lacks is a method of the area it
belongs to, with a line of doc. An act is a verb (`create_library`); it acts through the window
alone, waits for it before and after, and lets no `author_id`, coordinate or duration out. A fact
the screen shows that `Screen` does not read yet is a read of its area: a field of its view, or a
method of `Screen` in the area's file. A shortcut `expect_…` comes once the same check is written
a third time, never for one step. A control without an `author_id` gets one through
`widgets::interact`. The catalogue is `cargo doc -p e2e --no-deps --open`.

## The scripts

| Command                            | What it does                                                                 |
| ---------------------------------- | ---------------------------------------------------------------------------- |
| `node --test "scripts/*.test.mjs"` | The release scripts' tests, and the architecture wiki's references and links |
| `node scripts/prettier.mjs`        | Copies the Prettier compiled in into `crates/text/prettier`                  |
| `cargo bench -p engine`            | The core's benchmarks (not in CI; see `docs/architecture/project/testing.md`)        |
| `cargo run -p app --example icons` | Redraws `crates/app/icons/` from `devnotes.svg`                              |

## The layout

```
crates/engine/src/
  notes/          The notes feature: model.rs, language.rs, view.rs, placeholder.rs,
                  trash.rs, checklist.rs, store.rs
  index/          The open library's notes, decrypted and folded, in memory
  spaces/         The spaces feature: model.rs, store.rs
  attachments/    The attachments feature: model.rs, store.rs (the bytes live on disk)
  transfer/       Import, export, share: the exchange format and the Markdown rendering
  db.rs           Connection, migrations, schema, stored-instant format
  error.rs        The three errors and the translation between them
crates/ui/        The interface: its state, its screens, its widgets
crates/app/       The binary, its icons and its packages
crates/text/, richtext/, drawing/
                  The editing cores: code, Notes, drawings
crates/platform/  What is asked of the operating system
crates/i18n/      The interface's translations
e2e/              The end-to-end suite: journeys on the assembled window, and their SDK
golden/           Test data: exact outputs the tests compare with (its README says which)
docs/             Architecture notes, the release procedure, the manual checklist, the README's GIFs
docs/content/     The user documentation, in French and English: the site and the application
                  read it (its README says how to write it)
website/          devnotes.fr, published by itself when it or docs/content/ changes on main
```

A change a user sees updates `docs/content/` in both languages, in the same pull request.

Everything is filed by **subject**, not by technical nature. Each feature owns its model, its
SQL and the service functions that expose it. Deleting `crates/engine/src/notes/` deletes the
feature. [docs/architecture/](docs/architecture/README.md) is the detailed reference, a page an area
— read the one a structural change touches before making it, and keep it in step.

## Things that are not guesswork

**Migrations are append-only.** A model change means a new `crates/engine/migrations/`
directory, never an edit to one that already shipped — it has already run on installed
databases. `crates/engine/src/db/schema.rs` is **hand-written**, not generated, so a new column
means editing both it and the SQL.

**Errors are codes, not strings.** Service functions return `Result<T, AppError>` carrying a
stable `code`, its interpolation `params` and a technical `detail`. A French sentence must never
reach an English UI, and `detail` never reaches the screen at all.

**No user-facing text lives in Rust code.** The interface's strings are translation keys,
resolved from `fr.json` and `en.json`; a new note gets an empty title and the UI renders a
translated placeholder. The one exception is `CHANGELOG.md`, which is data shipped as a file.

**Business rules live in `<feature>/model.rs`**, which imports neither Diesel nor the UI, so
its tests run without a database. `<feature>/store.rs` is SQL and nothing else.
`<feature>.rs` holds the service functions: validate, lock, delegate, translate the error — one
that grows means a rule landed in the wrong place.

## Style

Code, comments, docstrings and test names are in **English**. UI strings are translation
keys — add to both `fr.json` and `en.json`.

**Comments record decisions, not narration.** Keep one only when it says something the code
cannot: a load-bearing ordering, a platform trap, a non-obvious invariant, or why the obvious
approach was rejected. Anything restating a signature or narrating the next line belongs in
neither.

Rust unit tests are inline `#[cfg(test)] mod tests` blocks at the bottom of the file they
cover; `crates/<crate>/tests/` holds the integration binaries, which see only the crate's public
API. Test names are sentences — `a_blank_name_is_refused_with_its_field`, not `test_name_2`.

## Pull requests

Branch off `main`, keep one subject per pull request, and make sure the checks above pass.

**Label your issues.** Release notes are generated from merged pull requests, and a pull
request inherits the labels of the issue it closes (`Closes #42`) — GitHub propagates
nothing on its own. See [docs/releasing.md](docs/releasing.md) for how an entry gets
filed. Nothing is ever dropped for want of a label.

Found something broken or surprising? Open an issue with what you did, what you expected and
what happened. A version number and an OS help more than they look like they would.

## Editor setup

[VS Code](https://code.visualstudio.com/) with
[rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer), or
JetBrains RustRover. Nothing in the repository depends on either.
