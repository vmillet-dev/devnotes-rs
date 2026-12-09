use egui::accesskit::Node;

use super::{App, Screen, Shortcut};
use crate::driver::{Tree, is_on, middle};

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
        self.0.until("the next line is not formatted", |tree| !tree.is_on(tool.id()));
    }

    /// Writes a code block, its language chosen from the keyboard in its menu.
    pub fn write_code(&mut self, language: &str, code: &str) {
        self.click(RichTool::CodeBlock);
        self.0.type_text(code);
        self.0.click("rich-code-language", "the menu of the block's language");
        self.0.take_keyboard("rich-code-language-filter", "the filter of the languages");
        self.0.type_text(language);
        self.0.press(Shortcut::Enter);
        self.0.until("the menu closes", |tree| !tree.has("rich-code-language-filter"));
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.press(Shortcut::TextEnd);
    }

    /// Writes a link at the caret, from its form and its « Apply ».
    pub fn write_link(&mut self, text: &str, address: &str) {
        self.0.click("rich-link", "the link's button");
        self.0.fill("rich-link-text", "the link's text", text);
        self.0.fill("rich-link-address", "the link's address", address);
        self.0.click("rich-link-apply", "the link's « Apply »");
        self.0.until("the link's form closes", |tree| !tree.has("rich-link-apply"));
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
        self.0.until("the drawing is shown in the Note", |tree| tree.has("rich-embed"));
    }

    /// Selects the drawing shown in the Note and gives it a part of the Note's width.
    pub fn size_drawing(&mut self, size: DrawingSize) {
        if !self.0.tree().has("rich-embed-resize") {
            let drawing = |tree: &Tree| tree.find("rich-embed").and_then(Node::bounds);
            let place = self.0.place("the drawing in the Note", drawing);
            self.0.click_top(place);
            self.0.until("the drawing is selected", |tree| tree.has("rich-embed-resize"));
        }
        let id = match size {
            DrawingSize::Quarter => "rich-embed-size-25",
            DrawingSize::Whole => "rich-embed-size-100",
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
            .until("the drawing's corner is shown", |tree| tree.has("rich-embed-resize"));
        drawn_width(&self.0.tree())
    }

    /// Pastes a picture where the caret is: attached, then drawn in the text.
    pub fn paste_picture(&mut self) {
        self.0.attachments().paste_picture();
        self.0.until("the picture is drawn in the Note", |tree| tree.has("rich-embed"));
    }

    /// From the end of the text, → picks the picture past it and Delete takes it out.
    pub fn delete_last_picture(&mut self) {
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.press(Shortcut::TextEnd);
        self.0.press(Shortcut::Right);
        self.0.until("the picture is picked", |tree| tree.has("rich-embed-alt"));
        self.0.press(Shortcut::Delete);
        self.0.until("the picture leaves the Note", |tree| !tree.has("rich-embed"));
    }

    /// Opens « Plan » beside the Note, its headings listed.
    pub fn open_outline(&mut self) {
        self.0.click("rich-outline", "« Plan » in the Note's toolbar");
        self.0
            .until("« Plan » lists the headings", |tree| tree.has("rich-outline-heading"));
    }

    /// Drags heading `n` of « Plan », counted from 0, onto heading `onto`.
    pub fn drag_heading(&mut self, n: usize, onto: usize) {
        let row = |at: usize| {
            move |tree: &Tree| tree.all("rich-outline-heading").get(at).and_then(|it| it.bounds())
        };
        let from = self.0.place("the heading dragged", row(n));
        let to = self.0.place("the heading it lands on", row(onto));
        self.0.drag(middle(from), middle(to));
    }

    /// The Note's text, as it is read.
    pub fn expect_text(&mut self, text: &str, says: &str) {
        self.0.expect_eq(|s| s.editor().rich, text, says);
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
        self.0.until("the cover is shown", |tree| tree.has("presentation-cover"));
    }

    /// Opens the map of the headings.
    pub fn open_map(&mut self) {
        self.0.click("presentation-map", "« Map »");
    }

    /// Goes to the next slide by the arrow, and the count follows.
    pub fn next(&mut self) {
        let before = self.0.tree().text("presentation-count");
        self.0.press(Shortcut::Right);
        self.0.until("the next slide is shown", |tree| {
            tree.has("presentation") && tree.text("presentation-count") != before
        });
    }

    /// Leaves by Esc.
    pub fn leave(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0
            .until("the Note is back", |tree| !tree.has("presentation") && tree.has("editor-title"));
    }
}

impl Screen {
    /// Which tasks of the Note open are ticked, top to bottom.
    pub fn note_tasks(&self) -> Vec<bool> {
        self.0.all("rich-task").into_iter().map(is_on).collect()
    }

    /// The headings « Plan » lists, top to bottom.
    pub fn outline(&self) -> Vec<String> {
        let rows = self.0.all("rich-outline-heading").into_iter();
        rows.filter_map(|row| row.label().map(str::to_owned)).collect()
    }

    /// The width of the first drawing or picture shown in the Note, in points.
    pub fn embedded_width(&self) -> Option<f64> {
        self.0.find("rich-embed").and_then(Node::bounds).map(|bounds| bounds.width())
    }

    /// The slide shown and how many there are, as the presentation counts them in any language.
    pub fn slides(&self) -> Vec<usize> {
        let figures = self.0.text("presentation-count").unwrap_or_default();
        figures
            .split(|it: char| !it.is_ascii_digit())
            .filter_map(|it| it.parse().ok())
            .collect()
    }

    /// How many headings the presentation's map draws.
    pub fn map_headings(&self) -> usize {
        self.0.count("presentation-map-node")
    }
}
