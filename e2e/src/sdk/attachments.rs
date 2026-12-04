use std::sync::Arc;

use egui::accesskit::Node;
use egui::{Color32, ColorImage, Event};

use super::{App, Shortcut};

/// The files attached to the note open.
pub struct Attachments<'a>(pub(super) &'a mut App);

impl Attachments<'_> {
    /// *Attach*, the dialog answering one of the person's files.
    pub fn add(&mut self, file: &str) {
        self.0.files().answer(file);
        self.0.click("attachment-add", "the button that attaches a file");
    }

    /// Opens a file as the desktop would, by its name: a plain copy is written under the profile.
    pub fn open(&mut self, n: usize) {
        self.0.click_nth("attachment-open", n, "the file's name");
    }

    /// Pastes a picture in the note.
    pub fn paste_picture(&mut self) {
        let picture = Arc::new(ColorImage::filled([8, 8], Color32::RED));
        self.0.driver.apply(vec![Event::PasteImage(picture)]);
    }

    /// Looks at the first picture, then grows it over the window.
    pub fn grow(&mut self) {
        self.0.click("attachment-preview", "the picture's eye");
        self.0.click("attachment-zoom", "the picture");
        self.0
            .expect("the picture grows over the window", |tree| tree.has("lightbox-image"));
    }

    /// Takes the grown picture away.
    pub fn shrink(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0.expect("the picture goes, the note stays", |tree| {
            !tree.has("lightbox-image") && tree.has("editor-title")
        });
    }

    /// Saves a file elsewhere, the dialog answering where.
    pub fn save(&mut self, n: usize, file: &str) {
        self.0.files().answer(file);
        self.0.click_nth("attachment-save", n, "the file's « Save »");
    }

    /// Clicks a file's cross: the first time asks, the second removes.
    pub fn remove(&mut self, n: usize) {
        self.0.click_nth("attachment-remove", n, "the file's cross");
    }

    /// As many files are attached.
    pub fn expect(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("attachment-open") == count);
    }

    /// As many files go by this name.
    pub fn expect_named(&mut self, name: &str, count: usize, says: &str) {
        self.0.expect(says, |tree| {
            let files = tree.all("attachment-open");
            files.into_iter().filter(|file| called(file, name)).count() == count
        });
    }

    /// The file asked for is refused: a banner says it, which is then dismissed.
    pub fn expect_refused(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("error-banner"));
        self.0.click("error-dismiss", "the banner's cross");
        self.0.expect("the banner goes", |tree| !tree.has("error-banner"));
    }
}

fn called(file: &Node, name: &str) -> bool {
    file.label().is_some_and(|label| label.contains(name))
}
