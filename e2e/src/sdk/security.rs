use super::{App, Page, Screen};

/// The library's passphrase and its copies, on their pages of the preferences.
pub struct Security<'a>(pub(super) &'a mut App);

impl Security<'_> {
    /// Opens the dialog that changes the passphrase.
    pub fn ask_change(&mut self) {
        self.0.prefs().open();
        self.0.prefs().go_to(Page::Security);
        self.0.click("setting-change-passphrase", "« Change… »");
        self.0.until("the dialog opens", |tree| tree.has("change-passphrase"));
    }

    /// Tries the change: the phrase as it is said to be, then the new one, twice.
    pub fn try_change(&mut self, current: &str, next: &str) {
        self.0.until("the fields can be typed in", |tree| {
            tree.find("change-passphrase-current").is_some_and(|field| !field.is_disabled())
        });
        self.0.fill("change-passphrase-current", "the current phrase", current);
        self.0.fill("change-passphrase-next", "the new phrase", next);
        self.0.fill("change-passphrase-confirmation", "its confirmation", next);
        self.0.click("change-passphrase-submit", "« Change »");
    }

    /// Opens the page of the copies.
    pub fn open_copies(&mut self) {
        self.0.prefs().open();
        self.0.prefs().go_to(Page::Copies);
    }

    /// Asks to put the last copy back: the page says what it would do.
    pub fn ask_restore(&mut self) {
        self.0
            .reach("settings-content", ("backup-restore", "« Restore »"), "settings-cancel");
        self.0.click("backup-restore", "« Restore »");
        self.0
            .until("the page says what it would do", |tree| tree.has("backup-confirm"));
    }

    /// Answers no.
    pub fn cancel_restore(&mut self) {
        self.0
            .reach("settings-content", ("backup-cancel", "« Cancel »"), "settings-cancel");
        self.0.click("backup-cancel", "« Cancel »");
        self.0.until("the question goes", |tree| !tree.has("backup-confirm"));
    }

    /// Answers yes: the gate asks for the phrase of the copy put back.
    pub fn confirm_restore(&mut self) {
        let yes = ("backup-confirm-restore", "the yes");
        self.0.reach("settings-content", yes, "settings-cancel");
        self.0.click("backup-confirm-restore", "the yes");
        self.0.expect(|s| s.gate().asks_the_phrase(), "the gate asks for the phrase");
    }

    /// The passphrase is changed, and the session carries on.
    pub fn expect_changed(&mut self, says: &str) {
        self.0
            .until(says, |tree| !tree.has("change-passphrase") && tree.has("settings-dialog"));
        self.0.notes().clear_toasts();
        self.0.prefs().close();
        self.0.until("the notes are still there", |tree| tree.has("note-card"));
    }
}

/// Whether a copy says its instant first: « 2026-12-04_09-00-00 ».
fn is_stamped(words: &str) -> bool {
    let stamp = words.split_whitespace().next().unwrap_or_default();
    stamp.len() == 19 && stamp.as_bytes()[10] == b'_'
}

impl Screen {
    /// What the dialog that changes the passphrase says is wrong; empty while it is closed.
    pub fn phrase_change_problem(&self) -> String {
        if !self.0.has("change-passphrase") {
            return String::new();
        }
        self.0.text("change-passphrase-problem").unwrap_or_default()
    }

    /// The copies of the library, by the instant each says it was taken, « 2026-12-04_09-00-00 »:
    /// one that says none is left out.
    pub fn copies(&self) -> Vec<String> {
        let details = self.0.texts("backup-detail").into_iter();
        details.filter(|detail| is_stamped(detail)).collect()
    }
}
