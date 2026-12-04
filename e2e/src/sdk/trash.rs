use super::{App, Shortcut};

/// The trash's panel.
pub struct Trash<'a>(pub(super) &'a mut App);

impl Trash<'_> {
    /// Opens the trash from the notes' header.
    pub fn open(&mut self) {
        self.0.click("trash-open", "the trash's button");
        self.0.expect("the trash opens", |tree| tree.has("trash-close"));
    }

    /// Closes the panel.
    pub fn close(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0.expect("the trash closes", |tree| !tree.has("trash-close"));
    }

    /// Restores a note, by its title.
    pub fn restore(&mut self, title: &str) {
        let row = self.row(title);
        self.0.click_nth("trash-restore", row, "the note's « Restore »");
    }

    /// Deletes a note for good, by its title: the second click does it.
    pub fn purge(&mut self, title: &str) {
        let row = self.row(title);
        self.0.arm_nth("trash-purge", row, "the note's « Delete for good »");
        self.0.expect("the first click deletes nothing", |tree| {
            tree.texts("trash-row-title").iter().any(|held| held == title)
        });
        self.0.click_nth("trash-purge", row, "the note's « Delete for good », again");
    }

    /// Empties the trash, once it has said what it erases.
    pub fn empty(&mut self) {
        self.0.click("trash-empty", "« Empty the trash »");
        self.0
            .expect("the trash says what it erases", |tree| tree.has("trash-empty-warning"));
        self.0.click("trash-empty-confirm", "« Empty »");
    }

    /// The trash holds these notes, in any order.
    pub fn expect(&mut self, titles: &[&str], says: &str) {
        self.0.expect(says, |tree| {
            let mut held = tree.texts("trash-row-title");
            let mut wanted = titles.to_vec();
            held.sort();
            wanted.sort_unstable();
            held == wanted && (!titles.is_empty() || tree.has("trash-empty-state"))
        });
    }

    fn row(&mut self, title: &str) -> usize {
        self.0.seen(&format!("« {title} » is in the trash"), |tree| {
            tree.texts("trash-row-title").iter().position(|row| row == title)
        })
    }
}
