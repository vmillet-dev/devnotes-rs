//! The end-to-end suite's SDK: what a person does with the application's window, and what they see
//! on it. A journey (`e2e/tests/`) launches an [`App`], acts through its areas (`app.notes()`,
//! `app.editor()`…) and expects what the screen shows; how an act is carried out on the window
//! stays in here. `CONTRIBUTING.md` says how to run and mend them.
//!
//! The flavour is built apart, so that no other build overwrites it:
//! `cargo build -p app --features e2e --target-dir target/e2e`.

mod driver;
mod sdk;
mod server;

pub use sdk::*;

use std::cell::RefCell;

/// A test value, never anyone's phrase.
pub const PASSPHRASE: &str = "correct horse battery staple";

thread_local! {
    static STEP: RefCell<String> = const { RefCell::new(String::new()) };
}

/// One step of a journey, named after what the person wants or sees: a failure says it. What the
/// step reads it hands back, for a later one to compare.
pub fn step<T>(name: &str, run: impl FnOnce() -> T) -> T {
    eprintln!("▶ {name}");
    STEP.with_borrow_mut(|step| name.clone_into(step));
    let read = run();
    STEP.with_borrow_mut(String::clear);
    read
}

/// The step being walked, as a failure quotes it.
fn current_step() -> String {
    let step = STEP.with_borrow(Clone::clone);
    if step.is_empty() { "outside any step".to_owned() } else { step }
}
