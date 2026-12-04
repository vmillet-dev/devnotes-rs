# Logs

What the application writes about itself, where, at which level, and what a line may say (D35). [Home](README.md)

## The three outputs

`crates/app/src/logging.rs` starts the log before the window (→ "The binary, its profile and its
window"): one `flexi_logger`, a terminal and a file, each at its own level.

| Build              | Terminal                | File (`devnotes.log`)   |
| ------------------ | ----------------------- | ----------------------- |
| debug              | our crates from `debug` | `warn` and `error`      |
| release            | our crates from `info`  | `warn` and `error`      |
| the `e2e` flavour  | `error` alone           | our crates from `debug` |

Our crates are the workspace's: the binary's own (`devnotes`), `ui`, `engine`, `platform`, `text`,
`richtext`, `drawing` and `i18n`. Every other crate stays at `warn` in every build: its `debug`
may hold a path or a URL, and its `info` is not ours to read. Two dependencies log an error they
also return (`cargo_packager_updater`, `eframe::native::run`), which our own line already says:
their targets are off, never a whole level.

**The file is what a person sends us**: warnings and errors alone, three files of 5 MB at most,
under the profile's `logs/`. **A release's terminal** is whoever launched it from a shell (Linux,
macOS); a Windows release has none. **The e2e flavour's terminal is a file too**, the driver's,
kept with the log beside a failed journey (`target/e2e/scenarios/<journey>/`): it stays to errors,
so that the first journey's « nothing in the terminal » holds and the console of a run says
nothing, and its log holds every level our crates write, for a failure to show what led to it.

Each line, on both outputs: local time to the millisecond, level, thread, target, message.

```text
2026-12-04 10:12:03.412 WARN  [main] ui::services::errors: errors.noteGone: NoteNotFound: …
```

## What a line may say

Names, codes, ids and durations; never what a person typed or wrote, a passphrase or a key
(D18). An error goes through `AppError::for_log`: its code, and its detail only where nothing typed
is in it. A panic is logged by its place and its thread, never its message. ⚠️ Never `{:?}` of a
value that carries content: a derived `Debug` prints the payload, a checklist's items or a request's
URL.

## Changing the levels for one run

`DEVNOTES_LOG`, in `flexi_logger`'s syntax, replaces the levels for one run, in any build:

```bash
DEVNOTES_LOG=engine=trace,ui::backend=debug cargo run -p app -- --profile ../devnotes-profile
```

What it names is all that logs: the floor of the other crates goes with it, unless it says one
(`warn,engine=trace`). An unreadable value is ignored, and one warning says so. The first `debug`
line of a run says the levels it logs at.
