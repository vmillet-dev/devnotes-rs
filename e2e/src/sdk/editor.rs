use egui::accesskit::Node;

use super::{App, Screen, Shortcut};
use crate::driver::Tree;

/// The note open: its title, its text and what stands around them.
pub struct Editor<'a>(pub(super) &'a mut App);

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
            .until("the note's text is typed", move |tree| held(tree).contains(&typed));
    }

    /// Types over the title.
    pub fn retype_title(&mut self, title: &str) {
        self.0.replace("editor-title", "the note's title", title);
    }

    /// Types over the code.
    pub fn retype_code(&mut self, code: &str) {
        self.0.take_keyboard("editor-body", "the note's text");
        self.0.press(Shortcut::SelectAll);
        self.0.paste(code);
        let typed = code.to_owned();
        self.0.until("the note's text is typed over", move |tree| held(tree) == typed);
    }

    /// Types at the end of the code.
    pub fn add_to_code(&mut self, code: &str) {
        self.0.take_keyboard("editor-body", "the note's text");
        self.0.press(Shortcut::TextEnd);
        self.0.type_text(code);
    }

    /// Types where the snippet is for.
    pub fn type_context(&mut self, context: &str) {
        self.0.fill("editor-source", "the note's context", context);
    }

    /// Adds a tag.
    pub fn add_tag(&mut self, tag: &str) {
        self.0.fill("editor-tag-add", "the field of a new tag", tag);
        self.0.press(Shortcut::Enter);
        self.0
            .expect(|s| s.editor().tags.iter().any(|worn| worn.contains(tag)), "the tag is added");
    }

    /// Chooses the language from the keyboard, in its menu's filter.
    pub fn choose_language(&mut self, typed: &str) {
        self.0.click("editor-language", "the language's menu");
        self.0.take_keyboard("editor-language-filter", "the filter of the languages");
        self.0.type_text(typed);
        self.0.press(Shortcut::Enter);
        self.0
            .until("the language's menu closes", |tree| !tree.has("editor-language-filter"));
    }

    /// Gives the note a due date: tomorrow, from the calendar's keys.
    pub fn choose_due_tomorrow(&mut self) {
        self.0.click("editor-deadline", "the due date's field");
        self.0.until("the calendar opens on this month", |tree| tree.has("date-day"));
        self.0.press(Shortcut::Right);
        self.0.press(Shortcut::Enter);
        self.0.until("the calendar closes", |tree| !tree.has("date-day"));
    }

    /// Types in a Note, where its caret is.
    pub fn type_note(&mut self, text: &str) {
        self.0.take_keyboard("editor-rich", "the Note's text");
        self.0.type_text(text);
    }

    /// *Format*, by its button.
    pub fn format(&mut self) {
        self.0.click("editor-format", "« Format »");
    }

    /// Takes the format back, from its notice.
    pub fn undo_format(&mut self) {
        self.0.click("editor-format-undo", "the notice's « Undo »");
    }

    /// Finds a word and puts another in its place, everywhere.
    pub fn replace_everywhere(&mut self, word: &str, with: &str) {
        self.find(word);
        self.0.click("search-replace-toggle", "the arrow that shows the replacement");
        self.0.fill("search-replace-field", "the replacement", with);
        self.0.click("search-replace-all", "« Replace all »");
    }

    /// Expands the note over the cards, or puts it back beside them.
    pub fn flip_expanded(&mut self) {
        self.0.click("editor-fullscreen", "the button that expands the note");
    }

    /// Folds the note's header into a line.
    pub fn fold_header(&mut self) {
        self.click_button_or_entry("editor-fold-header", "the button that folds the header");
        self.0.until("the header is a line", |tree| tree.has("editor-header-summary"));
    }

    /// Unfolds the note's header, from its line.
    pub fn unfold_header(&mut self) {
        self.0.click("editor-header-summary", "the header's line");
        self.0.until("the header is back", |tree| !tree.has("editor-header-summary"));
    }

    /// Goes to a line by its number, Ctrl+Alt+G.
    pub fn go_to_line(&mut self, line: usize) {
        self.0.press(Shortcut::GoToLine);
        self.0
            .until("the field of the line has the keyboard", |tree| tree.has_focus("go-to-line-input"));
        self.0.type_text(&line.to_string());
        self.0.press(Shortcut::Enter);
        self.0.until("the code has the keyboard again", |tree| {
            !tree.has("go-to-line-input") && tree.has_focus("editor-body")
        });
    }

    /// Makes the note a Note, from its *Kind* menu.
    pub fn convert_to_note(&mut self) {
        // The menu offers the other kinds, the snippet first: a list's has it above « Note ».
        let note = if self.0.tree().has("checklist-add") { "editor-kind-1" } else { "editor-kind-0" };
        self.0.click("editor-kind", "the « Kind » menu");
        self.0.click(note, "« Note » in the menu");
    }

    /// Shows the text filled with its fields, or gives the code back.
    pub fn flip_filled(&mut self) {
        self.0
            .click("placeholder-panel-preview", "the button that shows the text filled");
    }

    /// Opens the find bar from the note's text and types a word in it.
    pub fn find(&mut self, word: &str) {
        let written = if self.0.tree().has("editor-rich") { "editor-rich" } else { "editor-body" };
        self.0.take_keyboard(written, "the note's text");
        self.0.press(Shortcut::Find);
        self.0
            .until("the find bar opens, the keyboard in it", |tree| tree.has_focus("search-field"));
        self.0.type_text(word);
    }

    /// Closes the find bar.
    pub fn close_find(&mut self) {
        self.0.press(Shortcut::Escape);
        self.0.until("the find bar closes", |tree| !tree.has("search-field"));
    }

    /// Leaves the note by Esc: the field that has the keyboard first, then the note.
    pub fn leave_by_escape(&mut self) {
        if self.0.tree().typing() {
            self.0.press(Shortcut::Escape);
            self.0.until("the field lets the keyboard go", |tree| !tree.typing());
        }
        self.0.press(Shortcut::Escape);
        self.expect_closed("the note closes");
    }

    /// Closes the note, which is written on the way out.
    pub fn close(&mut self) {
        self.0.click("editor-close", "the note's closing cross");
        self.expect_closed("the note closes");
    }

    /// A snippet or a calculation is open, its text under the hand.
    pub fn expect_code_open(&mut self, says: &str) {
        self.0.expect(|s| s.editor().code_shown, says);
    }

    /// A Note is open, written formatted.
    pub fn expect_note_open(&mut self, says: &str) {
        self.0.expect(|s| s.editor().rich_shown, says);
    }

    /// The text of the note, as it stands.
    pub fn expect_code(&mut self, code: &str, says: &str) {
        self.0.expect_eq(|s| s.editor().code, code, says);
    }

    /// The code holds this, among other things.
    pub fn expect_code_holding(&mut self, code: &str, says: &str) {
        self.0.expect(|s| s.editor().code.contains(code), says);
    }

    /// The note's title.
    pub fn expect_title(&mut self, title: &str, says: &str) {
        self.0.expect(|s| s.editor().open && s.editor().title == title, says);
    }

    /// Types a mark one row down from the start: on the first line still when it wraps.
    pub fn mark_the_row_below(&mut self) {
        self.0.press(Shortcut::Down);
        self.0.type_text("|");
    }

    /// Points at *Format*, which says under the pointer why it is out of reach.
    pub fn point_at_format(&mut self) {
        self.0.hover("editor-format", "« Format »");
    }

    /// Opens the *Kind* menu, or says the kind where it cannot change.
    pub fn open_kind_menu(&mut self) {
        self.0.click("editor-kind", "the note's kind");
    }

    /// A button of the note's header, or its entry of the ⋯ menu where there is no room for it.
    pub(super) fn click_button_or_entry(&mut self, id: &str, name: &str) {
        if !self.0.tree().has(id) {
            self.0.click("editor-more", "the note's « ⋯ »");
        }
        self.0.click(id, name);
    }

    fn expect_closed(&mut self, says: &str) {
        self.0.expect(|s| !s.editor().open, says);
    }

    /// Moves the caret to the end of the next line, inside its value.
    pub fn go_to_line_end_below(&mut self) {
        self.0.press(Shortcut::Down);
        self.0.press(Shortcut::LineEnd);
        self.0.press(Shortcut::Left);
        self.0.press(Shortcut::Left);
    }

    /// Puts the caret at the start of the code.
    pub fn go_to_start(&mut self) {
        self.0.take_keyboard("editor-body", "the note's text");
        self.0.press(Shortcut::TextStart);
    }
}

/// The note open, as its editor shows it. What it does not show is empty.
#[expect(clippy::struct_excessive_bools, reason = "what the screen shows, a fact a field")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenNote {
    /// A note is open.
    pub open: bool,
    pub title: String,
    /// The text of a snippet or a calculation, while it is shown.
    pub code: String,
    /// The code is shown: not a Note, not a snippet read filled.
    pub code_shown: bool,
    /// A Note is shown, written formatted.
    pub rich_shown: bool,
    /// The text of a Note, as it is read.
    pub rich: String,
    /// Where the snippet is for.
    pub context: String,
    pub tags: Vec<String>,
    /// What the footer says of the text: its language, its lines.
    pub footer: String,
    /// What the find bar counts, « 1 / 3 ».
    pub matches: String,
    /// What the notice of a format is about: « formatted », « syntax ».
    pub notice: String,
    /// What that notice says.
    pub notice_text: String,
    /// *Format* is out of reach.
    pub format_disabled: bool,
    /// The *Kind* menu offers another kind.
    pub kind_offered: bool,
    /// The note takes the whole area, the cards put away.
    pub expanded: bool,
}

impl Screen {
    /// The note open; `open` is false when there is none.
    pub fn editor(&self) -> OpenNote {
        let tree = &self.0;
        let value = |id: &str| tree.find(id).and_then(Node::value).unwrap_or_default().to_owned();
        let open = tree.has("editor-title");
        OpenNote {
            open,
            title: value("editor-title"),
            code: value("editor-body"),
            code_shown: tree.has("editor-body"),
            rich_shown: tree.has("editor-rich") && !tree.has("editor-body"),
            rich: value("editor-rich"),
            context: value("editor-source"),
            tags: tree.texts("editor-tag"),
            footer: tree.text("editor-stats").unwrap_or_default(),
            matches: tree.text("search-count").unwrap_or_default(),
            notice: notice(tree).unwrap_or_default().to_owned(),
            notice_text: tree.text("editor-format-notice").unwrap_or_default(),
            format_disabled: tree.is_disabled("editor-format"),
            kind_offered: tree.has("editor-kind-0"),
            expanded: open && !tree.has("note-card"),
        }
    }
}

/// The text the code holds.
fn held(tree: &Tree) -> String {
    tree.find("editor-body").and_then(Node::value).unwrap_or_default().to_owned()
}

/// What the format's notice is about.
fn notice(tree: &Tree) -> Option<&str> {
    tree.find("editor-format-notice").and_then(Node::description)
}
