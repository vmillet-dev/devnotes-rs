use egui::accesskit::Node;

use super::App;

/// The manager of the library's tags.
pub struct Tags<'a>(pub(super) &'a mut App);

impl Tags<'_> {
    /// Ticks a tag of the list, its name filled in the field.
    pub fn tick(&mut self, tag: &str) {
        let row = format!("#{tag}");
        self.0
            .click_where("tag-item", "the tag in the list", |item| item.label() == Some(row.as_str()));
        self.0.expect("its name fills the field", |tree| {
            tree.find("tag-target").and_then(Node::value) == Some(tag)
        });
    }

    /// Types another name over the ticked tag's, and asks for it: what it would touch is said.
    pub fn ask_rename(&mut self, name: &str) {
        self.0.replace("tag-target", "the tag's new name", name);
        self.0.click("tag-apply", "« Rename »");
        self.expect_asked();
    }

    /// Asks to delete the ticked tag: what it would touch is said.
    pub fn ask_delete(&mut self) {
        self.0.click("tag-delete", "« Delete »");
        self.expect_asked();
    }

    /// Goes through with what was asked.
    pub fn confirm(&mut self) {
        self.0.click("tag-confirm-apply", "the button that goes through with it");
        self.0.expect("it is done", |tree| !tree.has("tag-confirm-apply"));
    }

    /// Gives up what was asked.
    pub fn give_up(&mut self) {
        self.0.click("tag-confirm-cancel", "« Cancel »");
        self.0
            .expect("nothing is asked any more", |tree| !tree.has("tag-confirm-apply"));
    }

    /// Closes the manager.
    pub fn close(&mut self) {
        self.0.click("tag-manager-close", "the manager's cross");
        self.0.expect("the manager closes", |tree| !tree.has("tag-manager-close"));
    }

    /// What was asked says how many notes it would touch.
    pub fn expect_touching(&mut self, notes: usize, says: &str) {
        let notes = notes.to_string();
        self.0
            .expect(says, |tree| tree.text("tag-confirm-text").is_some_and(|said| said.contains(&notes)));
    }

    /// The list holds this tag.
    pub fn expect_listed(&mut self, tag: &str, says: &str) {
        let row = format!("#{tag}");
        self.0.expect(says, |tree| tree.texts("tag-item").contains(&row));
    }

    /// The list does not hold this tag.
    pub fn expect_gone(&mut self, tag: &str, says: &str) {
        let row = format!("#{tag}");
        self.0
            .expect(says, |tree| tree.has("tag-manager-close") && !tree.texts("tag-item").contains(&row));
    }

    fn expect_asked(&mut self) {
        self.0
            .expect("what it would touch is said", |tree| tree.has("tag-confirm-text"));
    }
}
