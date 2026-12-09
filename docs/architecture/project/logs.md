# Logs

What the application writes about itself, where, at which level, and what a line may say (D35). [Home](../README.md)

**In short**

- One log, two outputs: the terminal, for whoever launched it, and a file that keeps
  warnings and errors, each after the lines that led to it in a release.
- Every action of the person is a line at `info`; every call to the core a line at `debug`; every
  write of the core a line at `info`, with the ids it touched.
- A line says names, codes, ids and durations; what was typed only through `Sensitive`, whole in
  a debug build's terminal, its length everywhere else.
- `DEVNOTES_LOG` changes the levels for one run.

## The three outputs

`crates/app/src/logging.rs` starts the log before the window (→ "The binary, its profile and its
window"): one `flexi_logger`, a terminal and a file, each at its own level.

| Build             | Terminal                | File (`<slug>.log`)      |
| ----------------- | ----------------------- | ------------------------ |
| debug             | our crates from `debug` | `warn` and `error` alone |
| release           | our crates from `info`  | `warn` and `error`       |
| the `e2e` flavour | `error` alone           | our crates from `debug`  |

Our crates are the workspace's: the binary's own (`CARGO_CRATE_NAME`), `ui`, `engine`, `platform`, `text`,
`richtext`, `drawing` and `i18n`. Every other crate stays at `warn` in every build: its `debug`
may hold a path or a URL, and its `info` is not ours to read. Two dependencies log an error they
also return (`cargo_packager_updater`, `eframe::native::run`), which our own line already says:
their targets are off, never a whole level.

**The file is what a person sends us**: warnings and errors, each after the lines that led to it
(→ "The lines before a warning"), three files of 5 MB at most, under the profile's `logs/`. **A release's terminal** is whoever launched it from a shell (Linux,
macOS); a Windows release has none. The packages' launch check (`.github/scripts/close-and-quit.sh`)
lets its `INFO` and `WARN` lines through and stops at an `ERROR` or a line that is not the log's.
**The e2e flavour's terminal is a file too**, the driver's,
kept with the log beside a failed journey (`target/e2e/scenarios/<journey>/`): it stays to errors,
so that the first journey's « nothing in the terminal » holds and the console of a run says
nothing, and its log holds every level our crates write, for a failure to show what led to it.

Each line, on both outputs: local time to the millisecond, level, thread, target, message.

```text
2026-12-04 10:12:03.412 WARN  [main] ui::services::errors: errors.noteGone: NoteNotFound: …
```

## What a line may say

Names, codes, ids and durations; never a passphrase or a key (D18), and what a person typed or
wrote only through `engine::sensitive::Sensitive`. An error goes through `AppError::for_log`: its code, and its detail only where nothing typed
is in it. A panic is logged by its place and its thread, never its message. ⚠️ Never `{:?}` of a
value that carries content: a derived `Debug` prints the payload, a checklist's items or a request's
URL.

**`Sensitive`** is the one way into a line for a title, a body, a name, a URL: whole in a debug
build's terminal, `‹27 chars›` everywhere else. The binary of a debug build turns it on, once,
after the log starts (`logging::reveal_in_development`); a release, the e2e flavour and every test
leave it off. A debug build's file keeps no line before a warning, so what it shows stays in the
terminal; a release's journal, where a Linux desktop keeps its terminal, sees the length alone.
⚠️ Never in a `warn` or an `error`: those reach the file of every build. It has no `Debug`.

**The rule's guard** is `state::logged_tests` (`crates/ui`): a session applies the actions a person
sends — a library and its phrase, a space, a folder, four kinds of note, a field's value, an
attachment, a search, a move, a tag, the trash, an undo, a request with its header, body, variable,
script and environment, a tool, another library and back — each with a sentinel in what is typed,
hears every line of our crates at `trace`, and fails on the line that holds one. A new action, a
new call or a new line passes through it; what is typed somewhere it does not reach is worth a
step there.

## What the person did

Each action of the person — a click, a key, a menu, the palette, the tray, a second launch — is
logged once, at `info`, as it is applied: its number in the session, its name, then what the
name leaves out.

```text
2026-12-04 10:12:05.031 INFO  [main] ui::action: #412 Notes::Editor::Save · note 3f2a91c0-… (snippet): content
2026-12-04 10:12:06.402 INFO  [main] ui::action: #413 Notes::Canvas::Trash · card 3f2a91c0-…, armed: a second press deletes
```

`AppState::act` numbers it (`Backend::as_action`, which a call to the core can read), logs it,
then applies it: the frame's loop, the tray and a second launch call it, never `apply`, which one
action may call again for another. The name is `Action::name`, the variants alone, read by
`strum::IntoStaticStr`: the area, the variant, and, for a variant that carries what is asked of a
part of the area, that part's own (`Http::Runner::Start`, `Notes::Editor::Fields::Keep`). A new
action is logged without a line for it, and never its payload.

`Action::context` adds, after ` · `, what an action acts on that its name does not say, read from
the state before it applies: the note an editor action is about, its id (`a new note` while a
draft) and kind, and for a save the parts it will write — those that differ from the note as read,
or `nothing to write`; the card a key of the canvas acts on, and whether the trash key armed it or
deleted it; how many notes a batch acts on; the note opened, the kind created. Ids, kinds and the
names of parts only: what was written in them is the core's line to say, under the same number.
An action that names its subject already, or whose call the core logs, adds nothing.

What is sent at each key typed, or by the screen as it shows a card — a search, a request's draft,
a drawing's picture —, is at `trace`, by the list `FREQUENT` beside `name`, so that the terminal
reads as what the person did; `ui::action=trace` in `DEVNOTES_LOG` shows it. In a session's log, what
follows `#412` was done by that action or after it, and its number goes up by one each time.

## What the core was asked

Each call of the interface to the core is logged once, at `debug`, as it answers, under
`ui::backend`: its queue, the action that queued it, the `ui::api` function that asked, how long it
ran, and its outcome.

```text
2026-12-04 10:12:05.033 DEBUG [db] ui::backend: db #412 notes::get 2 ms ok
2026-12-04 10:12:05.348 DEBUG [network] ui::backend: spawn #415 http::send 312 ms HttpTimeout
2026-12-04 10:12:06.001 DEBUG [db] ui::backend: db - notes::query 4 ms ok
```

`Backend::as_action` holds the number of the action being applied while `AppState::act` applies it:
a call queued then says `#412`, one queued outside an action (an answer adopted, a frame's own read)
says `-`. The name is the job's type, trimmed of `ui::api::` and of its closures; a call made
outside `ui::api` keeps its whole path. The duration is the job's own, without the wait in its
queue. The outcome is `ok` or the error's code alone: its detail may hold what was typed, and a
service function that fails says nothing more. A session thus reads as an action, then its calls.

No call is a warning for its duration alone: a large library makes the slowest ones slow on every
call, and a list of exceptions would be one more thing to keep.

## What the core wrote

Each service function that writes notes, tags, fields, attachments, folders, spaces, requests or
environments logs one line at `info` once it has written, under its module (`engine::notes`,
`engine::folders`, `engine::spaces`, `engine::attachments`, `engine::http`): what it did, the ids it touched, whole, the kind of the
note, and the parts it changed, with what was written in them through `Sensitive`. It comes on the
db thread before its call's line, so an action reads as itself, what the core wrote, then the call.
A line written while a `db` or `compute` job runs carries, after its target, the number of the
action that queued the job (`ui::current_action`, set by the backend around the job): `grep '#8 '`
finds the action, its calls and what the core wrote for it, even when two actions write in a row.
A send runs on tokio, whose tasks move between threads, so its line has no number; its call's has.

```text
2026-12-04 10:12:05.031 INFO  [main] ui::action: #8 Notes::Editor::Save
2026-12-04 10:12:05.032 INFO  [db] engine::notes: #8 updated 3f2a91c0-… (note): content « sudo systemctl restart api »
2026-12-04 10:12:05.033 DEBUG [db] ui::backend: db #8 notes::update 1 ms ok
```

In a release the same line reads `content ‹26 chars›`. A send says the request's id (`a draft`
before it is saved), its method, its URL as it was typed, and its status, duration and size, or
its error's code; its headers and body are not said, nor what its variables resolved to. A
request's document saved is said by its URL and its counts; an environment's variables by name
and value through `Sensitive`.

```text
2026-12-04 10:12:05.348 INFO  [network] engine::http: sent 1d07c2aa-… GET ‹31 chars›: 200 in 312 ms, 1840 bytes
```
 A patch names the parts it sets and no
other; a drawing's body is its scene, said by its size alone. A batch names ten ids, then counts
the rest (`engine::logged::listed`). A read writes no line of its own: its call's says enough. A
write that fails writes none either: the call's line says its code.

## The lines before a warning

A warning alone says what failed, not what led to it, and a release's terminal is seen by no one.
`Kept`, the file's writer in `logging.rs`, keeps the last 200 lines below what the file keeps, of
our crates alone (a dependency's `debug` may hold a path or a URL): the lines the terminal shows
under the levels in force, in a release. A debug build keeps none, its terminal showing what a
person wrote (→ "What a line may say"). A warning or an error writes them into the file first,
then itself, and empties them:

```text
— the 3 lines before —
2026-12-04 10:12:04.207 INFO  [main] ui::action: #411 Notes::Duplicate
2026-12-04 10:12:04.209 INFO  [db] engine::notes: duplicated 3f2a91c0-… into 9b1c44e2-… (note): title ‹22 chars›
2026-12-04 10:12:05.031 INFO  [main] ui::action: #412 Notes::OpenNote
2026-12-04 10:12:05.040 WARN  [main] ui::services::errors: errors.noteGone: NoteNotFound: …
```

A second warning brings only what came after the first. A panic is an error line too: the hook
logs its place after the lines before it, then flushes (D18). The lines are formatted as they come,
time and thread included, and the file's writer writes them as they are. They say what a line may
say, so changing or closing a library leaves them; the e2e flavour, whose file keeps every level,
keeps none.

## Changing the levels for one run

`DEVNOTES_LOG`, in `flexi_logger`'s syntax, replaces the levels for one run, in any build:

```bash
DEVNOTES_LOG=engine=trace,ui::backend=debug cargo run -p app -- --profile ../devnotes-profile
```

What it names is all that logs: the floor of the other crates goes with it, unless it says one
(`warn,engine=trace`). An unreadable value is ignored, and one warning says so. The first `debug`
line of a run says the levels it logs at.
