use super::{App, Shortcut};
use crate::driver::said;

/// The HTTP area: its rail, its tabs and the request that is open.
pub struct Http<'a>(pub(super) &'a mut App);

impl Http<'_> {
    /// A collection, from the empty rail or its button.
    pub fn new_collection(&mut self, name: &str) {
        self.0.click("http-rail-empty-create", "the button of a first collection");
        self.name_new(name);
    }

    /// A request in a collection, from its ⋯ menu.
    pub fn new_request(&mut self, collection: &str, name: &str) {
        self.0.click_where("http-node-menu", "the collection's « ⋯ »", |menu| {
            said(menu).ends_with(collection)
        });
        self.0.click("http-node-new", "« New »");
        self.0.click("http-node-new-http", "« HTTP request »");
        self.name_new(name);
    }

    /// Names what is being made in the rail.
    fn name_new(&mut self, name: &str) {
        self.0.fill("http-create-input", "the new one's name", name);
        self.0.press(Shortcut::Enter);
        self.0.expect("it is in the rail", |tree| {
            tree.texts("http-node-name").iter().any(|node| node.ends_with(name))
        });
    }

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
