use super::App;
use crate::driver::Tree;

/// The notes area: its rail, its header and its cards.
pub struct Notes<'a>(pub(super) &'a mut App);

impl Notes<'_> {
    /// The library holds the first launch's sample notes, and nothing went wrong: one stands
    /// outside every folder.
    pub fn expect_samples(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.count("note-card") == SAMPLES
                && tree.count("note-card-folder") == SAMPLES - 1
                && no_error(tree)
        });
    }
}

const SAMPLES: usize = 6;

fn no_error(tree: &Tree) -> bool {
    !tree.has("error-banner")
}
