use super::{App, Screen, Shortcut};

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
        self.0.until("the palette offers where to search", |tree| {
            tree.count("palette-option") > 0 && !tree.has("palette-chip")
        });
        self.0.press(Shortcut::Enter);
        self.0.until("the palette is narrowed", |tree| tree.has("palette-chip"));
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

    fn expect_open(&mut self, says: &str) {
        self.0.expect(Screen::palette_has_keyboard, says);
    }

    fn expect_closed(&mut self, says: &str) {
        self.0.expect(|s| !s.palette_shown(), says);
    }
}

impl Screen {
    /// Whether the palette is on the screen.
    pub fn palette_shown(&self) -> bool {
        self.0.has("palette-input")
    }

    /// Whether the palette is open, the keyboard in its field.
    pub fn palette_has_keyboard(&self) -> bool {
        self.0.has_focus("palette-input")
    }

    /// The palette's answers, top to bottom.
    pub fn palette_answers(&self) -> Vec<String> {
        self.0.texts("palette-option")
    }

    /// Whether nothing answers, and a note named after what was typed is offered.
    pub fn palette_offers_a_note(&self) -> bool {
        self.0.has("palette-create") && self.0.has("palette-empty") && !self.0.has("palette-option")
    }

    /// Whether the palette is narrowed to a place or a tag, which its chip says.
    pub fn palette_narrowed(&self) -> bool {
        self.0.has("palette-chip")
    }

    /// How many groups its answers are listed under.
    pub fn palette_groups(&self) -> usize {
        self.0.count("palette-group")
    }
}
