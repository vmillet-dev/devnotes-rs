use super::{App, Screen};

/// The versions of the note open.
pub struct History<'a>(pub(super) &'a mut App);

impl History<'_> {
    /// Opens the list of versions.
    pub fn open(&mut self) {
        self.0.click("revisions-toggle", "« History »");
        self.0.until("the versions are listed", |tree| tree.has("revision-open"));
    }

    /// Looks at what going back to a version would change, the newest counted 0.
    pub fn look_at(&mut self, version: usize) {
        self.0.click_nth("revision-open", version, "the version");
        self.0.until("what would change is shown", |tree| tree.has("revision-diff"));
    }

    /// Goes back to the version looked at.
    pub fn go_back(&mut self) {
        self.0.click("revision-restore", "« Go back to this version »");
    }
}

impl Screen {
    /// How many versions of the note open are kept.
    pub fn versions(&self) -> usize {
        self.0.count("revision-open")
    }

    /// Whether the note open offers its versions.
    pub fn history_offered(&self) -> bool {
        self.0.has("revisions-toggle")
    }

    /// The lines going back to the version looked at would bring back.
    pub fn lines_restored(&self) -> Vec<String> {
        self.0.texts("diff-restored")
    }

    /// The lines going back to it would drop.
    pub fn lines_dropped(&self) -> Vec<String> {
        self.0.texts("diff-dropped")
    }
}
