use egui::accesskit::{Node, Rect};
use egui::{Key, Modifiers};

use super::App;
use crate::driver::{Tree, said, within};

/// The notes area: its rail, its header and its cards.
pub struct Notes<'a>(pub(super) &'a mut App);

/// A sample note of the first launch, in whichever language the machine speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sample {
    Welcome,
    PsqlConnection,
    ApiResponse,
    ReleaseDay,
    SnippetToFormat,
    ThingsToTry,
}

impl Sample {
    /// Its title, in English and in French.
    fn titles(self) -> [&'static str; 2] {
        match self {
            Self::Welcome => ["Welcome to DevNotes", "Bienvenue dans DevNotes"],
            Self::PsqlConnection => ["psql connection", "Connexion psql"],
            Self::ApiResponse => ["API response — open it as a graph", "Réponse d’API — à ouvrir en graphe"],
            Self::ReleaseDay => ["Release day", "Mise en production"],
            Self::SnippetToFormat => ["Code to format (Shift+Alt+F)", "Code à formater (Maj+Alt+F)"],
            Self::ThingsToTry => ["Things to try", "À essayer"],
        }
    }
}

/// A note as a journey names it: by its title, or a sample.
pub trait Named: Copy {
    /// Whether `title` is this note's.
    fn is(self, title: &str) -> bool;
}

impl Named for &str {
    fn is(self, title: &str) -> bool {
        self == title
    }
}

impl Named for Sample {
    fn is(self, title: &str) -> bool {
        self.titles().contains(&title)
    }
}

const SAMPLES: usize = 6;
/// The samples' space, in English and in French.
const FIRST_SPACE: [&str; 2] = ["Getting started", "Découverte"];

impl Notes<'_> {
    /// *New note*, of the kind the preferences say.
    pub fn new_note(&mut self) {
        self.0.click("new-note", "« New note »");
        self.0.expect("a new note opens", |tree| tree.has("editor-title"));
    }

    /// A calculation, from the menu beside *New note*.
    pub fn new_calculation(&mut self) {
        self.0.click("new-note-kind", "the menu beside « New note »");
        self.0.click("new-note-calc", "« Calculation »");
        self.0.expect("a new calculation opens", |tree| tree.has("calc-counts"));
    }

    /// A snippet written and closed: its title and its code.
    pub fn write_snippet(&mut self, title: &str, code: &str) {
        self.new_note();
        self.0.editor().type_title(title);
        self.0.editor().type_code(code);
        self.0.editor().close();
        self.expect_card(title, "the snippet is a card");
    }

    /// Opens a note by its card.
    pub fn open(&mut self, note: impl Named) {
        let card = self.card(note);
        self.0.click_card(card);
        self.0.expect("the note opens", |tree| tree.has("editor-title"));
    }

    /// Copies a note by the button of its card.
    pub fn copy(&mut self, note: impl Named) {
        self.click_on_card(note, "note-card-copy", "the card's « Copy »");
    }

    /// Copies a note that has fields, by the button of its card: the form asks for them.
    pub fn copy_filled(&mut self, note: impl Named) {
        self.click_on_card(note, "note-card-fill", "the card's « Fill and copy »");
        self.0.fields().expect_open("the form asks for the fields");
    }

    /// Ticks an item of a todo list from its card, the items counted from 0.
    pub fn tick_on_card(&mut self, note: impl Named, item: usize) {
        let card = self.card(note);
        self.0
            .click_nth_where("note-card-item", item, "an item on the card", |node| within(node, card));
    }

    /// Types in the search, over what it holds.
    pub fn search(&mut self, words: &str) {
        self.0.replace("search-input", "the search", words);
    }

    /// Empties the search by its cross.
    pub fn clear_search(&mut self) {
        self.0.click("search-clear", "the search's cross");
        self.0.expect("the search is empty", |tree| !tree.has("search-clear"));
    }

    /// Takes the keyboard to the first card, then presses a letter on it.
    pub fn press_on_first_card(&mut self, letter: Key) {
        self.0.take_keyboard("search-input", "the search");
        self.0.key(Key::ArrowDown, Modifiers::NONE);
        self.0
            .expect("the first card has the keyboard", |tree| tree.has_focus("note-card-open"));
        self.0.key(letter, Modifiers::NONE);
    }

    /// The height of the cards, in points.
    pub fn card_height(&mut self) -> f64 {
        let tree = self.0.tree();
        tree.find("note-card").and_then(Node::bounds).map_or(0.0, |card| card.height())
    }

    /// How far apart two cards of a row stand, in points: what the density sets.
    pub fn cards_apart(&mut self) -> f64 {
        apart(&self.0.tree()).unwrap_or_default()
    }

    /// The cards stand closer than `before`.
    pub fn expect_cards_closer(&mut self, before: f64, says: &str) {
        self.0.expect(says, |tree| apart(tree).is_some_and(|now| now < before - 1.0));
    }

    /// The cards stand as far apart as `before`.
    pub fn expect_cards_apart(&mut self, before: f64, says: &str) {
        self.0
            .expect(says, |tree| apart(tree).is_some_and(|now| (now - before).abs() < 1.0));
    }

    /// The cards grew by a line since they were `four` points high, for four lines each.
    pub fn expect_one_line_taller(&mut self, four: f64, says: &str) {
        // 160 points for five lines against 140 for four, the window's scale aside.
        self.0.expect(says, |tree| {
            let card = tree.find("note-card").and_then(Node::bounds);
            card.is_some_and(|card| (card.height() / four - 160.0 / 140.0).abs() < 0.02)
        });
    }

    /// The library holds the first launch's sample notes, in the one space there is, and nothing went wrong:
    /// one stands outside every folder.
    pub fn expect_samples(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            let spaces = tree.texts("space-option");
            tree.count("note-card") == SAMPLES
                && tree.count("note-card-folder") == SAMPLES - 1
                && !tree.has("error-banner")
                && spaces.len() == 1
                && FIRST_SPACE.contains(&spaces[0].as_str())
        });
    }

    /// This note has a card, and no note is open.
    pub fn expect_card(&mut self, note: impl Named, says: &str) {
        self.0.expect(says, |tree| {
            tree.texts("note-card-title").iter().any(|title| note.is(title)) && !tree.has("editor-title")
        });
    }

    /// A card counts this much of its list done, as « 1/9 ».
    pub fn expect_progress(&mut self, note: impl Named, done: &str, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            let mut progress = tree.all("note-card-progress").into_iter();
            progress.any(|node| within(node, card) && said(node) == done)
        });
    }

    /// Nothing answers the search.
    pub fn expect_nothing_found(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("canvas-no-results"));
    }

    /// As many cards are selected, and counted.
    pub fn expect_selected(&mut self, count: usize, says: &str) {
        let count = count.to_string();
        self.0
            .expect(says, |tree| tree.text("selection-count").is_some_and(|said| said.contains(&count)));
    }

    /// A toast says what was done; its cross takes it off the screen.
    pub fn expect_acknowledged(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("status-toast"));
        self.0.click("status-dismiss", "the toast's cross");
        self.0.expect("the toast goes", |tree| !tree.has("status-toast"));
    }

    /// No toast is on the screen, once what was done is done.
    pub fn expect_no_acknowledgement(&mut self, says: &str) {
        self.0.expect_at_rest(says, |tree| !tree.has("status-toast"));
    }

    /// A button a card shows under the pointer.
    fn click_on_card(&mut self, note: impl Named, id: &str, name: &str) {
        let card = self.card(note);
        self.0.move_over(card);
        self.0.click_where(id, name, |node| on_card(node, card));
    }

    /// Where a note's card stands, the cards scrolled to it.
    fn card(&mut self, note: impl Named) -> Rect {
        self.0.scroll_to("canvas", "the note's card", |tree| card_of(tree, note))
    }
}

/// Whether a button is one of the card's under the pointer: they hang over its foot.
fn on_card(node: &Node, card: Rect) -> bool {
    let hanging = Rect { y1: card.y1 + 24.0, ..card };
    within(node, hanging)
}

/// Between two cards of one row.
fn apart(tree: &Tree) -> Option<f64> {
    let cards: Vec<Rect> = tree.all("note-card").into_iter().filter_map(Node::bounds).collect();
    let mut pairs = cards.windows(2);
    let row = pairs.find(|pair| (pair[0].y0 - pair[1].y0).abs() < 1.0)?;
    Some(row[1].x0 - row[0].x1)
}

/// Where the card of `note` stands.
fn card_of(tree: &Tree, note: impl Named) -> Option<Rect> {
    let mut cards = tree.all("note-card").into_iter();
    cards.find(|card| note.is(&said(card)))?.bounds()
}
