use egui::accesskit::{Node, Rect};
use egui::{Pos2, Vec2};

use super::{App, Screen, Shortcut};
use crate::driver::{Tree, middle, said, within};

/// The board: a space's folders drawn as zones holding their notes, the loose ones beside them.
pub struct Board<'a>(pub(super) &'a mut App);

/// Where a zone stands and how large it is, as a journey keeps it to compare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Board<'_> {
    /// Shows the space as a board.
    pub fn show(&mut self) {
        self.0.click("view-board", "« Board »");
        self.0.until("the board is drawn", |tree| tree.has("board"));
    }

    /// Drags a card into a zone.
    pub fn drag_card_into(&mut self, card: &str, zone: &str) {
        let from = self.card(card);
        let into = self.zone(zone);
        // The card lands where its corner does, and the grab is its middle.
        let to = corner(into) + Vec2::new(150.0, 120.0);
        self.0.drag(middle(from), to);
    }

    /// Drags a card out of its zone, onto the ground under it.
    pub fn drag_card_out(&mut self, card: &str) {
        let from = middle(self.card(card));
        self.0.drag(from, from + Vec2::new(0.0, 360.0));
    }

    /// Drags a card onto a folder of the rail.
    pub fn drag_card_onto_folder(&mut self, card: &str, folder: &str) {
        let from = self.card(card);
        let to = self.0.place("the folder in the rail", |tree| {
            let mut rows = tree.all("folder-option").into_iter();
            rows.find(|row| said(row) == folder)?.bounds()
        });
        self.0.drag(middle(from), middle(to));
    }

    /// Moves a zone by its grip, down to free ground.
    pub fn move_zone(&mut self, zone: &str) {
        self.drag_control(zone, "board-zone-grip", Vec2::new(93.0, 221.0));
    }

    /// Widens a zone by its corner.
    pub fn widen_zone(&mut self, zone: &str) {
        self.drag_control(zone, "board-zone-resize", Vec2::new(260.0, 0.0));
    }

    /// Draws a folder on the ground, and names it.
    pub fn draw_folder(&mut self, name: &str) {
        let ground = self.0.place("the board", |tree| tree.find("board").and_then(Node::bounds));
        let from = Pos2::new(corner(ground).x + 40.0, middle(ground).y * 2.0 - corner(ground).y - 260.0);
        self.0.drag(from, from + Vec2::new(300.0, 220.0));
        self.0.fill("folder-name-input", "the new folder's name", name);
        self.0.press(Shortcut::Enter);
        self.0.expect(|s| s.zone_place(name).is_some(), "the folder is a zone");
    }

    /// Opens a zone's folder by its title.
    pub fn open_zone(&mut self, zone: &str) {
        self.0
            .click_where("board-zone-open", "the zone's title", |title| said(title) == zone);
    }

    /// Ticks every card of a zone, from its menu.
    pub fn tick_zone(&mut self, zone: &str) {
        self.0
            .click_where("board-zone-menu", "the zone's « ⋯ »", |menu| said(menu).contains(zone));
        self.0.click("folder-select-notes", "« Select its notes »");
    }

    /// *Align*.
    pub fn align(&mut self) {
        self.0.click("board-tidy", "« Align »");
    }

    /// *Other arrangements*, then the one that puts everything back in order.
    pub fn reorganise(&mut self) {
        self.0.click("board-tidy-more", "« Other arrangements »");
        self.0.click("board-tidy-everything", "the arrangement of everything");
    }

    /// Where a zone stands.
    pub fn place_of(&mut self, zone: &str) -> Place {
        place(self.zone(zone))
    }

    /// A zone holds these notes, in reading order.
    pub fn expect_in_zone(&mut self, zone: &str, notes: &[&str], says: &str) {
        self.0.expect_eq(|s| s.zone_cards(zone), notes, says);
    }

    fn zone(&mut self, zone: &str) -> Rect {
        self.0.place("the zone", |tree| zone_of(tree, zone))
    }

    fn card(&mut self, card: &str) -> Rect {
        self.0.place("the card on the board", |tree| {
            let loose = tree.all("board-loose-card").into_iter();
            let mut cards = loose.chain(tree.all("board-zone-card"));
            cards.find(|node| said(node) == card)?.bounds()
        })
    }

    fn drag_control(&mut self, zone: &str, id: &str, by: Vec2) {
        let frame = self.zone(zone);
        let control = self.0.place("the zone's handle", |tree| {
            let mut controls = tree.all(id).into_iter();
            controls.find(|control| within(control, frame))?.bounds()
        });
        self.0.drag(middle(control), middle(control) + by);
    }
}

fn zone_of(tree: &Tree, zone: &str) -> Option<Rect> {
    let mut zones = tree.all("board-zone").into_iter();
    zones.find(|node| said(node) == zone)?.bounds()
}

/// The titles of the cards inside a zone.
fn held(tree: &Tree, zone: &str) -> Vec<String> {
    let Some(frame) = zone_of(tree, zone) else {
        return Vec::new();
    };
    let cards = tree.all("board-zone-card").into_iter();
    cards.filter(|card| within(card, frame)).map(said).collect()
}

fn place(zone: Rect) -> Place {
    Place { x: zone.x0, y: zone.y0, width: zone.width(), height: zone.height() }
}

fn corner(place: Rect) -> Pos2 {
    #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
    Pos2::new(place.x0 as f32, place.y0 as f32)
}

impl Place {
    /// Whether it stands elsewhere than `other`, whatever its size.
    pub fn moved_from(&self, other: Place) -> bool {
        (self.x - other.x).abs() > 0.5 || (self.y - other.y).abs() > 0.5
    }

    /// Whether it is as wide as `other`.
    pub fn as_wide_as(&self, other: Place) -> bool {
        (self.width - other.width).abs() < 0.5
    }
}

impl Screen {
    /// Whether the space is drawn as a board.
    pub fn board_shown(&self) -> bool {
        self.0.has("board")
    }

    /// Whether the space is listed, its list chosen.
    pub fn list_shown(&self) -> bool {
        !self.0.has("board") && self.0.is_on("view-list")
    }

    /// The board's zones, by their folders' names, sorted: a board has no reading order.
    pub fn zones(&self) -> Vec<String> {
        let mut zones = self.0.texts("board-zone-open");
        zones.sort();
        zones
    }

    /// The notes a zone holds, in reading order; none when it is not drawn.
    pub fn zone_cards(&self, zone: &str) -> Vec<String> {
        held(&self.0, zone)
    }

    /// Where a zone stands, when it is drawn.
    pub fn zone_place(&self, zone: &str) -> Option<Place> {
        zone_of(&self.0, zone).map(place)
    }

    /// The notes standing loose beside the zones, sorted.
    pub fn loose(&self) -> Vec<String> {
        let mut loose = self.0.texts("board-loose-card");
        loose.sort();
        loose
    }

    /// Whether a note stands on the board dimmed, left out by the search.
    pub fn dimmed(&self, note: &str) -> bool {
        let loose = self.0.all("board-loose-card").into_iter();
        let mut cards = loose.chain(self.0.all("board-zone-card"));
        cards.any(|card| said(card) == note && card.is_disabled())
    }
}
