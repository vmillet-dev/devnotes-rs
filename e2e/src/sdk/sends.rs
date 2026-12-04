use super::App;
use crate::driver::said;

/// The history of what was sent.
pub struct Sends<'a>(pub(super) &'a mut App);

impl Sends<'_> {
    /// Opens its page, from the rail.
    pub fn open(&mut self) {
        self.0.click("http-history-open", "« History » in the rail");
        self.0.expect("the history is shown", |tree| tree.has("http-history"));
    }

    /// Goes back to the requests.
    pub fn leave(&mut self) {
        self.0.click("http-history-open", "« History » in the rail");
        self.0.expect("the requests are back", |tree| !tree.has("http-history"));
    }

    /// Reads the last send of a request.
    pub fn read_last_of(&mut self, request: &str) {
        self.0
            .click_where("http-history-item", "the send in the history", |item| said(item) == request);
        self.0.expect("the send is shown", |tree| tree.has("http-history-url"));
    }

    /// Reopens the send read, over what its request or its draft holds now.
    pub fn reopen(&mut self) {
        self.0.click("http-history-reopen", "« Reopen »");
        self.0
            .expect("the page answers", |tree| tree.has("http-history-replace") || !tree.has("http-history"));
        if self.0.tree().has("http-history-replace") {
            self.0.click("http-history-replace-confirm", "« Replace »");
        }
        self.0
            .expect("the request is back", |tree| !tree.has("http-history") && tree.has("http-url"));
    }

    /// Erases the first send listed.
    pub fn erase_first(&mut self) {
        let sends = self.0.tree().count("http-history-item");
        self.0.hover("http-history-item", "the first send");
        self.0.click("http-history-delete", "its cross");
        self.0.expect("it is gone", |tree| tree.count("http-history-item") + 1 == sends);
    }

    /// Erases every send, asked twice.
    pub fn erase_all(&mut self) {
        self.0.click("http-history-clear", "« Clear »");
        self.0.click("http-history-clear-confirm", "« Clear » again");
        self.expect_none("nothing is listed any more");
    }

    /// Nothing is listed.
    pub fn expect_none(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("http-history") && tree.has("http-history-empty"));
    }

    /// The send read shows nothing of a secret.
    pub fn expect_masked(&mut self, secret: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.has("http-history-url") && !tree.mentions(secret));
    }
}
