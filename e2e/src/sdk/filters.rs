use super::{App, Kind, Screen, Shortcut, figure};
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
            .until("the menu closes", |tree| MENUS.iter().all(|value| !tree.has(value)));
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
        self.0.until("the tags are listed", |tree| tree.has("tag-manager-close"));
    }

    /// *Clear the filters*, which takes the search with them.
    pub fn clear(&mut self) {
        self.0.click("clear-filters", "« Clear the filters »");
    }

    /// Sorts the cards.
    pub fn sort_by(&mut self, key: SortBy) {
        let id = match key {
            SortBy::Modified => "sort-key-modified",
            SortBy::Priority => "sort-key-priority",
            SortBy::Format => "sort-key-format",
            SortBy::Title => "sort-key-title",
        };
        self.order(id, "an order of the cards");
    }

    /// Groups the cards.
    pub fn group_by(&mut self, grouping: GroupBy) {
        let id = match grouping {
            GroupBy::Date => "sort-grouping-date",
            GroupBy::Priority => "sort-grouping-priority",
            GroupBy::Format => "sort-grouping-format",
            GroupBy::Nothing => "sort-grouping-none",
        };
        self.order(id, "a grouping of the cards");
    }

    /// Turns *Pinned first* over.
    pub fn flip_pinned_first(&mut self) {
        self.order("sort-pinned-first", "« Pinned first »");
    }

    fn order(&mut self, id: &str, name: &str) {
        self.0.click("sort-trigger", "the order's menu");
        self.0.click(id, name);
        self.0.press(Shortcut::Escape);
        self.0.until("the menu closes", |tree| !tree.has("sort-key-modified"));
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

impl Screen {
    /// How many values the band of the filters says are ticked, over all its menus.
    pub fn filters_ticked(&self) -> usize {
        figure(&self.0.text("facets-count").unwrap_or_default())
    }

    /// Whether *Clear the filters* is offered.
    pub fn filters_to_clear(&self) -> bool {
        self.0.has("clear-filters")
    }

    /// What the button of a menu of the band says, the count of its values ticked among it.
    pub fn filter_menu(&self, menu: FilterMenu) -> String {
        self.0.text(trigger(menu).0).unwrap_or_default()
    }
}
