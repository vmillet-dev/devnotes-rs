use super::{App, Screen};
use crate::driver::said;

/// The history of what was sent.
pub struct Sends<'a>(pub(super) &'a mut App);

impl Sends<'_> {
    /// Opens its page, from the rail.
    pub fn open(&mut self) {
        self.0.click("http-history-open", "« History » in the rail");
        self.0.until("the history is shown", |tree| tree.has("http-history"));
    }

    /// Goes back to the requests.
    pub fn leave(&mut self) {
        self.0.click("http-history-open", "« History » in the rail");
        self.0.until("the requests are back", |tree| !tree.has("http-history"));
    }

    /// Reads the last send of a request.
    pub fn read_last_of(&mut self, request: &str) {
        self.0
            .click_where("http-history-item", "the send in the history", |item| said(item) == request);
        self.0.until("the send is shown", |tree| tree.has("http-history-url"));
    }

    /// Reopens the send read, over what its request or its draft holds now.
    pub fn reopen(&mut self) {
        self.0.click("http-history-reopen", "« Reopen »");
        self.0
            .until("the page answers", |tree| tree.has("http-history-replace") || !tree.has("http-history"));
        if self.0.tree().has("http-history-replace") {
            self.0.click("http-history-replace-confirm", "« Replace »");
        }
        self.0
            .until("the request is back", |tree| !tree.has("http-history") && tree.has("http-url"));
    }

    /// Erases the first send listed.
    pub fn erase_first(&mut self) {
        let sends = self.0.tree().count("http-history-item");
        self.0.hover("http-history-item", "the first send");
        self.0.click("http-history-delete", "its cross");
        self.0.until("it is gone", |tree| tree.count("http-history-item") + 1 == sends);
    }

    /// Erases every send, asked twice.
    pub fn erase_all(&mut self) {
        self.0.click("http-history-clear", "« Clear »");
        self.0.click("http-history-clear-confirm", "« Clear » again");
        self.0.expect(Screen::sends_empty, "nothing is listed any more");
    }
}

impl Screen {
    /// Whether the history of what was sent is shown, and lists nothing.
    pub fn sends_empty(&self) -> bool {
        self.0.has("http-history") && self.0.has("http-history-empty")
    }

    /// Whether a send of the history is read.
    pub fn send_read(&self) -> bool {
        self.0.has("http-history-url")
    }
}
