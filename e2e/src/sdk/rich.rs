use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::{Tree, is_on};

/// A Note's text, written formatted.
pub struct Rich<'a>(pub(super) &'a mut App);

/// A button of the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RichTool {
    Heading1,
    Heading2,
    Heading3,
    Bold,
    Italic,
    Strikethrough,
    InlineCode,
    BulletList,
    NumberedList,
    TaskList,
    Quote,
    CodeBlock,
    Table,
    RowBelow,
    ColumnAfter,
}

impl RichTool {
    fn id(self) -> &'static str {
        match self {
            Self::Heading1 => "rich-h1",
            Self::Heading2 => "rich-h2",
            Self::Heading3 => "rich-h3",
            Self::Bold => "rich-bold",
            Self::Italic => "rich-italic",
            Self::Strikethrough => "rich-strike",
            Self::InlineCode => "rich-code",
            Self::BulletList => "rich-bullet",
            Self::NumberedList => "rich-ordered",
            Self::TaskList => "rich-tasks",
            Self::Quote => "rich-quote",
            Self::CodeBlock => "rich-codeBlock",
            Self::Table => "rich-table",
            Self::RowBelow => "rich-rowAfter",
            Self::ColumnAfter => "rich-columnAfter",
        }
    }
}

impl Rich<'_> {
    /// Types where the caret is, a letter at a time: what starts a line may format it.
    pub fn type_keys(&mut self, text: &str) {
        for letter in text.chars() {
            self.0.type_text(&letter.to_string());
        }
    }

    /// Clicks a button of the toolbar.
    pub fn click(&mut self, tool: RichTool) {
        self.0.click(tool.id(), "a button of the Note's toolbar");
    }

    /// A line of its own, formatted by a button: an Enter more leaves a list or a quote, a click
    /// more the words' own format.
    pub fn write_line(&mut self, tool: RichTool, text: &str) {
        self.click(tool);
        self.0.type_text(text);
        self.0.press(Shortcut::Enter);
        if self.0.tree().is_on(tool.id()) {
            match tool {
                RichTool::BulletList | RichTool::NumberedList | RichTool::TaskList | RichTool::Quote => {
                    self.0.press(Shortcut::Enter);
                }
                _ => self.click(tool),
            }
        }
        self.0.expect("the next line is not formatted", |tree| !tree.is_on(tool.id()));
    }

    /// Writes a code block, its language chosen from the keyboard in its menu.
    pub fn write_code(&mut self, language: &str, code: &str) {
        self.click(RichTool::CodeBlock);
        self.0.type_text(code);
        self.0.click("rich-code-language", "the menu of the block's language");
        self.0.take_keyboard("rich-code-language-filter", "the filter of the languages");
        self.0.type_text(language);
        self.0.press(Shortcut::Enter);
        self.0.expect("the menu closes", |tree| !tree.has("rich-code-language-filter"));
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.press(Shortcut::TextEnd);
    }

    /// Writes a link at the caret, from its form.
    pub fn write_link(&mut self, text: &str, address: &str) {
        self.0.click("rich-link", "the link's button");
        self.0.fill("rich-link-text", "the link's text", text);
        self.0.fill("rich-link-address", "the link's address", address);
        self.0.press(Shortcut::Enter);
        self.0.expect("the link's form closes", |tree| !tree.has("rich-link-apply"));
    }

    /// Goes to the end of the Note, its caret on a line of its own.
    pub fn go_to_end(&mut self) {
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.press(Shortcut::TextEnd);
        self.0.press(Shortcut::Enter);
    }

    /// Goes to the start of the Note, its caret on a line of its own.
    pub fn go_to_start(&mut self) {
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.press(Shortcut::TextStart);
        self.0.press(Shortcut::Enter);
        self.0.press(Shortcut::Up);
    }

    /// Ticks or unticks a task of the Note, counted from 0.
    pub fn tick(&mut self, task: usize) {
        self.0.click_nth("rich-task", task, "the task's box");
    }

    /// Puts the whole Note on the clipboard as Markdown, from the menu under the right button.
    pub fn copy_as_markdown(&mut self) {
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.press(Shortcut::SelectAll);
        self.0.right_click("editor-rich", "the Note's text");
        self.0.click("rich-menu-copy-markdown", "« Copy as Markdown »");
    }

    /// Puts the whole Note on the clipboard, whose table has as many rows — the header's among
    /// them — and columns.
    pub fn copy_table_and_expect(&mut self, rows: usize, columns: usize, says: &str) {
        self.copy_as_markdown();
        self.0.clipboard().expect_that(says, |held| {
            let lines = held.lines().filter(|line| line.starts_with('|') && !line.contains("---"));
            let cells: Vec<usize> = lines.map(|line| line.matches('|').count() - 1).collect();
            cells.len() == rows && cells.iter().all(|count| *count == columns)
        });
    }

    /// Inserts a drawing of the library, the first of the menu.
    pub fn insert_drawing(&mut self) {
        self.0.click("rich-embed-drawing", "the menu of the drawings");
        self.0.click("rich-embed-drawing-0", "the drawing");
        self.0.expect("the drawing is shown in the Note", |tree| tree.has("rich-embed"));
    }

    /// Selects the drawing shown in the Note and gives it a part of the Note's width.
    pub fn size_drawing(&mut self, size: DrawingSize) {
        if !self.0.tree().has("rich-embed-resize") {
            let drawing = |tree: &Tree| tree.find("rich-embed").and_then(Node::bounds);
            let click = |app: &mut App| {
                let place = app.place("the drawing in the Note", drawing);
                app.click_top(place);
            };
            self.0
                .click_until("the drawing in the Note", click, |tree| tree.has("rich-embed-resize"));
        }
        let id = match size {
            DrawingSize::Quarter => "rich-embed-size-1",
            DrawingSize::Whole => "rich-embed-size-4",
        };
        self.0.click(id, "a width of the drawing");
    }

    /// Drags the corner of the drawing out to the right.
    pub fn drag_drawing_corner_out(&mut self) {
        self.0
            .drag_by("rich-embed-resize", "the drawing's corner", egui::vec2(1_200.0, 0.0));
    }

    /// The width of the drawing shown in the Note, in points.
    pub fn drawing_width(&mut self) -> f64 {
        self.0
            .expect("the drawing's corner is shown", |tree| tree.has("rich-embed-resize"));
        drawn_width(&self.0.tree())
    }

    /// The drawing takes this part of `whole` in width.
    pub fn expect_drawing_width(&mut self, whole: f64, part: f64, says: &str) {
        self.0.expect(says, |tree| (drawn_width(tree) - whole * part).abs() < 2.0);
    }

    /// The Note's text, as it is read.
    pub fn expect_text(&mut self, text: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.find("editor-rich").and_then(Node::value) == Some(text));
    }

    /// A task of the Note is ticked, or not.
    pub fn expect_ticked(&mut self, task: usize, ticked: bool, says: &str) {
        self.0
            .expect(says, |tree| tree.all("rich-task").get(task).is_some_and(|task| is_on(task) == ticked));
    }
}

/// How much of a Note's width a drawing takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingSize {
    Quarter,
    Whole,
}

fn drawn_width(tree: &Tree) -> f64 {
    tree.find("rich-embed")
        .and_then(Node::bounds)
        .map_or(0.0, |bounds| bounds.width())
}

/// A Note presented over the whole window.
pub struct Presentation<'a>(pub(super) &'a mut App);

impl Presentation<'_> {
    /// Presents the Note open.
    pub fn open(&mut self) {
        self.0.editor().click_button_or_entry("editor-present", "« Present »");
        self.0.expect("the cover is shown", |tree| tree.has("presentation-cover"));
    }

    /// Opens the map of the headings.
    pub fn open_map(&mut self) {
        self.0.click("presentation-map", "« Map »");
    }

    /// Goes to the next slide by the arrow, and the count follows.
    pub fn next(&mut self) {
        let before = self.0.tree().text("presentation-count");
        self.0.press(Shortcut::Right);
        self.0.expect("the next slide is shown", |tree| {
            tree.has("presentation") && tree.text("presentation-count") != before
        });
    }

    /// Leaves by Esc.
    pub fn leave(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0
            .expect("the Note is back", |tree| !tree.has("presentation") && tree.has("editor-title"));
    }

    /// The slides are counted, the one shown first: « 1 / 4 » in any language's words.
    pub fn expect_count(&mut self, at: usize, of: usize, says: &str) {
        self.0.expect(says, |tree| {
            let figures = tree.text("presentation-count").unwrap_or_default();
            let figures: Vec<&str> = figures
                .split(|it: char| !it.is_ascii_digit())
                .filter(|it| !it.is_empty())
                .collect();
            figures == [at.to_string().as_str(), of.to_string().as_str()]
        });
    }

    /// The map draws this many headings.
    pub fn expect_map(&mut self, headings: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("presentation-map-node") == headings);
    }
}
