use egui::accesskit::Node;

use super::App;
use crate::driver::{Tree, middle};

/// The window itself: its title bar and what the system does with it.
pub struct Window<'a>(pub(super) &'a mut App);

/// An area of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Notes,
    Tools,
    Http,
}

impl Window<'_> {
    /// Goes to an area by the switch of the areas.
    pub fn go_to(&mut self, area: Area) {
        match area {
            Area::Notes => self.0.click("area-option-notes", "« Notes » among the areas"),
            Area::Tools => self.0.click("area-option-tools", "« Tools » among the areas"),
            Area::Http => self.0.click("area-option-http", "« HTTP » among the areas"),
        }
    }

    /// Makes the window wide enough for a note beside its cards, or over them with its details.
    pub fn widen(&mut self) {
        self.0.driver.resize(1_440, 900);
    }

    /// Switches between dark and light from the title bar.
    pub fn switch_theme(&mut self) {
        self.0.click("theme-toggle", "the theme's button");
    }

    /// Maximises the window, or restores it, by its control.
    pub fn maximize_or_restore(&mut self) {
        self.0.click("window-maximize", "the window's « Maximise »");
    }

    /// Double-clicks the empty part of the title bar.
    pub fn double_click_title_bar(&mut self) {
        let toggle = self
            .0
            .place("the theme's button", |tree| tree.find("theme-toggle").and_then(Node::bounds));
        self.0.double_click(middle(toggle) - egui::vec2(100.0, 0.0));
    }

    /// Minimises the window by its control, then starts DevNotes again, which brings it back.
    pub fn minimize_and_come_back(&mut self) {
        let before = self.put_away();
        self.0.click("window-minimize", "the window's « Minimise »");
        self.0.launch_again();
        self.expect_back_after(before, "the window went out of sight and is back");
    }

    /// Closes the window by its control, DevNotes ending with it, then starts it again.
    pub fn close_and_start_again(&mut self) {
        self.0.click("window-close", "the window's « Close »");
        self.0.ended();
        self.0.start_again();
    }

    /// The word the title bar has for the theme it would switch to, which says the theme on.
    pub fn theme_offered(&mut self) -> String {
        self.0.tree().text("theme-toggle").unwrap_or_default()
    }

    /// The window wears another theme than the one that offered `word`.
    pub fn expect_theme_changed(&mut self, word: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("theme-toggle").is_some_and(|now| now != word));
    }

    /// The window wears the theme that offers `word`.
    pub fn expect_theme(&mut self, word: &str, says: &str) {
        self.0.expect(says, |tree| tree.text("theme-toggle").as_deref() == Some(word));
    }

    /// The name of the window's control that maximises, which is another once it would restore.
    pub fn maximize_offered(&mut self) -> String {
        self.0
            .expect("the window's controls are drawn", |tree| tree.has("window-maximize"));
        self.0.tree().text("window-maximize").unwrap_or_default()
    }

    /// The window is maximised: its control no longer offers `word`.
    pub fn expect_maximized(&mut self, word: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("window-maximize").is_some_and(|now| now != word));
    }

    /// The window is restored: its control offers `word` again.
    pub fn expect_restored(&mut self, word: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("window-maximize").as_deref() == Some(word));
    }

    /// The window has no control of DevNotes' own: the system draws its three buttons.
    pub fn expect_system_buttons(&mut self, says: &str) {
        self.0
            .expect(says, |tree| !tree.has("window-maximize") && !tree.has("window-close"));
    }

    /// This area is on the screen.
    pub fn expect_area(&mut self, area: Area, says: &str) {
        let id = match area {
            Area::Notes => "area-notes",
            Area::Tools => "area-tools",
            Area::Http => "area-http",
        };
        self.0.expect(says, |tree| tree.has(id));
    }

    /// The side rail is put away: the areas' switch stands in the title bar.
    pub fn expect_rail_away(&mut self, says: &str) {
        self.0.expect(says, switch_in_the_bar);
    }

    /// The side rail is there, the areas' switch in it.
    pub fn expect_rail(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("area-option-notes") && !switch_in_the_bar(tree));
    }

    /// The window speaks the language that names the « File » menu so.
    pub fn expect_file_menu(&mut self, word: &str, says: &str) {
        self.0.expect(says, |tree| tree.text("file-menu").as_deref() == Some(word));
    }

    /// How many times the window went out of sight.
    fn put_away(&mut self) -> u32 {
        let count = self.0.tree().text("window-put-away").and_then(|count| count.parse().ok());
        count.expect("the e2e flavour counts the window put away")
    }

    fn expect_back_after(&mut self, before: u32, says: &str) {
        let once_more = (before + 1).to_string();
        self.0.expect(says, |tree| {
            tree.has("window-shown") && tree.text("window-put-away").as_deref() == Some(once_more.as_str())
        });
    }
}

/// The areas' switch beside the theme's button, above the notes' header.
fn switch_in_the_bar(tree: &Tree) -> bool {
    let top = |id| tree.find(id).and_then(Node::bounds).map(|bounds| bounds.y0);
    top("area-option-notes")
        .zip(top("theme-toggle"))
        .is_some_and(|(switch, bar)| switch < bar + 20.0)
}
