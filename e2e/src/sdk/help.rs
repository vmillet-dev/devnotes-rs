use super::{App, Shortcut};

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

    /// *About → About DevNotes*.
    pub fn open_about(&mut self) {
        self.choose("about-about", "« About DevNotes »");
    }

    /// *About → Check for updates*, or the version already found.
    pub fn check_for_updates(&mut self) {
        self.choose("about-check-updates", "« Check for updates »");
    }

    /// *Later*, in the offer of a new version.
    pub fn update_later(&mut self) {
        self.0.click("update-later", "« Later »");
        self.0.expect("the offer closes", |tree| !tree.has("update-prompt"));
    }

    /// Ticks *Do not offer version … again*, then *Later*.
    pub fn skip_update(&mut self) {
        self.0.click("update-skip", "« Do not offer this version again »");
        self.update_later();
    }

    /// Closes the panel that is open.
    pub fn close(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0
            .expect("the panel closes", |tree| PANELS.iter().all(|panel| !tree.has(panel)));
    }

    /// The documentation lists its pages, and reads one.
    pub fn expect_documentation(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            let pages = tree.all_starting("docs-page-");
            let mut listed: Vec<&str> = pages.iter().map(|id| &id["docs-page-".len()..]).collect();
            listed.sort_unstable();
            let mut known = DOCUMENTATION;
            known.sort_unstable();
            listed == known && tree.text("docs-title").is_some_and(|title| !title.is_empty())
        });
    }

    /// Each page of the documentation is one of reading: a title, and sections under it. The
    /// overview alone is of cards, one per page. From the last to the first: a page's sections
    /// unfold under it, and push the pages below out of view.
    pub fn expect_every_page_read(&mut self, says: &str) {
        for page in DOCUMENTATION.into_iter().rev() {
            self.0.click(&format!("docs-page-{page}"), "a page of the documentation");
            self.0.expect(says, |tree| {
                let sections = tree.all_starting("docs-section-").len();
                let cards = tree.all_starting("docs-card-").len();
                if page == "overview" { cards == DOCUMENTATION.len() - 1 } else { sections > 1 && cards == 0 }
            });
        }
    }

    /// The version of the application is said.
    pub fn expect_version(&mut self, says: &str) {
        let version = format!("v{}", env!("CARGO_PKG_VERSION"));
        self.0
            .expect(says, |tree| tree.text("about-version").as_deref() == Some(version.as_str()));
    }

    /// The shortcuts are listed, group by group.
    pub fn expect_shortcuts(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.count("shortcut-group") > 1);
    }

    /// The changelog is read, release by release.
    pub fn expect_changelog(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.count("news-version") > 1);
    }

    /// A new version is offered, its notes with it.
    pub fn expect_update_offered(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("update-prompt") && tree.has("update-notes"));
    }

    /// The menu wears its dot: a new version is known.
    pub fn expect_update_known(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("update-dot") && !tree.has("update-prompt"));
    }

    fn choose(&mut self, id: &str, name: &str) {
        self.0.click("about-open", "the « About » menu");
        self.0.click(id, name);
    }
}

const PANELS: [&str; 4] = ["docs-dialog", "about-dialog", "shortcut-group", "news-version"];
