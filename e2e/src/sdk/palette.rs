use super::{App, Shortcut};

/// The palette, over the window or over whatever was on the screen.
pub struct Palette<'a>(pub(super) &'a mut App);

impl Palette<'_> {
    /// Opens it by its key in the window.
    pub fn open(&mut self) {
        self.0.press(Shortcut::Palette);
        self.expect_open("the palette opens");
    }

    /// Types over what its field holds.
    pub fn search(&mut self, words: &str) {
        self.0.press(Shortcut::SelectAll);
        self.0.type_text(words);
    }

    /// Narrows it to a place or a tag: what is typed, then Enter on the first answer.
    pub fn narrow_to(&mut self, words: &str) {
        self.search(words);
        self.0.expect("the palette offers where to search", |tree| {
            tree.count("palette-option") > 0 && !tree.has("palette-chip")
        });
        self.0.press(Shortcut::Enter);
        self.0.expect("the palette is narrowed", |tree| tree.has("palette-chip"));
    }

    /// Takes the first answer, by Enter.
    pub fn choose_first(&mut self) {
        self.0.press(Shortcut::Enter);
        self.expect_closed("the palette closes");
    }

    /// Copies the first answer.
    pub fn copy_first(&mut self) {
        self.0.copy();
    }

    /// Closes it.
    pub fn close(&mut self) {
        self.0.press(Shortcut::Escape);
        self.expect_closed("the palette closes");
    }

    /// The palette is open, the keyboard in its field.
    pub fn expect_open(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has_focus("palette-input"));
    }

    /// The palette is not on the screen.
    pub fn expect_closed(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("palette-input"));
    }

    /// Some answers are listed, whatever they are.
    pub fn expect_answers(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.count("palette-option") > 0 && !tree.has("palette-empty"));
    }

    /// There is one answer, whatever it is.
    pub fn expect_one_answer(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.count("palette-option") == 1);
    }

    /// This is the one answer.
    pub fn expect_only(&mut self, words: &str, says: &str) {
        self.0.expect(says, |tree| {
            let answers = tree.texts("palette-option");
            answers.len() == 1 && answers[0].contains(words)
        });
    }

    /// This is among the answers.
    pub fn expect_found(&mut self, words: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.texts("palette-option").iter().any(|answer| answer.contains(words)));
    }

    /// Nothing is found, and a note named after what was typed is offered.
    pub fn expect_creation_offered(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("palette-create") && tree.has("palette-empty") && tree.count("palette-option") == 0
        });
    }

    /// The commands are listed.
    pub fn expect_commands(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.count("palette-option") >= 5 && tree.has("palette-group"));
    }
}
