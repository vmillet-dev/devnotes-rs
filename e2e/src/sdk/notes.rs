use egui::accesskit::{Node, Rect};

use super::{App, Modifiers, Shortcut};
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
        self.0.expect("a new note opens", |tree| tree.has("editor-title"));
    }

    /// Duplicates a note, from its card's menu: the copy opens.
    pub fn duplicate(&mut self, note: impl Named) {
        self.open_card_menu(note);
        self.0.click("note-card-duplicate", "« Duplicate »");
        self.0.expect("the copy opens", |tree| tree.has("editor-title"));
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
        self.0.expect("the folder is left", |tree| !tree.has("folder-breadcrumb-name"));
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
        self.0.expect("a new note opens", |tree| tree.has("editor-title"));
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
        self.0.expect("the note opens", |tree| tree.has("editor-title"));
    }

    /// Opens the first note listed.
    pub fn open_first(&mut self) {
        let card = self
            .0
            .place("the first card", |tree| tree.find("note-card").and_then(Node::bounds));
        self.0.click_top(card);
        self.0.expect("the note opens", |tree| tree.has("editor-title"));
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
        self.0.expect("the note is alone", |tree| tree.texts("note-card") == [title]);
        self.0.press(Shortcut::Down);
        self.0
            .expect("its card has the keyboard", |tree| tree.has_focus("note-card-open"));
    }

    /// Deletes a note from the keyboard: the first press asks, the second sends it to the trash.
    pub fn delete_from_the_keyboard(&mut self, title: &str) {
        self.go_to_card(title);
        self.0.press(Shortcut::Delete);
        self.0
            .expect("the card asks for a second press", |tree| tree.has("note-card-arming"));
        self.0.press(Shortcut::Delete);
        self.0
            .expect("the note is in the trash", |tree| !tree.has("note-card") && tree.has("undo-bar"));
    }

    /// The undo bar's *Undo*.
    pub fn undo(&mut self) {
        self.0.click("undo-restore", "the bar's « Undo »");
    }

    /// Takes the undo bar off the screen, its offer turned down.
    pub fn dismiss_undo(&mut self) {
        self.0.click("undo-dismiss", "the bar's cross");
        self.0.expect("the bar goes", |tree| !tree.has("undo-bar"));
    }

    /// The quick filter of the header.
    pub fn filter(&mut self, filter: QuickFilter) {
        match filter {
            QuickFilter::All => self.0.click("quick-filter-0", "« All »"),
            QuickFilter::Pinned => self.0.click("quick-filter-1", "« Pinned »"),
            QuickFilter::Untriaged => self.0.click("quick-filter-2", "« Untriaged »"),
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
        self.0.expect("the search is empty", |tree| !tree.has("search-clear"));
    }

    /// Takes the keyboard to the first card.
    pub fn go_to_first_card(&mut self) {
        self.0.take_keyboard("search-input", "the search");
        self.0.press(Shortcut::Down);
        self.0
            .expect("the first card has the keyboard", |tree| tree.has_focus("note-card-open"));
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

    /// Some card is on the screen, whatever it is.
    pub fn expect_some_card(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("note-card"));
    }

    /// As many cards are on the screen.
    pub fn expect_cards(&mut self, count: usize, says: &str) {
        self.0
            .expect(says, |tree| tree.count("note-card") == count && !tree.has("editor-title"));
    }

    /// A card quotes the words the search found, whatever part of the note holds them.
    pub fn expect_quoting(&mut self, note: impl Named, words: &str, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            tree.has("search-matched") && tree.says_within(card, words)
        });
    }

    /// The cards, by their titles, top to bottom then left to right.
    pub fn expect_order(&mut self, titles: &[&str], says: &str) {
        self.0.expect(says, |tree| tree.texts("note-card") == titles);
    }

    /// The first card is this note's.
    pub fn expect_first(&mut self, note: impl Named, says: &str) {
        self.0
            .expect(says, |tree| tree.texts("note-card").first().is_some_and(|title| note.is(title)));
    }

    /// As many cards wear a priority.
    pub fn expect_urgent(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| tree.count("priority-bars") == count);
    }

    /// A card wears the chip of the folder it is in, its path from the top.
    pub fn expect_chip(&mut self, note: impl Named, path: &str, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            let mut chips = tree.all("note-card-folder").into_iter();
            chips.any(|chip| within(chip, card) && said(chip).ends_with(path))
        });
    }

    /// As many cards wear the chip of a folder.
    pub fn expect_chips(&mut self, count: usize, says: &str) {
        self.0
            .expect(says, |tree| tree.has("note-card") && tree.count("note-card-folder") == count);
    }

    /// The folder open is empty, and offers the card a note is made from.
    pub fn expect_ghost(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("create-ghost") && !tree.has("note-card") && !tree.has("canvas-no-results")
        });
    }

    /// The search has the keyboard.
    pub fn expect_keyboard_in_search(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has_focus("search-input"));
    }

    /// The undo bar says what was done, and offers it back.
    pub fn expect_undo_offered(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.text("undo-text").is_some_and(|said| !said.is_empty()));
    }

    /// The search is empty.
    pub fn expect_search_empty(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("search-clear"));
    }

    /// This card has the keyboard.
    pub fn expect_keyboard_on(&mut self, note: impl Named, says: &str) {
        self.0
            .expect(says, |tree| tree.has_focus("note-card-open") && note.is(&tree.focused_says()));
    }

    /// A card wears its language and how many fields it has.
    pub fn expect_card_wearing(&mut self, note: impl Named, language: &str, fields: &str, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            let worn = |id: &str, words: &str| {
                tree.all(id)
                    .into_iter()
                    .any(|node| within(node, card) && said(node).contains(words))
            };
            worn("note-format", language) && worn("note-card-fields", fields)
        });
    }

    /// The first card is this note's, pinned and wearing its priority.
    pub fn expect_first_pinned_with_priority(&mut self, note: impl Named, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            let worn = |id: &str| tree.all(id).into_iter().any(|node| within(node, card));
            let first = tree.texts("note-card").first().is_some_and(|title| note.is(title));
            first && worn("note-card-pin") && worn("priority-bars")
        });
    }

    /// A card counts its files.
    pub fn expect_files_counted(&mut self, note: impl Named, count: &str, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            let mut clips = tree.all("note-card-clip").into_iter();
            clips.any(|clip| within(clip, card) && said(clip).contains(count))
        });
    }

    /// A calculation's card shows its lines and their results.
    pub fn expect_calculation(&mut self, note: impl Named, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            tree.all("note-card-calc").into_iter().any(|lines| within(lines, card))
        });
    }

    /// A drawing's card shows its picture.
    pub fn expect_picture(&mut self, note: impl Named, says: &str) {
        self.0.expect(says, |tree| {
            let Some(card) = card_of(tree, note) else {
                return false;
            };
            tree.all("note-card-drawing").into_iter().any(|picture| within(picture, card))
        });
    }

    /// The undo bar is gone: its offer had its time.
    pub fn expect_undo_gone(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("undo-bar"));
    }

    /// Nothing is on the canvas under this title.
    pub fn expect_no_card(&mut self, note: impl Named, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("canvas-keyboard-hint") && !tree.texts("note-card").iter().any(|title| note.is(title))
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

    /// A toast says what was done; its cross takes it off the screen.
    pub fn expect_acknowledged(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("status-toast"));
        self.0.click("status-dismiss", "the toast's cross");
        self.0.expect("the toast goes", |tree| !tree.has("status-toast"));
    }

    /// Takes any toast off the screen.
    pub fn clear_toasts(&mut self) {
        while self.0.tree().has("status-dismiss") {
            self.0.click("status-dismiss", "the toast's cross");
            self.0.driver.settle();
        }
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
