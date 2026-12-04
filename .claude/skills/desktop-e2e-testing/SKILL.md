---
name: desktop-e2e-testing
description: Use when writing, running or debugging an end-to-end journey of the assembled egui app (e2e/, driven through egui_inspection). Not for screen or widget tests (kittest, egui-ui), nor the website.
---

# Desktop e2e

`CONTRIBUTING.md` → "The end-to-end journeys" says how to run, watch, mend and extend them; `docs/architecture.md` → "The journeys, on the assembled window" lists the fourteen and what the driver does. What is worth knowing before touching one:

- Build the flavour first, every time `crates/` changed: `cargo build -p app --features e2e --target-dir target/e2e` (its own target directory: no other build overwrites it). Then `cargo test -p e2e --test NN_name` for one journey, `cargo test -p e2e` for all — what CI runs on each OS. `cargo test --workspace` runs with `--exclude e2e`.
- A journey is `e2e/tests/NN_name.rs`: one `#[test]` of named `step`s, what the person does then what they see. A nominal path goes into the journey it belongs to, as a step; a new file only for a new goal (15 at most). Branches, edge cases and error codes are unit tests'.
- It is written on the SDK (`e2e/src/sdk/`, one file per area) alone: no `author_id`, coordinate or duration. An act it lacks is a method of its area, with a line of doc; an expectation carries the sentence of what the person would see.
- A journey checks with `app.expect(|s| …, says)` or `app.expect_eq(|s| …, wanted, says)` over `Screen`, each area adding its reads there as plain values (`s.cards()`, `s.editor()`, `s.response()`…); a fact `Screen` lacks is a read of its area, a shortcut `expect_…` only for a check written a third time.
- Inside the SDK: `until` (reads the tree until it holds), `click`, `fill`, `fill_nth` and `replace` (wait for the keyboard), `click_until` (a click the screen can lose), `place` (waits for a control to hold still), `reach` and `scroll_to`. Wait on what the act changes, not on what was already there: the last answer, a toast, a row of the same name. `std::thread::sleep` is refused by `e2e/clippy.toml`.
- Controls are addressed by `author_id`, never by a translated text: the language is the machine's (CI runs in English). A journey that must read a word chooses its language first (`prefs().choose_language`). Missing an id? Give the widget one through `widgets::address` / `widgets::interact`.
- The window is 1440 × 900 at most (`window().widen()`), 1280 wide under CI's Xvfb, 1024 × 768 on Windows after a full screen: call `widen()` again after a presentation, and click what is in view.
- What the protocol cannot reach goes through the flavour's doors: a global action is `--action <name>` from a second launch; a file dialog answers the path `files().answer` wrote; updates come from `App::open_before_an_update`'s server; « open with » starts no program, and `disk()` reads what was handed over. A file dropped from the explorer is not injectable: go through *Attach*.
- A failure leaves `failure.png` and the application's log in `target/e2e/scenarios/<journey>/`: read them before changing the step, and decide whether the application or the journey is wrong. CI uploads the same folder per platform.
- Never point a journey at a real profile. The inspection port has no authentication; the flavour never becomes a release.
- Lint: `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
