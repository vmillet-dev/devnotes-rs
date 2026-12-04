use super::App;

/// The HTTP area: its rail, its tabs and the request that is open.
pub struct Http<'a>(pub(super) &'a mut App);

impl Http<'_> {
    /// Opens a draft in a tab of its own.
    pub fn new_draft(&mut self) {
        self.0.click("http-tab-new", "the button of a new request");
        self.0.expect("a draft opens in its tab", |tree| tree.has("http-url"));
    }

    /// Closes the only tab, its changes not kept.
    pub fn close_tab_discarding(&mut self) {
        self.0.click("http-tab-close", "the tab's cross");
        self.0.click("http-close-discard", "« Do not save »");
        self.0.expect("the tab closes", |tree| !tree.has("http-tab-open"));
    }

    /// As many tabs are open.
    pub fn expect_tabs(&mut self, count: usize, says: &str) {
        self.0
            .expect(says, |tree| tree.has("http-rail-title") && tree.count("http-tab-open") == count);
    }
}
