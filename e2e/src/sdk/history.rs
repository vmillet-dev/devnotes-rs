use super::App;

/// The versions of the note open.
pub struct History<'a>(pub(super) &'a mut App);

impl History<'_> {
    /// Opens the list of versions.
    pub fn open(&mut self) {
        self.0.click("revisions-toggle", "« History »");
        self.0.expect("the versions are listed", |tree| tree.has("revision-open"));
    }

    /// Looks at what going back to a version would change, the newest counted 0.
    pub fn look_at(&mut self, version: usize) {
        self.0.click_nth("revision-open", version, "the version");
        self.0.expect("what would change is shown", |tree| tree.has("revision-diff"));
    }

    /// Goes back to the version looked at.
    pub fn go_back(&mut self) {
        self.0.click("revision-restore", "« Go back to this version »");
    }

    /// As many versions are kept.
    pub fn expect_versions(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("revision-open") == count);
    }

    /// Going back would bring a line back, and drop another.
    pub fn expect_change(&mut self, back: &str, dropped: &str, says: &str) {
        self.0.expect(says, |tree| {
            let holds = |id: &str, line: &str| tree.texts(id).iter().any(|shown| shown.contains(line));
            holds("diff-restored", back) && holds("diff-dropped", dropped)
        });
    }

    /// The note has no version but its own.
    pub fn expect_none(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("editor-title") && !tree.has("revisions-toggle"));
    }
}
