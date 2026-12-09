use super::{App, Screen, Shortcut};

/// The *About* menu and what it opens.
pub struct Help<'a>(pub(super) &'a mut App);

/// The documentation's pages, under their four headings.
const DOCUMENTATION: [&str; 11] = [
    "overview",
    "start",
    "writing",
    "organising",
    "paste",
    "tools",
    "api",
    "safety",
    "transfer",
    "settings",
    "faq",
];

impl Help<'_> {
    /// *About → Documentation*.
    pub fn open_documentation(&mut self) {
        self.choose("about-documentation", "« Documentation »");
    }

    /// *About → Keyboard shortcuts*.
    pub fn open_shortcuts(&mut self) {
        self.choose("about-shortcuts", "« Keyboard shortcuts »");
    }

    /// *About → What's new*.
    pub fn open_whats_new(&mut self) {
        self.choose("about-whats-new", "« What's new »");
    }

    /// *About → About* and the application's name.
    pub fn open_about(&mut self) {
        self.choose("about-about", concat!("« About ", brand::display_name!(), " »"));
    }

    /// *About → Check for updates*, or the version already found.
    pub fn check_for_updates(&mut self) {
        self.choose("about-check-updates", "« Check for updates »");
    }

    /// *Later*, in the offer of a new version.
    pub fn update_later(&mut self) {
        self.0.click("update-later", "« Later »");
        self.0.until("the offer closes", |tree| !tree.has("update-prompt"));
    }

    /// Ticks *Do not offer version … again*, then *Later*.
    pub fn skip_update(&mut self) {
        self.0.click("update-skip", "« Do not offer this version again »");
        self.0.offers_an_update = false;
        self.update_later();
    }

    /// Closes the panel that is open.
    pub fn close(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0
            .until("the panel closes", |tree| PANELS.iter().all(|panel| !tree.has(panel)));
    }

    /// Each page of the documentation is one of reading: a title, and sections under it. The
    /// overview alone is of cards, one per page. From the last to the first: a page's sections
    /// unfold under it, and push the pages below out of view.
    pub fn expect_every_page_read(&mut self, says: &str) {
        for page in DOCUMENTATION.into_iter().rev() {
            self.0.click(&format!("docs-page-{page}"), "a page of the documentation");
            self.0.until(says, |tree| {
                let sections = tree.all_starting("docs-section-").len();
                let cards = tree.all_starting("docs-card-").len();
                if page == "overview" { cards == DOCUMENTATION.len() - 1 } else { sections > 1 && cards == 0 }
            });
        }
    }

    fn choose(&mut self, id: &str, name: &str) {
        self.0.click("about-open", "the « About » menu");
        self.0.click(id, name);
    }
}

const PANELS: [&str; 4] = ["docs-dialog", "about-dialog", "shortcut-group", "news-version"];

impl Screen {
    /// The pages the documentation lists, by their names.
    pub fn documentation_pages(&self) -> Vec<String> {
        let pages = self.0.all_starting("docs-page-").into_iter();
        pages.map(|id| id["docs-page-".len()..].to_owned()).collect()
    }

    /// The title of the page of the documentation read.
    pub fn documentation_title(&self) -> String {
        self.0.text("docs-title").unwrap_or_default()
    }

    /// The version the *About* panel says, as « v1.3.0 ».
    pub fn version_said(&self) -> String {
        self.0.text("about-version").unwrap_or_default()
    }

    /// How many groups the keyboard's shortcuts are listed under.
    pub fn shortcut_groups(&self) -> usize {
        self.0.count("shortcut-group")
    }

    /// How many releases the changelog reads.
    pub fn releases_read(&self) -> usize {
        self.0.count("news-version")
    }

    /// Whether a new version is offered, its notes with it.
    pub fn update_offered(&self) -> bool {
        self.0.has("update-prompt") && self.0.has("update-notes")
    }

    /// Whether the *About* menu wears its dot: a new version is known.
    pub fn update_known(&self) -> bool {
        self.0.has("update-dot")
    }
}

/// The version of the application the journeys drive, as the *About* panel says it.
pub const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
