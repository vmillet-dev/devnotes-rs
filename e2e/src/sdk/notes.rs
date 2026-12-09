use egui::accesskit::{Node, Rect};

use super::{App, Modifiers, Screen, Shortcut, figure};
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
            Self::Welcome => [
                concat!("Welcome to ", brand::display_name!()),
                concat!("Bienvenue dans ", brand::display_name!()),
            ],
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

/// A kind of note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Note,
    Snippet,
    TodoList,
    Calculation,
    Drawing,
}

/// The quick filter of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickFilter {
    All,
    Pinned,
    Untriaged,
}

const SAMPLES: usize = 6;
/// The samples' space, in English and in French.
const FIRST_SPACE: [&str; 2] = ["Getting started", "Découverte"];

impl Notes<'_> {
    /// *New note*, of the kind the preferences say.
    pub fn new_note(&mut self) {
        self.0.click("new-note", "« New note »");
        self.0.until("a new note opens", |tree| tree.has("editor-title"));
    }

    /// Duplicates a note, from its card's menu: the copy opens.
    pub fn duplicate(&mut self, note: impl Named) {
        self.open_card_menu(note);
        self.0.click("note-card-duplicate", "« Duplicate »");
        self.0.until("the copy opens", |tree| tree.has("editor-title"));
    }

    /// Sends a note to a space, from its card's menu.
    pub fn move_to_space(&mut self, note: impl Named, space: &str) {
        self.open_card_menu(note);
        self.0.click("note-card-move", "« Move to… »");
        self.0
            .click_where("note-card-move-place", "the place to move to", |place| said(place) == space);
    }

    /// Files a note into a folder, from its card's menu and the filter of its places.
    pub fn file_into(&mut self, note: impl Named, folder: &str) {
        self.open_card_menu(note);
        self.0.click("note-card-move", "« Move to… »");
        self.0.fill("note-card-move-filter", "the filter of the places", folder);
        self.0.press(Shortcut::Enter);
    }

    /// A note made from the card that offers one, in the folder open.
    pub fn write_from_the_ghost(&mut self, title: &str, code: &str) {
        self.0.click("create-ghost", "the card that offers a note");
        self.0.editor().type_title(title);
        self.0.editor().type_code(code);
        self.0.editor().close();
        self.expect_card(title, "the note is a card");
    }

    /// Leaves the folder open by its breadcrumb.
    pub fn leave_folder(&mut self) {
        self.0.click("folder-breadcrumb-back", "the breadcrumb's way back");
        self.0.until("the folder is left", |tree| !tree.has("folder-breadcrumb-name"));
    }

    /// Opens the menu of a card, by its ⋯.
    fn open_card_menu(&mut self, note: impl Named) {
        self.click_on_card(note, "note-card-menu", "the card's « ⋯ »");
    }

    /// A note of a kind, from the menu beside *New note*.
    pub fn new_of_kind(&mut self, kind: Kind) {
        let (id, name) = match kind {
            Kind::Note => ("new-note-note", "« Note »"),
            Kind::Snippet => ("new-note-snippet", "« Snippet »"),
            Kind::TodoList => ("new-note-checklist", "« Todo list »"),
            Kind::Calculation => ("new-note-calc", "« Calculation »"),
            Kind::Drawing => ("new-note-drawing", "« Drawing »"),
        };
        self.0.click("new-note-kind", "the menu beside « New note »");
        self.0.click(id, name);
        self.0.until("a new note opens", |tree| tree.has("editor-title"));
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
        self.0.click_top(card);
        self.0.until("the note opens", |tree| tree.has("editor-title"));
    }

    /// Opens the first note listed.
    pub fn open_first(&mut self) {
        let card = self
            .0
            .place("the first card", |tree| tree.find("note-card").and_then(Node::bounds));
        self.0.click_top(card);
        self.0.until("the note opens", |tree| tree.has("editor-title"));
    }

    /// Scrolls the cards down by one notch of the wheel.
    pub fn scroll_down(&mut self) {
        self.0.wheel("canvas", -120.0);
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

    /// The title of a note, as its card writes it.
    pub fn title_of(&mut self, note: impl Named) -> String {
        self.0.seen("the note's card is on the screen", |tree| {
            tree.texts("note-card-title").into_iter().find(|title| note.is(title))
        })
    }

    /// Takes the keyboard to a note's card: the search finds it alone, and the arrow goes down to it.
    pub fn go_to_card(&mut self, title: &str) {
        self.search(title);
        self.0.until("the note is alone", |tree| tree.texts("note-card") == [title]);
        self.0.press(Shortcut::Down);
        self.0
            .until("its card has the keyboard", |tree| tree.has_focus("note-card-open"));
    }

    /// Deletes a note from the keyboard: the first press asks, the second sends it to the trash.
    pub fn delete_from_the_keyboard(&mut self, title: &str) {
        self.go_to_card(title);
        self.0.press(Shortcut::Delete);
        self.0
            .until("the card asks for a second press", |tree| tree.has("note-card-arming"));
        self.0.press(Shortcut::Delete);
        self.0
            .until("the note is in the trash", |tree| !tree.has("note-card") && tree.has("undo-bar"));
    }

    /// The undo bar's *Undo*.
    pub fn undo(&mut self) {
        self.0.click("undo-restore", "the bar's « Undo »");
    }

    /// Takes the undo bar off the screen, its offer turned down.
    pub fn dismiss_undo(&mut self) {
        self.0.click("undo-dismiss", "the bar's cross");
        self.0.until("the bar goes", |tree| !tree.has("undo-bar"));
    }

    /// The quick filter of the header.
    pub fn filter(&mut self, filter: QuickFilter) {
        match filter {
            QuickFilter::All => self.0.click("quick-filter-all", "« All »"),
            QuickFilter::Pinned => self.0.click("quick-filter-pinned", "« Pinned »"),
            QuickFilter::Untriaged => self.0.click("quick-filter-untriaged", "« Untriaged »"),
        }
    }

    /// A todo list with one task, written and closed.
    pub fn write_todo_list(&mut self, title: &str, task: &str) {
        self.0.press(Shortcut::NewTodoList);
        self.0.editor().type_title(title);
        self.0.todo().add(task);
        self.0.editor().close();
        self.expect_card(title, "the list is a card");
    }

    /// A Note with one line, written and closed.
    pub fn write_note(&mut self, title: &str, text: &str) {
        self.0.press(Shortcut::NewNote);
        self.0.editor().type_title(title);
        self.0.editor().type_note(text);
        self.0.editor().close();
        self.expect_card(title, "the Note is a card");
    }

    /// Ticks or unticks a card by its box.
    pub(super) fn click_box(&mut self, note: impl Named) {
        let card = self.card(note);
        self.0.move_over(card);
        self.0
            .click_where("note-card-check", "the card's box", |node| within(node, card));
    }

    /// Clicks a card, a key held.
    pub(super) fn click_holding(&mut self, held: Modifiers, note: impl Named) {
        let card = self.card(note);
        self.0.hold(held);
        self.0.click_top(card);
        self.0.hold(Modifiers::NONE);
    }

    /// Types in the search, over what it holds.
    pub fn search(&mut self, words: &str) {
        self.0.replace("search-input", "the search", words);
    }

    /// Empties the search by its cross.
    pub fn clear_search(&mut self) {
        self.0.click("search-clear", "the search's cross");
        self.0.until("the search is empty", |tree| !tree.has("search-clear"));
    }

    /// Takes the keyboard to the first card.
    pub fn go_to_first_card(&mut self) {
        self.0.take_keyboard("search-input", "the search");
        self.0.press(Shortcut::Down);
        self.0
            .until("the first card has the keyboard", |tree| tree.has_focus("note-card-open"));
    }

    /// The height of the cards, in points, once one is drawn.
    pub fn card_height(&mut self) -> f64 {
        self.0.seen("a card is drawn", |tree| {
            tree.find("note-card").and_then(Node::bounds).map(|card| card.height())
        })
    }

    /// How far apart two cards of a row stand, in points: what the density sets.
    pub fn cards_apart(&mut self) -> f64 {
        self.0.seen("two cards stand in a row", apart)
    }

    /// The library holds the first launch's sample notes, in the one space there is, and nothing
    /// went wrong: one stands outside every folder.
    pub fn expect_samples(&mut self, says: &str) {
        self.0.expect(
            |s| {
                let cards = s.cards();
                let spaces = s.spaces();
                cards.len() == SAMPLES
                    && cards.iter().filter(|card| !card.folder.is_empty()).count() == SAMPLES - 1
                    && !s.banner()
                    && spaces.len() == 1
                    && FIRST_SPACE.contains(&spaces[0].as_str())
            },
            says,
        );
    }

    /// This note has a card, and no note is open.
    pub fn expect_card(&mut self, note: impl Named, says: &str) {
        self.0.expect(|s| s.card(note).is_some() && !s.editor().open, says);
    }

    /// As many cards are on the screen, and no note is open.
    pub fn expect_cards(&mut self, count: usize, says: &str) {
        self.0.expect(|s| s.cards().len() == count && !s.editor().open, says);
    }

    /// The cards, by their titles, top to bottom then left to right.
    pub fn expect_order(&mut self, titles: &[&str], says: &str) {
        self.0.expect_eq(Screen::titles, titles, says);
    }

    /// The undo bar says what was done, and offers it back.
    pub fn expect_undo_offered(&mut self, says: &str) {
        self.0.expect(|s| !s.undo_offer().is_empty(), says);
    }

    /// Takes any toast off the screen.
    pub fn clear_toasts(&mut self) {
        while self.0.tree().has("status-dismiss") {
            self.0.dismiss_toast(0);
        }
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

/// A note's card, as the canvas draws it. What a card does not show is empty, or 0.
#[expect(clippy::struct_excessive_bools, reason = "what the screen shows, a fact a field")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub title: String,
    pub pinned: bool,
    /// It wears the bars of a priority.
    pub prioritised: bool,
    /// The chip of its folder: its path from the top, « Bases › Indexes ».
    pub folder: String,
    /// What a snippet's chip says of its language, « RS ».
    pub language: String,
    /// How many fields a snippet asks for.
    pub fields: usize,
    /// How many files are attached.
    pub files: usize,
    /// How much of a list is done, « 1/9 ».
    pub progress: String,
    /// A drawing's picture is drawn on it.
    pub picture: bool,
    /// A calculation's last lines and their results are drawn on it.
    pub calculation: bool,
    /// The card has the keyboard.
    pub focused: bool,
    /// Every text the card shows: its preview, its chips, what a search quotes.
    pub text: Vec<String>,
}

impl Card {
    /// Whether this is the card of `note`.
    pub fn is(&self, note: impl Named) -> bool {
        note.is(&self.title)
    }

    /// Whether the card shows these words somewhere.
    pub fn says(&self, words: &str) -> bool {
        self.text.iter().any(|text| text.contains(words))
    }
}

impl Screen {
    /// The cards on the canvas, top to bottom then left to right: only those drawn, a list
    /// drawing what is in view.
    pub fn cards(&self) -> Vec<Card> {
        self.0
            .all("note-card")
            .into_iter()
            .filter_map(|node| card(&self.0, node))
            .collect()
    }

    /// The card of a note, when it is drawn.
    pub fn card(&self, note: impl Named) -> Option<Card> {
        self.cards().into_iter().find(|card| card.is(note))
    }

    /// The cards' titles, in their order.
    pub fn titles(&self) -> Vec<String> {
        self.0.texts("note-card")
    }

    /// How far apart two cards of a row stand, in points: what the density sets.
    pub fn cards_apart(&self) -> Option<f64> {
        apart(&self.0)
    }

    /// The height of the first card, in points.
    pub fn card_height(&self) -> Option<f64> {
        self.0.find("note-card").and_then(Node::bounds).map(|card| card.height())
    }

    /// What the notes' search holds.
    pub fn search(&self) -> String {
        self.0.find("search-input").and_then(Node::value).unwrap_or_default().to_owned()
    }

    /// Whether the notes' search has the keyboard.
    pub fn search_has_keyboard(&self) -> bool {
        self.0.has_focus("search-input")
    }

    /// Whether a card quotes what the search found.
    pub fn search_quoted(&self) -> bool {
        self.0.has("search-matched")
    }

    /// Whether the canvas says nothing answers.
    pub fn nothing_found(&self) -> bool {
        self.0.has("canvas-no-results")
    }

    /// Whether the folder open is empty and offers the card a note is made from.
    pub fn ghost(&self) -> bool {
        self.0.has("create-ghost") && !self.0.has("note-card") && !self.nothing_found()
    }

    /// What the undo bar offers to take back; empty when it is not up.
    pub fn undo_offer(&self) -> String {
        self.0.text("undo-text").unwrap_or_default()
    }

    /// How many headings the cards are listed under.
    pub fn sections(&self) -> usize {
        self.0.count("note-section")
    }
}

fn card(tree: &Tree, node: &Node) -> Option<Card> {
    let place = node.bounds()?;
    let inside = |id: &str| tree.all(id).into_iter().find(|it| within(it, place));
    let says = |id: &str| inside(id).map(said).unwrap_or_default();
    let title = said(node);
    Some(Card {
        pinned: inside("note-card-pin").is_some(),
        prioritised: inside("priority-bars").is_some(),
        folder: says("note-card-folder"),
        language: says("note-format"),
        fields: figure(&says("note-card-fields")),
        files: figure(&says("note-card-clip")),
        progress: says("note-card-progress"),
        picture: inside("note-card-drawing").is_some(),
        calculation: inside("note-card-calc").is_some(),
        focused: tree.has_focus("note-card-open") && tree.focused_says() == title,
        text: tree.texts_within(place),
        title,
    })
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
