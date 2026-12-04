use super::App;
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
            BodyView::Formatted => ("http-response-view-0", "« Formatted »"),
            BodyView::Raw => ("http-response-view-1", "« Raw »"),
            BodyView::Graph => ("http-response-view-2", "« Graph »"),
            BodyView::Tree => ("http-response-view-3", "« Tree »"),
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
        self.0.expect("the rule is made", |tree| !tree.has("http-extract-dialog"));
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
        self.0.expect("the note is saved", |tree| !tree.has("save-as-note-title"));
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
        self.0.expect("the question goes", |tree| !tree.has("http-script-file-confirm"));
    }

    /// Opens the console.
    pub fn open_console(&mut self) {
        self.0.click("http-console-unfold", "the console's bar");
    }

    /// Empties the console.
    pub fn clear_console(&mut self) {
        self.0.click("http-console-clear", "the console's « Clear »");
        self.0.expect("the console is empty", |tree| !tree.has("http-console-line"));
    }

    /// The answer came, with this status.
    pub fn expect_status(&mut self, status: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.text("http-response-status").as_deref() == Some(status) && !tree.has("http-response-sending")
        });
    }

    /// The answer says how long it took and how much it weighs.
    pub fn expect_time_and_size(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("http-response-time") && tree.has("http-response-size"));
    }

    /// The body says this.
    pub fn expect_body(&mut self, words: &str, says: &str) {
        self.0.expect(says, |tree| {
            let read = tree.text("http-response-pretty").or_else(|| tree.text("http-response-body"));
            read.is_some_and(|body| body.contains(words))
        });
    }

    /// The part shown says this.
    pub fn expect_saying(&mut self, words: &str, says: &str) {
        self.0.expect(says, |tree| tree.mentions(words));
    }

    /// The timeline shows what was sent, beginning so.
    pub fn expect_sent(&mut self, start: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("http-response-sent").is_some_and(|sent| sent.starts_with(start)));
    }

    /// The timeline shows as many redirects.
    pub fn expect_redirects(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("http-response-redirect") == count);
    }

    /// The answer set this cookie.
    pub fn expect_cookie(&mut self, name: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.texts("http-response-cookie").iter().any(|it| it == name));
    }

    /// The body is a picture, shown.
    pub fn expect_picture(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("http-response-image"));
    }

    /// The send was cancelled.
    pub fn expect_cancelled(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("http-response-cancelled"));
    }

    /// The send was refused, and says this.
    pub fn expect_refused(&mut self, words: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("http-response-failure").is_some_and(|said| said.contains(words)));
    }

    /// A script stopped the send, its message and its line said.
    pub fn expect_stopped(&mut self, message: &str, says: &str) {
        self.0.expect(says, |tree| {
            let stopped = tree.text("http-script-stop-message");
            tree.has("http-script-stop-where") && stopped.is_some_and(|said| said.contains(message))
        });
    }

    /// A script asks to send a file: nothing has left.
    pub fn expect_file_asked(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| {
            let asked = tree.text("http-script-file-confirm");
            !tree.has("http-response-status") && asked.is_some_and(|said| said.contains(name))
        });
    }

    /// Every test of the answer passed, this one among them.
    pub fn expect_test_passed(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("http-tests-passed") && tree.texts("http-test").iter().any(|it| it == name)
        });
    }

    /// A test of the answer failed, with what it expected and what it received.
    pub fn expect_test_failed(&mut self, name: &str, (expected, received): (&str, &str), says: &str) {
        self.0.expect(says, |tree| {
            let versus = tree.text("http-test-versus").unwrap_or_default();
            tree.has("http-tests-failed")
                && tree.texts("http-test").iter().any(|it| it == name)
                && versus.contains(expected)
                && versus.contains(received)
        });
    }

    /// The console heard this.
    pub fn expect_console(&mut self, words: &str, says: &str) {
        self.0.expect(says, |tree| {
            let mut lines = tree.all("http-console-line").into_iter();
            lines.any(|line| said(line).contains(words))
        });
    }
}
