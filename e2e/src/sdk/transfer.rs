use super::{App, Screen, Shortcut};

/// What leaves the library and what comes in: the *File* menu's exports and imports, to and from
/// the file answered to the dialog.
pub struct Transfer<'a>(pub(super) &'a mut App);

/// What an export takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Everything,
    /// The space shown.
    Space,
    /// The cards ticked.
    Selection,
}

impl Transfer<'_> {
    /// Asks for an export, whatever comes of it.
    pub fn ask(&mut self, export: Export) {
        self.0.click("file-menu", "the « File » menu");
        match export {
            Export::Everything => self.0.click("file-option-exportAll", "« Export everything… »"),
            Export::Space => self.0.click("file-option-exportSpace", "« Export the space… »"),
            Export::Selection => self.0.click("file-option-exportSelection", "« Export the selection… »"),
        }
    }

    /// Exports in the clear.
    pub fn export(&mut self, export: Export) {
        self.ask(export);
        self.0
            .click("passphrase-prompt-plain", "the button that leaves it in the clear");
        self.expect_prompt_closed();
    }

    /// Exports under a phrase.
    pub fn export_sealed(&mut self, export: Export, phrase: &str) {
        self.ask(export);
        self.0.fill("passphrase-prompt-field", "the file's phrase", phrase);
        self.0.fill("passphrase-prompt-confirmation", "its confirmation", phrase);
        self.0.click("passphrase-prompt-submit", "« Protect »");
        self.expect_prompt_closed();
    }

    /// Gives the export asked up, by Esc on its phrase.
    pub fn give_up(&mut self) {
        self.0
            .until("the export asks for a phrase", |tree| tree.has("passphrase-prompt"));
        self.0.press(Shortcut::Escape);
        self.expect_prompt_closed();
    }

    /// Imports the file.
    pub fn import(&mut self) {
        self.0.click("file-menu", "the « File » menu");
        self.0.click("file-option-import", "« Import… »");
    }

    /// Tries a phrase on the file imported.
    pub fn try_phrase(&mut self, phrase: &str) {
        self.0.until("the import asks for the file's phrase", |tree| {
            tree.find("passphrase-prompt-field").is_some_and(|field| !field.is_disabled())
        });
        self.0.fill("passphrase-prompt-field", "the file's phrase", phrase);
        self.0.click("passphrase-prompt-submit", "« Open »");
    }

    /// *Copy selection as Markdown*.
    pub fn copy_selection_as_markdown(&mut self) {
        self.0.click("file-menu", "the « File » menu");
        self.0.click("file-option-copyMarkdown", "« Copy selection as Markdown »");
    }

    /// The operation reports, saying this among other things; the report is then dismissed.
    pub fn expect_reported(&mut self, words: &str, says: &str) {
        self.0.expect(|s| s.toasts().iter().any(|said| said.contains(words)), says);
        self.0.notes().clear_toasts();
    }

    /// The menu offers the selection's entries only when something is selected.
    pub fn expect_selection_waiting(&mut self, says: &str) {
        self.0.click("file-menu", "the « File » menu");
        self.0.until(says, |tree| {
            tree.is_disabled("file-option-exportSelection")
                && tree.is_disabled("file-option-copyMarkdown")
                && !tree.is_disabled("file-option-exportAll")
        });
        self.0.press(Shortcut::Escape);
        self.0.until("the menu closes", |tree| !tree.has("file-option-exportAll"));
    }

    fn expect_prompt_closed(&mut self) {
        self.0.until("the prompt closes", |tree| !tree.has("passphrase-prompt"));
    }
}

impl Screen {
    /// Whether a file's phrase is asked, to protect an export or open an import.
    pub fn file_phrase_asked(&self) -> bool {
        self.0.has("passphrase-prompt")
    }

    /// What the prompt says is wrong with the phrase typed.
    pub fn file_phrase_problem(&self) -> String {
        self.0.text("passphrase-prompt-problem").unwrap_or_default()
    }
}
