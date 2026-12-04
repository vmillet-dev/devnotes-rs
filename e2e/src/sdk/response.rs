use super::{App, Screen};
use crate::driver::said;

/// The answer under the request.
pub struct Response<'a>(pub(super) &'a mut App);

/// How the body is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyView {
    Formatted,
    Raw,
    Graph,
    Tree,
}

/// A part of the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Body,
    Tests,
    Headers,
    Cookies,
    Timeline,
}

impl Response<'_> {
    /// Reads the body another way.
    pub fn show_as(&mut self, view: BodyView) {
        let (id, name) = match view {
            BodyView::Formatted => ("http-response-view-pretty", "« Formatted »"),
            BodyView::Raw => ("http-response-view-raw", "« Raw »"),
            BodyView::Graph => ("http-response-view-graph", "« Graph »"),
            BodyView::Tree => ("http-response-view-tree", "« Tree »"),
        };
        self.0.click(id, name);
    }

    /// Shows a part of the answer.
    pub fn go_to(&mut self, part: Part) {
        let (id, name) = match part {
            Part::Body => ("http-response-section-body", "« Body »"),
            Part::Tests => ("http-response-section-tests", "« Tests »"),
            Part::Headers => ("http-response-section-headers", "« Headers »"),
            Part::Cookies => ("http-response-section-cookies", "« Cookies »"),
            Part::Timeline => ("http-response-section-timeline", "« Timeline »"),
        };
        self.0.click(id, name);
    }

    /// Keeps the entry selected in the explorer in a variable, by a rule each answer follows.
    pub fn extract_to(&mut self, variable: &str) {
        self.0.click("json-extract", "« Extract to a variable »");
        self.0.replace("http-extract-name", "the variable's name", variable);
        self.0.click("http-extract-submit", "« Extract »");
        self.0.until("the rule is made", |tree| !tree.has("http-extract-dialog"));
    }

    /// Saves the whole body in the file answered to the dialog.
    pub fn save_to_file(&mut self) {
        self.0.click("http-response-save", "« Save as a file »");
    }

    /// Keeps the answer as a note, under this title.
    pub fn save_as_note(&mut self, title: &str) {
        self.0.click("http-response-save-note", "« Save as note »");
        self.0.replace("save-as-note-title", "the note's title", title);
        self.0.click("save-as-note-submit", "« Save »");
        self.0.until("the note is saved", |tree| !tree.has("save-as-note-title"));
    }

    /// Opens the script that stopped the send, at its line.
    pub fn open_script(&mut self) {
        self.0.click("http-script-open", "« Open the script »");
    }

    /// Lets the file a script asked for be sent.
    pub fn allow_file(&mut self) {
        self.0.click("http-script-file-send", "the yes");
    }

    /// Refuses the file a script asked for.
    pub fn refuse_file(&mut self) {
        self.0.click("http-script-file-cancel", "« Cancel »");
        self.0.until("the question goes", |tree| !tree.has("http-script-file-confirm"));
    }

    /// Opens the console.
    pub fn open_console(&mut self) {
        self.0.click("http-console-unfold", "the console's bar");
    }

    /// Empties the console.
    pub fn clear_console(&mut self) {
        self.0.click("http-console-clear", "the console's « Clear »");
        self.0.until("the console is empty", |tree| !tree.has("http-console-line"));
    }

    /// The body says this.
    pub fn expect_body(&mut self, words: &str, says: &str) {
        self.0.expect(|s| s.response().body.contains(words), says);
    }
}

/// The answer under the request open. What it does not show is empty, or false.
#[expect(clippy::struct_excessive_bools, reason = "what the screen shows, a fact a field")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    /// Its status, « 200 OK »; empty while the send is under way.
    pub status: String,
    /// It says how long it took and how much it weighs.
    pub timed: bool,
    /// Its body, as it is read: formatted or raw.
    pub body: String,
    /// What the timeline shows was sent, its first line first.
    pub sent: String,
    /// How many redirects the timeline shows.
    pub redirects: usize,
    /// The cookies it set, by their names.
    pub cookies: Vec<String>,
    /// Its body is a picture, shown.
    pub picture: bool,
    /// The send was cancelled.
    pub cancelled: bool,
    /// Why the send was refused.
    pub refused: String,
    /// What the script that stopped the send says.
    pub stopped: String,
    /// Where it stopped is said.
    pub stopped_where: bool,
    /// The file a script asks to send, waiting for a yes.
    pub file_asked: String,
    /// Every test passed, or one failed.
    pub tests_passed: bool,
    pub tests_failed: bool,
    /// The tests, by their names.
    pub tests: Vec<String>,
    /// What the failed test expected, against what it received.
    pub versus: String,
}

impl Screen {
    /// The answer under the request open.
    pub fn response(&self) -> Answer {
        let tree = &self.0;
        let text = |id: &str| tree.text(id).unwrap_or_default();
        let sending = tree.has("http-response-sending");
        Answer {
            status: if sending { String::new() } else { text("http-response-status") },
            timed: tree.has("http-response-time") && tree.has("http-response-size"),
            body: tree.text("http-response-pretty").unwrap_or_else(|| text("http-response-body")),
            sent: text("http-response-sent"),
            redirects: tree.count("http-response-redirect"),
            cookies: tree.texts("http-response-cookie"),
            picture: tree.has("http-response-image"),
            cancelled: tree.has("http-response-cancelled"),
            refused: text("http-response-failure"),
            stopped: text("http-script-stop-message"),
            stopped_where: tree.has("http-script-stop-where"),
            file_asked: text("http-script-file-confirm"),
            tests_passed: tree.has("http-tests-passed"),
            tests_failed: tree.has("http-tests-failed"),
            tests: tree.texts("http-test"),
            versus: text("http-test-versus"),
        }
    }

    /// The lines of the console, top to bottom.
    pub fn console(&self) -> Vec<String> {
        self.0.all("http-console-line").into_iter().map(said).collect()
    }
}
