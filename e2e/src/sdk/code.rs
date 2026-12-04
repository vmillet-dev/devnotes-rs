use egui::accesskit::Node;

use super::{App, Screen, Shortcut};
use crate::driver::said;

/// The request open, written as code.
pub struct Code<'a>(pub(super) &'a mut App);

impl Code<'_> {
    /// Opens the dialog.
    pub fn open(&mut self) {
        self.0.click("http-code-open", "« Code »");
        self.0.until("the code is written", |tree| tree.has("http-code-output"));
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0.until("the dialog closes", |tree| !tree.has("http-code-dialog"));
    }

    /// Writes it for another target, found by the filter.
    pub fn choose(&mut self, typed: &str, target: &str) {
        self.0.replace("http-code-filter", "the filter of the targets", typed);
        self.0.click_where("http-code-target", "the target", |row| said(row) == target);
    }

    /// Asks for the secrets in clear: the dialog asks before.
    pub fn ask_secrets(&mut self) {
        self.0.click("http-code-secrets", "« Include the secrets »");
        self.0
            .until("the dialog asks before writing them", |tree| tree.has("http-code-secrets-ask"));
    }

    /// Answers yes.
    pub fn include_secrets(&mut self) {
        self.0.click("http-code-secrets-yes", "the yes");
    }

    /// Copies the code.
    pub fn copy(&mut self) {
        self.0.click("http-code-copy", "« Copy »");
    }
}

impl Screen {
    /// The code the request is written as, while its dialog is open.
    pub fn code_written(&self) -> String {
        self.0
            .find("http-code-output")
            .and_then(Node::label)
            .unwrap_or_default()
            .to_owned()
    }
}
