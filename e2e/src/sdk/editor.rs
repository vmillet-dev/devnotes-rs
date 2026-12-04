use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::Tree;

/// The note open: its title, its text and what stands around them.
pub struct Editor<'a>(pub(super) &'a mut App);

/// How a JSON snippet is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonView {
    Code,
    Graph,
    Tree,
}

impl Editor<'_> {
    /// Types in the title, at the end of what it holds.
    pub fn type_title(&mut self, title: &str) {
        self.0.fill("editor-title", "the note's title", title);
    }

    /// Types in the code, or the text of a calculation.
    pub fn type_code(&mut self, code: &str) {
        self.0.fill("editor-body", "the note's text", code);
        let typed = code.to_owned();
        self.0
            .expect("the note's text is typed", move |tree| held(tree).contains(&typed));
    }

    /// Shows a JSON snippet as its code, its graph or its tree.
    pub fn show_json_as(&mut self, view: JsonView) {
        match view {
            JsonView::Code => self.0.click("editor-view-code", "the « Code » view"),
            JsonView::Graph => self.0.click("editor-view-graph", "the « Graph » view"),
            JsonView::Tree => self.0.click("editor-view-tree", "the « Tree » view"),
        }
    }

    /// Opens the find bar from the note's text and types a word in it.
    pub fn find(&mut self, word: &str) {
        let written = if self.0.tree().has("editor-rich") { "editor-rich" } else { "editor-body" };
        self.0.take_keyboard(written, "the note's text");
        self.0.press(Shortcut::Find);
        self.0
            .expect("the find bar opens, the keyboard in it", |tree| tree.has_focus("search-field"));
        self.0.type_text(word);
    }

    /// Closes the find bar.
    pub fn close_find(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0.expect("the find bar closes", |tree| !tree.has("search-field"));
    }

    /// Closes the note, which is written on the way out.
    pub fn close(&mut self) {
        self.0.click("editor-close", "the note's closing cross");
        self.expect_closed("the note closes");
    }

    /// A snippet or a calculation is open, its text under the hand.
    pub fn expect_code_open(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("editor-body"));
    }

    /// A Note is open, written formatted.
    pub fn expect_note_open(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("editor-rich") && !tree.has("editor-body"));
    }

    /// The code is laid out over several lines.
    pub fn expect_several_lines(&mut self, says: &str) {
        self.0.expect(says, |tree| held(tree).lines().count() > 5);
    }

    /// The text of the note, as it stands.
    pub fn expect_code(&mut self, code: &str, says: &str) {
        self.0.expect(says, |tree| held(tree) == code);
    }

    /// The find bar counts its matches, as « 1 / 3 ».
    pub fn expect_matches(&mut self, counted: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("search-count").as_deref() == Some(counted));
    }

    /// The graph of a JSON snippet is drawn.
    pub fn expect_graph(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("json-node-head"));
    }

    /// The result of a calculation's first line, its figures alone: the marks are the language's.
    pub fn expect_first_result(&mut self, figures: &str, says: &str) {
        self.0.expect(says, |tree| {
            let first = tree.all("calc-result").first().and_then(|result| result.value());
            first.is_some_and(|result| digits(result) == figures)
        });
    }

    /// The first line of the code goes on past the edge: the next row is another line's.
    pub fn expect_line_unwrapped(&mut self, says: &str) {
        self.mark_the_next_row();
        self.0.expect(says, |tree| held(tree).trim_end().ends_with('|'));
    }

    /// The first line of the code is laid out over several rows: the next one is still its own.
    pub fn expect_line_wrapped(&mut self, says: &str) {
        self.mark_the_next_row();
        self.0
            .expect(says, |tree| held(tree).contains('|') && !held(tree).trim_end().ends_with('|'));
    }

    /// A mark typed one row down from the start.
    fn mark_the_next_row(&mut self) {
        self.0.press(Shortcut::Down);
        self.0.type_text("|");
    }

    /// No note is open.
    pub fn expect_closed(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("editor-title"));
    }

    /// Goes to the start of the code, its keyboard.
    pub fn go_to_start(&mut self) {
        self.0.take_keyboard("editor-body", "the note's text");
        self.0.press(Shortcut::TextStart);
    }
}

/// The text the code holds.
fn held(tree: &Tree) -> String {
    tree.find("editor-body").and_then(Node::value).unwrap_or_default().to_owned()
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}
