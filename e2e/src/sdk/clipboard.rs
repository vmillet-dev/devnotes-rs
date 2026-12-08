use std::time::Instant;

use platform::clipboard::Clipboard as _;

use super::App;
use crate::current_step;
use crate::driver::PATIENCE;

/// The system's clipboard.
pub struct Clipboard<'a>(pub(super) &'a mut App);

impl Clipboard<'_> {
    /// The clipboard holds this text, line endings aside.
    pub fn expect(&mut self, text: &str, says: &str) {
        self.expect_that(says, |held| held.replace("\r\n", "\n") == text);
    }

    /// The clipboard holds a text that says this, among other things.
    pub fn expect_saying(&mut self, words: &str, says: &str) {
        self.expect_that(says, |held| held.contains(words));
    }

    pub(super) fn expect_that(&mut self, says: &str, holds: impl Fn(&str) -> bool) {
        let until = Instant::now() + PATIENCE;
        loop {
            let held = held();
            if holds(&held) {
                return;
            }
            assert!(
                Instant::now() < until,
                "« {} »: {says} — the clipboard still holds {held:?} after {PATIENCE:?}",
                current_step()
            );
            // A frame between two reads.
            let _ = self.0.tree();
        }
    }
}

pub(super) fn held() -> String {
    platform::clipboard::System.text().unwrap_or_default()
}
