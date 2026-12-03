use super::{App, Modifiers, Shortcut};

/// The cards ticked together, and the bar that acts on them.
pub struct Selection<'a>(pub(super) &'a mut App);

impl Selection<'_> {
    /// Ticks or unticks a card by its box.
    pub fn tick(&mut self, title: &str) {
        self.0.notes().click_box(title);
    }

    /// Ticks a card by a click with Ctrl held.
    pub fn ctrl_click(&mut self, title: &str) {
        self.0.notes().click_holding(Modifiers::COMMAND, title);
    }

    /// Ticks the cards from the last one ticked to this one, by a click with Shift held.
    pub fn shift_click(&mut self, title: &str) {
        self.0.notes().click_holding(Modifiers::SHIFT, title);
    }

    /// Moves the notes to a space or a folder, by the end of the place's name.
    pub fn move_to(&mut self, place: &str) {
        self.0.click("selection-move", "« Move to… »");
        let inside = format!(" › {place}");
        self.0.click_where("selection-move-place", "the place to move to", |entry| {
            entry.label().is_some_and(|name| name == place || name.ends_with(&inside))
        });
    }

    /// Takes the notes out of every folder: the first place of the menu.
    pub fn take_out_of_folders(&mut self) {
        self.0.click("selection-move", "« Move to… »");
        self.0.click("selection-move-place", "« No folder »");
    }

    /// Adds a tag to the notes.
    pub fn add_tag(&mut self, tag: &str) {
        self.0.fill("selection-tag", "the field of a tag to add", tag);
        self.0.press(Shortcut::Enter);
    }

    /// Gives the notes the urgent priority, from the menu of what is left.
    pub fn make_urgent(&mut self) {
        self.0.click("selection-more", "the selection's « ⋯ »");
        self.0.click("selection-more-priority", "« Priority »");
        self.0.click("selection-more-priority-4", "« Urgent »");
    }

    /// Puts the notes on the clipboard as Markdown.
    pub fn copy_as_markdown(&mut self) {
        self.0.click("selection-more", "the selection's « ⋯ »");
        self.0.click("selection-more-copy", "« Copy as Markdown »");
    }

    /// Sends the notes to the trash: the second click does it.
    pub fn delete(&mut self) {
        self.0.click("selection-delete", "the selection's « Delete »");
        self.0.click("selection-delete", "« Delete » again");
    }

    /// Lets the cards go, by the bar's cross.
    pub fn clear(&mut self) {
        self.0.click("selection-clear", "the selection's cross");
        self.expect_none("the selection is let go");
    }

    /// As many cards are ticked, and counted.
    pub fn expect(&mut self, count: usize, says: &str) {
        let count = count.to_string();
        self.0
            .expect(says, |tree| tree.text("selection-count").is_some_and(|said| said.contains(&count)));
    }

    /// No card is ticked.
    pub fn expect_none(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("selection-count"));
    }
}
