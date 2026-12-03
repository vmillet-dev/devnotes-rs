//! The end-to-end suite's SDK: what a person does with DevNotes' window, and what they see on it.
//! A journey (`e2e/tests/`) launches an [`App`], acts through its areas (`app.notes()`,
//! `app.editor()`…) and expects what the screen shows; how an act is carried out on the window
//! stays in here. `CONTRIBUTING.md` says how to run and mend them.
//!
//! The flavour is built apart, so that no other build overwrites it:
//! `cargo build -p app --features e2e --target-dir target/e2e`.

mod driver;
pub mod old;
mod sdk;
mod server;

pub use sdk::*;

use std::cell::RefCell;

/// A test value, never anyone's phrase.
pub const PASSPHRASE: &str = "correct horse battery staple";

thread_local! {
    static STEP: RefCell<String> = const { RefCell::new(String::new()) };
}

/// One step of a journey, named after what the person wants or sees: a failure says it.
pub fn step(name: &str, run: impl FnOnce()) {
    eprintln!("▶ {name}");
    STEP.with_borrow_mut(|step| name.clone_into(step));
    run();
}

/// The step being walked, as a failure quotes it.
fn current_step() -> String {
    STEP.with_borrow(Clone::clone)
}
