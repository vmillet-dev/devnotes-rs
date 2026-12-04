use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::said;

/// The request open, written as code.
pub struct Code<'a>(pub(super) &'a mut App);

impl Code<'_> {
    /// Opens the dialog.
    pub fn open(&mut self) {
        self.0.click("http-code-open", "« Code »");
        self.0.expect("the code is written", |tree| tree.has("http-code-output"));
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0.expect("the dialog closes", |tree| !tree.has("http-code-dialog"));
    }

    /// Writes it for another target, found by the filter.
    pub fn choose(&mut self, typed: &str, target: &str) {
        self.0.replace("http-code-filter", "the filter of the targets", typed);
        self.0.click_where("http-code-target", "the target", |row| said(row) == target);
    }

    /// Resolves the variables, or leaves them as they are written.
    pub fn flip_resolved(&mut self) {
        self.0.click("http-code-resolve", "« Resolve the variables »");
    }

    /// Asks for the secrets in clear: the dialog asks before.
    pub fn ask_secrets(&mut self) {
        self.0.click("http-code-secrets", "« Include the secrets »");
        self.0
            .expect("the dialog asks before writing them", |tree| tree.has("http-code-secrets-ask"));
    }

    /// Answers yes.
    pub fn include_secrets(&mut self) {
        self.0.click("http-code-secrets-yes", "the yes");
    }

    /// Copies the code.
    pub fn copy(&mut self) {
        self.0.click("http-code-copy", "« Copy »");
    }

    /// The code says this.
    pub fn expect(&mut self, words: &str, says: &str) {
        self.0.expect(says, |tree| {
            let code = tree.find("http-code-output").and_then(Node::label);
            code.is_some_and(|code| code.contains(words))
        });
    }

    /// The code says nothing of this.
    pub fn expect_without(&mut self, words: &str, says: &str) {
        self.0.expect(says, |tree| {
            let code = tree.find("http-code-output").and_then(Node::label);
            code.is_some_and(|code| !code.contains(words))
        });
    }
}
