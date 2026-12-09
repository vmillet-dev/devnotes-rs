//! What the window shows, read as a person reads it: what a journey checks, with `App::expect` and
//! `App::expect_eq`. Each area adds its reads to `Screen` in its own file — `cards()` in
//! `notes.rs`, `zones()` in `board.rs`… — as plain values: never an id or a place on the window.

use std::fmt::Debug;
use std::time::Instant;

use super::App;
use crate::current_step;
use crate::driver::{PATIENCE, Tree};

/// The window at one frame.
pub struct Screen(pub(super) Tree);

impl Screen {
    /// Whether anything on the screen says these words, whatever says them.
    pub fn mentions(&self, words: &str) -> bool {
        self.0.mentions(words)
    }

    /// What the control that has the keyboard says; empty when none has it.
    pub fn keyboard(&self) -> String {
        self.0.focused_says()
    }

    /// The toasts, top to bottom: what the operations just done reported.
    pub fn toasts(&self) -> Vec<String> {
        self.0.texts("status-toast")
    }

    /// Whether a banner says something went wrong.
    pub fn banner(&self) -> bool {
        self.0.has("error-banner")
    }
}

impl App {
    /// Reads the screen until `holds` is true of it: answers arrive from the core frames later.
    pub fn expect(&mut self, holds: impl Fn(&Screen) -> bool, says: &str) {
        let until = Instant::now() + PATIENCE;
        loop {
            let screen = Screen(self.tree());
            if holds(&screen) {
                return;
            }
            assert!(
                Instant::now() < until,
                "« {} »: {says} — still not so after {PATIENCE:?}; the keyboard is {}",
                current_step(),
                screen.0.keyboard()
            );
        }
    }

    /// Reads the screen until `read` gives `wanted`. A failure says what was read last.
    pub fn expect_eq<T, W>(&mut self, read: impl Fn(&Screen) -> T, wanted: W, says: &str)
    where
        T: PartialEq<W> + Debug,
        W: Debug,
    {
        let until = Instant::now() + PATIENCE;
        loop {
            let screen = Screen(self.tree());
            let now = read(&screen);
            if now == wanted {
                return;
            }
            assert!(
                Instant::now() < until,
                "« {} »: {says} — wanted {wanted:?}, still {now:?} after {PATIENCE:?}; the keyboard is {}",
                current_step(),
                screen.0.keyboard()
            );
        }
    }

    /// What the screen shows once egui has nothing left to draw: a value a later step compares.
    pub fn read<T>(&mut self, read: impl Fn(&Screen) -> T) -> T {
        self.driver.settle();
        read(&Screen(self.tree()))
    }

    /// True once egui has nothing left to draw: for what must not happen.
    pub fn expect_still(&mut self, holds: impl Fn(&Screen) -> bool, says: &str) {
        let held = self.read(holds);
        assert!(held, "« {} »: {says}", current_step());
    }
}

/// The figure a chip writes, « 2 fields » or « 2 »: 0 when it writes none.
pub(super) fn figure(chip: &str) -> usize {
    let digits: String = chip
        .chars()
        .skip_while(|it| !it.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or_default()
}
