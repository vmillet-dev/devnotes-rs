use egui::accesskit::Node;
use egui::{Key, Modifiers, Pos2};

use super::{App, Screen, Shortcut};
use crate::driver::{Tree, said, within};

/// The HTTP area: its rail, its tabs, its cookies, and what it asks before DevNotes quits.
pub struct Http<'a>(pub(super) &'a mut App);

impl Http<'_> {
    /// A collection, from the empty rail.
    pub fn new_collection(&mut self, name: &str) {
        self.0.click("http-rail-empty-create", "the button of a first collection");
        self.name_new(name);
    }

    /// A folder in a collection, from its ⋯ menu.
    pub fn new_folder(&mut self, parent: &str, name: &str) {
        self.open_menu(parent);
        self.0.click("http-node-new-folder", "« New folder »");
        self.name_new(name);
    }

    /// A request in a collection or a folder, from its ⋯ menu.
    pub fn new_request(&mut self, parent: &str, name: &str) {
        self.new_of_kind(parent, "http-node-new-http", "« HTTP request »");
        self.name_new(name);
    }

    /// A WebSocket in a collection or a folder, from its ⋯ menu.
    pub fn new_socket(&mut self, parent: &str, name: &str) {
        self.new_of_kind(parent, "http-node-new-websocket", "« WebSocket »");
        self.name_new(name);
    }

    /// Clicks a row of the rail, which takes the keyboard: a request opens in its tab.
    pub fn take_row(&mut self, name: &str) {
        self.0
            .click_where("http-node-name", "the row in the rail", |node| is(node, name));
    }

    /// Opens a request from the rail.
    pub fn open(&mut self, name: &str) {
        self.take_row(name);
        self.0.until("the request opens", |tree| {
            let shown = tree.find("http-request-name").and_then(Node::value);
            tree.has("http-url") && shown == Some(name)
        });
    }

    /// Folds a collection or a folder, or opens it.
    pub fn fold(&mut self, name: &str) {
        self.0
            .click_where("http-node-twisty", "the row's triangle", |node| said(node).ends_with(name));
    }

    /// Renames a row in place, by F2, the field left by a click elsewhere.
    pub fn rename(&mut self, name: &str, into: &str) {
        self.take_row(name);
        self.0.key(Key::F2, Modifiers::NONE);
        self.0.replace("http-rename-input", "the row's name", into);
        self.0.click("http-rail-title", "the rail's title");
        self.expect_renamed(name, into);
    }

    /// Renames a row in place, from its ⋯ menu, by Enter.
    pub fn rename_from_the_menu(&mut self, name: &str, into: &str) {
        self.open_menu(name);
        self.0.click("http-node-rename", "« Rename »");
        self.0.replace("http-rename-input", "the row's name", into);
        self.0.press(Shortcut::Enter);
        self.expect_renamed(name, into);
    }

    /// Asks for a row's deletion from its ⋯ menu: the rail asks before.
    pub fn ask_deletion(&mut self, name: &str) {
        self.open_menu(name);
        self.0.click("http-node-delete", "« Delete »");
        self.0
            .until("the rail asks before deleting", |tree| tree.has("http-delete-confirm"));
    }

    /// Answers no to the deletion asked.
    pub fn cancel_deletion(&mut self) {
        self.0.click("http-delete-cancel", "« Cancel »");
        self.0.until("the question goes", |tree| !tree.has("http-delete-confirm"));
    }

    /// Answers yes to the deletion asked.
    pub fn confirm_deletion(&mut self) {
        self.0.click("http-delete-submit", "« Delete »");
        self.0.until("the question goes", |tree| !tree.has("http-delete-confirm"));
    }

    /// Has every request under a collection send a *Bearer* token and a header, in its *Settings…*.
    pub fn set_below(&mut self, collection: &str, token: &str, (name, value): (&str, &str)) {
        self.open_menu(collection);
        self.0.click("http-node-settings", "« Settings… »");
        self.0.click("http-auth-kind", "the auth's menu");
        // A collection has nothing above it: « Inherited » is not offered.
        self.0.click("http-auth-kind-2", "« Bearer »");
        self.0.fill("http-auth-secret", "the token", token);
        let first = self.0.seen("the headers below", |tree| {
            let table = tree.find("http-settings-headers-table").and_then(Node::bounds)?;
            tree.all("http-kv-key").into_iter().position(|cell| within(cell, table))
        });
        self.0.fill_nth("http-kv-key", first, "the header", &format!("{name}: {value}"));
        self.0.click("http-settings-save", "« Save »");
        self.0.until("the settings close", |tree| !tree.has("http-settings-save"));
    }

    /// Opens a draft in a tab of its own.
    pub fn new_draft(&mut self) {
        let tabs = self.0.tree().count("http-tab-open");
        self.0.click("http-tab-new", "the button of a new request");
        self.0.until("a draft opens in its tab", |tree| {
            tree.has("http-url") && tree.count("http-tab-open") == tabs + 1
        });
    }

    /// Opens a GraphQL draft in a tab of its own.
    pub fn new_graphql_draft(&mut self) {
        self.0.click("http-tab-new-kind", "the menu beside the new request");
        self.0.click("http-new-kind-graphql", "« GraphQL »");
        self.0.until("a draft opens in its tab", |tree| tree.has("http-graphql-query"));
    }

    /// Shows the tab of a request.
    pub fn show_tab(&mut self, name: &str) {
        self.0
            .click_where("http-tab-open", "the request's tab", |tab| is_tab(tab, name));
        self.0.until("the request is shown", |tree| {
            tree.find("http-request-name").and_then(Node::value) == Some(name)
        });
    }

    /// Closes the last tab by its cross, its changes not kept.
    pub fn close_last_tab_discarding(&mut self) {
        let tabs = self.0.tree().count("http-tab-open");
        self.0.click_nth("http-tab-close", tabs - 1, "the last tab's cross");
        self.discard(tabs);
    }

    /// Closes the last tab by the middle button, its changes not kept.
    pub fn close_last_tab_with_the_middle_button(&mut self) {
        let tabs = self.0.tree().count("http-tab-open");
        self.0.middle_click_nth("http-tab-open", tabs - 1, "the last tab");
        self.discard(tabs);
    }

    /// Drags the first tab past the second.
    pub fn drag_first_tab(&mut self) {
        let nth = |n: usize| move |tree: &Tree| tree.all("http-tab-open").get(n).and_then(|tab| tab.bounds());
        let (from, to) = (self.0.place("the first tab", nth(0)), self.0.place("the second tab", nth(1)));
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let at = |x: f64| Pos2::new(x as f32, f64::midpoint(from.y0, from.y1) as f32);
        self.0.drag(at(from.x0 + 20.0), at(to.x1));
    }

    /// Opens the cookies kept.
    pub fn open_cookies(&mut self) {
        self.0.click("http-cookies-open", "« Cookies »");
        self.0.until("the cookies are listed", |tree| tree.has("http-cookies-dialog"));
    }

    /// Throws every cookie away, asked twice, and closes them.
    pub fn throw_cookies_away(&mut self) {
        self.0.click("http-cookies-clear", "« Clear »");
        self.0.click("http-cookies-clear-confirm", "« Clear » again");
        self.0.until("no cookie is left", |tree| tree.has("http-cookies-empty"));
        self.0.click("http-cookies-close", "the cookies' cross");
        self.0.until("the cookies close", |tree| !tree.has("http-cookies-dialog"));
    }

    /// Quits: DevNotes asks what becomes of the requests left with changes.
    pub fn ask_to_quit(&mut self) {
        self.0.driver.hand_over(Some("quit"));
        self.0.expect_eq(Screen::changes_asked, 1, "DevNotes asks about the changes");
    }

    /// Stays, the changes as they are.
    pub fn cancel_leaving(&mut self) {
        self.0.click("http-leave-cancel", "« Cancel »");
        self.0.until("the question goes", |tree| !tree.has("http-leave-dialog"));
    }

    /// Saves every change, and DevNotes ends.
    pub fn save_and_quit(&mut self) {
        self.0.click("http-leave-save", "the button that saves");
        self.0.ended();
    }

    /// Leaves without the changes.
    pub fn leave_without_saving(&mut self) {
        self.0.click("http-leave-discard", "the button that does not save");
    }

    /// The rail lists these, top to bottom, a request after its method.
    pub fn expect_rows(&mut self, rows: &[&str], says: &str) {
        self.0.expect_eq(Screen::http_rows, rows, says);
    }

    /// Opens the ⋯ menu of a row.
    pub(super) fn open_menu(&mut self, name: &str) {
        self.0
            .click_where("http-node-menu", "the row's « ⋯ »", |menu| said(menu).ends_with(name));
    }

    fn new_of_kind(&mut self, parent: &str, id: &str, name: &str) {
        self.open_menu(parent);
        self.0.click("http-node-new", "« New »");
        self.0.click(id, name);
    }

    /// Names what is being made in the rail.
    fn name_new(&mut self, name: &str) {
        self.0.fill("http-create-input", "the new one's name", name);
        self.0.press(Shortcut::Enter);
        self.0.until("it is in the rail", |tree| has_row(tree, name));
    }

    fn expect_renamed(&mut self, name: &str, into: &str) {
        self.0
            .until("the row has its new name", |tree| has_row(tree, into) && !has_row(tree, name));
    }

    fn discard(&mut self, tabs: usize) {
        self.0.click("http-close-discard", "« Do not save »");
        self.0.until("the tab closes", |tree| {
            !tree.has("http-close-dialog") && tree.count("http-tab-open") + 1 == tabs
        });
    }
}

fn has_row(tree: &Tree, name: &str) -> bool {
    tree.all("http-node-name").into_iter().any(|row| is(row, name))
}

/// A row says its name, a request's after its method.
fn is(row: &Node, name: &str) -> bool {
    named(&said(row), name)
}

/// A tab says its method, its name, then whether it has changes.
fn is_tab(tab: &Node, name: &str) -> bool {
    named(said(tab).split(',').next().unwrap_or_default(), name)
}

fn named(said: &str, name: &str) -> bool {
    said == name || said.split_once(' ').is_some_and(|(_, rest)| rest == name)
}

impl Screen {
    /// The rows of the HTTP rail, top to bottom, a request after its method: « GET Login ».
    pub fn http_rows(&self) -> Vec<String> {
        self.0.texts("http-node-name")
    }

    /// What the rail says of the move just made.
    pub fn move_said(&self) -> String {
        self.0.text("http-rail-moved").unwrap_or_default()
    }

    /// Whether the deletion asked says what would go with it.
    pub fn deletion_counted(&self) -> bool {
        self.0.has("http-delete-count")
    }

    /// The requests open in tabs, left to right, by their names; none outside the HTTP area.
    pub fn tabs(&self) -> Vec<String> {
        if !self.0.has("http-rail-title") {
            return Vec::new();
        }
        let tabs = self.0.all("http-tab-open").into_iter().map(said);
        tabs.map(|tab| tab_name(&tab).to_owned()).collect()
    }

    /// The cookies the jar keeps, by their names, while it is open.
    pub fn jar(&self) -> Vec<String> {
        self.0.texts("http-cookie")
    }

    /// How many requests with changes DevNotes asks about before it goes on; 0 when it asks
    /// nothing.
    pub fn changes_asked(&self) -> usize {
        if !self.0.has("http-leave-dialog") {
            return 0;
        }
        self.0.count("http-leave-name")
    }
}

/// A tab says its method, its name, then whether it has changes.
fn tab_name(tab: &str) -> &str {
    let head = tab.split(',').next().unwrap_or_default();
    head.split_once(' ').map_or(head, |(_, name)| name)
}
