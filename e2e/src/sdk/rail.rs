use egui::accesskit::{Node, Rect};

use super::{App, Shortcut};
use crate::driver::{Tree, is_on, middle, said};

/// The rail of the notes: its spaces and their folders.
pub struct Rail<'a>(pub(super) &'a mut App);

impl Rail<'_> {
    /// A space of its own, shown once made: it is empty.
    pub fn new_space(&mut self, name: &str) {
        self.0.click("space-create-open", "the button of a new space");
        self.0.fill("space-create-input", "the new space's name", name);
        self.0.press(Shortcut::Enter);
        self.0
            .expect("the new space is shown, empty", |tree| !tree.has("note-card") && is_shown(tree, name));
    }

    /// *All spaces*.
    pub fn show_all_spaces(&mut self) {
        self.0.click("space-option-all", "« All spaces »");
        self.0.expect("every space is shown", |tree| tree.is_on("space-option-all"));
    }

    /// Shows one space.
    pub fn show_space(&mut self, name: &str) {
        self.0
            .click_where("space-option", "the space in the rail", |row| said(row) == name);
        self.0.expect("the space is shown", |tree| is_shown(tree, name));
    }

    /// Renames a space, in its panel.
    pub fn rename_space(&mut self, name: &str, into: &str) {
        self.open_space_panel(name);
        self.0.replace("space-rename-input", "the space's name", into);
        self.0.press(Shortcut::Enter);
        self.0.expect("the space wears its new name", |tree| {
            let names = tree.texts("space-option");
            names.iter().any(|row| row == into) && !names.iter().any(|row| row == name)
        });
    }

    /// Pins a space, in its panel, which is then put away.
    pub fn pin_space(&mut self, name: &str) {
        self.open_space_panel(name);
        self.0.click("space-pin", "« Pin »");
        self.close_space_panel(name);
    }

    /// Opens the panel of a space, where it would be deleted.
    pub fn open_space_panel(&mut self, name: &str) {
        self.0
            .click_where("space-edit", "the space's « ⋯ »", |row| said(row).contains(name));
    }

    /// Puts the panel of a space away, by what opened it.
    pub fn close_space_panel(&mut self, name: &str) {
        self.open_space_panel(name);
        self.0.expect("the panel closes", |tree| !tree.has("space-rename-input"));
    }

    /// Deletes the space whose panel is open, its notes moved where the panel says.
    pub fn delete_space(&mut self) {
        self.0.click("space-delete", "« Delete »");
        self.0.click("space-delete", "« Delete », again");
    }

    /// A folder in the space shown.
    pub fn new_folder(&mut self, name: &str) {
        self.ask_folder(name);
        self.0
            .expect("the folder is listed", |tree| tree.texts("folder-option").iter().any(|row| row == name));
    }

    /// Asks for a folder, whatever is answered.
    pub fn ask_folder(&mut self, name: &str) {
        self.0.click("folder-create-open", "the button of a new folder");
        self.0.fill("folder-create-input", "the new folder's name", name);
        self.0.press(Shortcut::Enter);
    }

    /// A folder inside another, from its panel.
    pub fn new_sub_folder(&mut self, parent: &str, name: &str) {
        self.open_folder_panel(parent);
        self.0.click("folder-subfolder-open", "« New sub-folder »");
        self.0.fill("folder-subfolder-input", "the sub-folder's name", name);
        self.0.press(Shortcut::Enter);
        self.expect_inside(name, parent, "the sub-folder is drawn inside its folder");
    }

    /// Renames a folder, in its panel.
    pub fn rename_folder(&mut self, name: &str, into: &str) {
        self.open_folder_panel(name);
        self.0.replace("folder-rename-input", "the folder's name", into);
        self.0.press(Shortcut::Enter);
        self.0.expect("the folder wears its new name", |tree| {
            tree.texts("folder-option").iter().any(|row| row == into)
        });
    }

    /// Gives a folder the last colour of its panel.
    pub fn recolour_folder(&mut self, name: &str) {
        self.open_folder_panel(name);
        let last = self
            .0
            .seen("the colours are in the panel", |tree| tree.count("folder-colour").checked_sub(1));
        self.0.click_nth("folder-colour", last, "a colour");
        self.0.expect("the colour is the folder's", |tree| {
            tree.all("folder-colour").last().is_some_and(|colour| is_on(colour))
        });
        self.open_folder_panel(name);
        self.0.expect("the panel closes", |tree| !tree.has("folder-rename-input"));
    }

    /// Opens the panel of a folder.
    pub fn open_folder_panel(&mut self, name: &str) {
        self.0
            .click_where("folder-edit", "the folder's « ⋯ »", |row| said(row).contains(name));
    }

    /// Deletes a folder, its notes handed to its parent.
    pub fn delete_folder(&mut self, name: &str) {
        self.open_folder_panel(name);
        self.delete_folder_open();
        self.expect_no_folder(name, "the folder is gone");
    }

    /// Deletes a folder with the notes it holds.
    pub fn delete_folder_with_its_notes(&mut self, name: &str) {
        self.open_folder_panel(name);
        self.0.click("folder-delete-held", "what becomes of its notes");
        self.0.click("folder-delete-held-1", "« Delete them too »");
        self.delete_folder_open();
        self.expect_no_folder(name, "the folder is gone");
    }

    /// The panel's *Delete*, twice.
    fn delete_folder_open(&mut self) {
        self.0.click("folder-delete", "« Delete »");
        self.0.click("folder-delete", "« Delete », again");
    }

    /// Opens a folder.
    pub fn open_folder(&mut self, name: &str) {
        self.0
            .click_where("folder-option", "the folder in the rail", |row| said(row) == name);
        self.expect_folder_open(name, "the folder is open");
    }

    /// Drags a folder onto another.
    pub fn drag_folder_onto(&mut self, name: &str, onto: &str) {
        let (from, to) = (self.folder_row(name), self.folder_row(onto));
        self.0.drag(middle(from), middle(to));
    }

    /// Drags a folder onto a space.
    pub fn drag_folder_onto_space(&mut self, name: &str, space: &str) {
        let from = self.folder_row(name);
        let to = self.0.place("the space in the rail", |tree| row(tree, "space-option", space));
        self.0.drag(middle(from), middle(to));
        self.0.expect("the folder is listed under the space", |tree| {
            space_of(tree, name) == Some(space.to_owned())
        });
    }

    /// Takes the keyboard to a folder and moves it out of the one it is in, Alt+←.
    pub fn move_folder_out(&mut self, name: &str) {
        self.0.tab_to("folder-option", name, "the folder in the rail");
        self.0.press(Shortcut::MoveOut);
    }

    /// The one other space than `name`, whatever the machine's language calls it.
    pub fn other_space(&mut self, name: &str) -> String {
        self.0.seen("another space is listed", |tree| {
            tree.texts("space-option").into_iter().find(|space| space != name)
        })
    }

    /// The first space of the rail.
    pub fn expect_first_space(&mut self, name: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.texts("space-option").first().is_some_and(|first| first == name));
    }

    /// This space is the one shown.
    pub fn expect_space_shown(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| is_shown(tree, name));
    }

    /// No space goes by this name.
    pub fn expect_no_space(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("space-option") && !tree.texts("space-option").iter().any(|row| row == name)
        });
    }

    /// One space goes by this name.
    pub fn expect_one_space(&mut self, name: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.texts("space-option").iter().filter(|row| *row == name).count() == 1);
    }

    /// As many spaces are listed.
    pub fn expect_spaces(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("space-option") == count);
    }

    /// The space whose panel is open cannot be deleted: it is the last one.
    pub fn expect_no_deletion(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("space-delete-blocked") && !tree.has("space-delete"));
    }

    /// The panel says where the space's notes would go.
    pub fn expect_notes_destination(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("space-delete-consequence") && tree.has("space-delete-held"));
    }

    /// A folder is drawn inside another.
    pub fn expect_inside(&mut self, name: &str, parent: &str, says: &str) {
        self.0.expect(says, |tree| {
            let place = |folder| row(tree, "folder-option", folder);
            place(name)
                .zip(place(parent))
                .is_some_and(|(inner, outer)| inner.x0 > outer.x0 && inner.y0 > outer.y0)
        });
    }

    /// Two folders are drawn side by side, neither inside the other.
    pub fn expect_beside(&mut self, name: &str, other: &str, says: &str) {
        self.0.expect(says, |tree| {
            let left = |folder| row(tree, "folder-option", folder).map(|place| place.x0);
            left(name).zip(left(other)).is_some_and(|(a, b)| (a - b).abs() < 1.0)
        });
    }

    /// No folder goes by this name.
    pub fn expect_no_folder(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("space-option") && !tree.texts("folder-option").iter().any(|row| row == name)
        });
    }

    /// A banner says why the folder was not made; it is then dismissed, and the field put away.
    pub fn expect_folder_refused(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("error-banner"));
        self.0.click("error-dismiss", "the banner's cross");
        self.0.press(Shortcut::Escape);
        self.0.expect("the banner goes", |tree| !tree.has("error-banner"));
    }

    /// As many folders go by this name.
    pub fn expect_folders_named(&mut self, name: &str, count: usize, says: &str) {
        self.0.expect(says, |tree| {
            tree.texts("folder-option").iter().filter(|row| *row == name).count() == count
        });
    }

    /// A folder is open, named by the breadcrumb.
    pub fn expect_folder_open(&mut self, name: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("folder-breadcrumb-name").as_deref() == Some(name));
    }

    /// No folder is open.
    pub fn expect_no_folder_open(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("area-notes") && !tree.has("folder-breadcrumb-name"));
    }

    fn folder_row(&mut self, name: &str) -> Rect {
        self.0.place("the folder in the rail", |tree| row(tree, "folder-option", name))
    }
}

fn row(tree: &Tree, id: &str, name: &str) -> Option<Rect> {
    tree.all(id).into_iter().find(|row| said(row) == name).and_then(Node::bounds)
}

/// The space a folder is listed under: the last row of a space above its own.
fn space_of(tree: &Tree, folder: &str) -> Option<String> {
    let folder = row(tree, "folder-option", folder)?;
    let above = |space: &&Node| space.bounds().is_some_and(|bounds| bounds.y0 < folder.y0);
    tree.all("space-option").into_iter().rfind(above).map(said)
}

fn is_shown(tree: &Tree, space: &str) -> bool {
    tree.all("space-option").into_iter().any(|row| said(row) == space && is_on(row))
}
