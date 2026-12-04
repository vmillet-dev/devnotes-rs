use super::{App, Kind, Shortcut};
use crate::driver::said;

/// The header's filters: their menus, and the order of the cards.
pub struct Filters<'a>(pub(super) &'a mut App);

/// A menu of the filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMenu {
    Type,
    Priority,
    Tags,
    Format,
}

/// What the cards are sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Modified,
    Priority,
    Format,
    Title,
}

/// What the cards are grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupBy {
    Date,
    Priority,
    Format,
    Nothing,
}

impl Filters<'_> {
    /// Shows the band of the filters' menus, or puts it away.
    pub fn flip_band(&mut self) {
        self.0.click("facets-toggle", "the filters' button");
    }

    /// Opens a menu of the band.
    pub fn open(&mut self, menu: FilterMenu) {
        let (id, name) = trigger(menu);
        self.0.click(id, name);
    }

    /// Closes the menu open.
    pub fn close_menu(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0
            .expect("the menu closes", |tree| MENUS.iter().all(|value| !tree.has(value)));
    }

    /// Ticks or unticks a kind, in its menu.
    pub fn tick_kind(&mut self, kind: Kind) {
        self.0.click(kind_chip(kind), "the kind in the menu");
    }

    /// Ticks or unticks the urgent priority, in its menu.
    pub fn tick_urgent(&mut self) {
        self.0.click("priority-chip-urgent", "« Urgent » in the menu");
    }

    /// Ticks or unticks a tag, in its menu.
    pub fn tick_tag(&mut self, tag: &str) {
        self.0
            .click_where("tag-pill", "the tag in the menu", |value| said(value).contains(tag));
    }

    /// Ticks or unticks a format, in its menu, by the name it goes by.
    pub fn tick_format(&mut self, format: &str) {
        self.0
            .click_where("language-chip", "the format in the menu", |value| said(value) == format);
    }

    /// *Manage the tags…*, at the foot of their menu.
    pub fn manage_tags(&mut self) {
        self.0.click("tag-manage", "« Manage the tags… »");
        self.0.expect("the tags are listed", |tree| tree.has("tag-manager-close"));
    }

    /// *Clear the filters*, which takes the search with them.
    pub fn clear(&mut self) {
        self.0.click("clear-filters", "« Clear the filters »");
    }

    /// Sorts the cards.
    pub fn sort_by(&mut self, key: SortBy) {
        let at = match key {
            SortBy::Modified => 0,
            SortBy::Priority => 2,
            SortBy::Format => 3,
            SortBy::Title => 4,
        };
        self.order("sort-key", at, "an order of the cards");
    }

    /// Groups the cards.
    pub fn group_by(&mut self, grouping: GroupBy) {
        let at = match grouping {
            GroupBy::Date => 0,
            GroupBy::Priority => 1,
            GroupBy::Format => 2,
            GroupBy::Nothing => 3,
        };
        self.order("sort-grouping", at, "a grouping of the cards");
    }

    /// Turns *Pinned first* over.
    pub fn flip_pinned_first(&mut self) {
        self.order("sort-pinned-first", 0, "« Pinned first »");
    }

    /// The band says how many values are ticked, over all its menus.
    pub fn expect_ticked(&mut self, count: usize, says: &str) {
        let count = count.to_string();
        self.0
            .expect(says, |tree| tree.text("facets-count").as_deref() == Some(count.as_str()));
    }

    /// No value is ticked, and nothing is left to clear.
    pub fn expect_none(&mut self, says: &str) {
        self.0
            .expect(says, |tree| !tree.has("facets-count") && !tree.has("clear-filters"));
    }

    /// A menu says how many of its values are ticked.
    pub fn expect_menu_counting(&mut self, menu: FilterMenu, ticked: usize, says: &str) {
        let (id, _) = trigger(menu);
        let ticked = ticked.to_string();
        self.0
            .expect(says, |tree| tree.text(id).is_some_and(|name| name.contains(&ticked)));
    }

    /// The cards are in one list, under no heading of their own.
    pub fn expect_one_list(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.count("note-section") <= 1);
    }

    /// The cards are in at least so many groups.
    pub fn expect_several_groups(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.count("note-section") > 1);
    }

    fn order(&mut self, id: &str, n: usize, name: &str) {
        self.0.click("sort-trigger", "the order's menu");
        self.0.click_nth(id, n, name);
        self.0.press(Shortcut::Escape);
        self.0.expect("the menu closes", |tree| !tree.has("sort-key"));
    }
}

/// A value of each menu: what is on the screen while it is open.
const MENUS: [&str; 5] = ["kind-chip-all", "priority-chip-all", "tag-all", "language-all", "tag-manage"];

fn trigger(menu: FilterMenu) -> (&'static str, &'static str) {
    match menu {
        FilterMenu::Type => ("facet-menu-kind", "the « Type » menu"),
        FilterMenu::Priority => ("facet-menu-priority", "the « Priority » menu"),
        FilterMenu::Tags => ("facet-menu-tag", "the « Tags » menu"),
        FilterMenu::Format => ("facet-menu-language", "the « Format » menu"),
    }
}

fn kind_chip(kind: Kind) -> &'static str {
    match kind {
        Kind::Note => "kind-chip-note",
        Kind::Snippet => "kind-chip-snippet",
        Kind::TodoList => "kind-chip-checklist",
        Kind::Calculation => "kind-chip-calc",
        Kind::Drawing => "kind-chip-drawing",
    }
}
