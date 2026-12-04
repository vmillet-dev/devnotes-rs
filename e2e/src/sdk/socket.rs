use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::said;

/// The WebSocket open: its message and its log.
pub struct Socket<'a>(pub(super) &'a mut App);

impl Socket<'_> {
    /// Connects it, or disconnects it.
    pub fn flip_connection(&mut self) {
        self.0.click("http-socket-connect", "« Connect »");
    }

    /// Sends a message, Ctrl+Enter.
    pub fn send(&mut self, message: &str) {
        self.0.replace("http-socket-message", "the message", message);
        self.0.expect("the message is typed", |tree| {
            tree.find("http-socket-message").and_then(Node::value) == Some(message)
        });
        self.0.press(Shortcut::Send);
    }

    /// Keeps the message written.
    pub fn keep(&mut self) {
        self.0.click("http-socket-keep", "« Keep »");
        self.0.expect("the message is kept", |tree| tree.has("http-socket-saved"));
    }

    /// Sends the first message kept.
    pub fn send_kept(&mut self) {
        self.0.click("http-socket-saved-send", "the « Send » of the message kept");
    }

    /// The log has as many lines.
    pub fn expect_log(&mut self, lines: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("http-socket-entry") == lines);
    }

    /// The log says a message as many times: sent, and received.
    pub fn expect_logged(&mut self, message: &str, times: usize, says: &str) {
        self.0.expect(says, |tree| {
            let lines = tree.all("http-socket-entry").into_iter();
            lines.filter(|line| said(line).contains(message)).count() == times
        });
    }
}
