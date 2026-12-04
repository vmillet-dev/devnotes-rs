use egui::accesskit::{Node, Rect};

use super::{App, Shortcut};
use crate::driver::Tree;

/// The libraries of the profile: *File → Libraries…*.
pub struct Libraries<'a>(pub(super) &'a mut App);

impl Libraries<'_> {
    /// Opens the panel.
    pub fn open(&mut self) {
        self.0.click("file-menu", "the « File » menu");
        self.0.click("file-libraries", "« Libraries… »");
        self.0.expect("the libraries are listed", |tree| tree.has("library-row"));
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.0.click("libraries-close", "the panel's cross");
        self.0.expect("the panel closes", |tree| !tree.has("library-row"));
    }

    /// Makes a library: the gate asks for its phrase.
    pub fn create(&mut self, name: &str) {
        self.0.fill("library-new-name", "the new library's name", name);
        self.0.click("library-create", "« Create »");
        self.0.gate().expect_new_phrase_asked("the gate asks for its phrase");
    }

    /// Renames the open library.
    pub fn rename_the_open_one(&mut self, into: &str) {
        let line = self.0.place("the open library", open_line);
        self.click_on(line, "library-start-rename", "« Rename »");
        self.0.replace("library-rename", "the library's name", into);
        self.0.press(Shortcut::Enter);
        self.0.expect("the library has its new name", |tree| {
            !tree.has("library-rename") && line_of(tree, into).is_some()
        });
    }

    /// Asks to open another library.
    pub fn switch_to(&mut self, name: &str) {
        let line = self.line(name);
        self.click_on(line, "library-switch", "« Switch »");
    }

    /// Asks to delete a library, named before anything goes.
    pub fn ask_deletion(&mut self, name: &str) {
        let line = self.line(name);
        self.click_on(line, "library-delete", "« Delete »");
        self.0.expect("the deletion names the library", |tree| {
            tree.text("library-confirm").is_some_and(|said| said.contains(name))
        });
    }

    /// Answers no to the deletion asked.
    pub fn cancel_deletion(&mut self) {
        self.0.click("library-cancel-delete", "« Cancel »");
        self.0.expect("the question goes", |tree| !tree.has("library-confirm"));
    }

    /// Answers yes to the deletion asked.
    pub fn confirm_deletion(&mut self) {
        let listed = self.0.tree().count("library-row");
        self.0.click("library-confirm-delete", "« Delete »");
        self.0.expect("the library is gone", |tree| {
            tree.count("library-row") + 1 == listed && !tree.has("library-confirm")
        });
    }

    /// As many libraries are listed.
    pub fn expect_listed(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("library-row") == count);
    }

    /// The open library cannot be deleted.
    pub fn expect_open_one_kept(&mut self, says: &str) {
        let line = self.0.place("the open library", open_line);
        self.0
            .expect(says, |tree| !tree.all("library-delete").into_iter().any(|button| on(button, line)));
    }

    fn line(&mut self, name: &str) -> Rect {
        self.0.place("the library in the list", |tree| line_of(tree, name))
    }

    fn click_on(&mut self, line: Rect, id: &str, name: &str) {
        self.0.click_where(id, name, |button| on(button, line));
    }
}

/// Where a library's name stands in the list.
fn line_of(tree: &Tree, name: &str) -> Option<Rect> {
    tree.saying(name).and_then(Node::bounds)
}

fn open_line(tree: &Tree) -> Option<Rect> {
    tree.find("library-open").and_then(Node::bounds)
}

/// Whether a button stands on a line, whose words are less high.
fn on(button: &Node, line: Rect) -> bool {
    let middle = f64::midpoint(line.y0, line.y1);
    button.bounds().is_some_and(|bounds| (bounds.y0..bounds.y1).contains(&middle))
}
