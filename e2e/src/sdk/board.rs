use egui::accesskit::{Node, Rect};
use egui::{Pos2, Vec2};

use super::{App, Shortcut};
use crate::driver::{Tree, middle, said, within};

/// The board: a space's folders drawn as zones holding their notes, the loose ones beside them.
pub struct Board<'a>(pub(super) &'a mut App);

/// Where a zone stands and how large it is, as a journey keeps it to compare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Board<'_> {
    /// Shows the space as a board.
    pub fn show(&mut self) {
        self.0.click("view-board", "« Board »");
        self.0.expect("the board is drawn", |tree| tree.has("board"));
    }

    /// Shows the space as a list.
    pub fn show_list(&mut self) {
        self.0.click("view-list", "« List »");
        self.0.expect("the list is back", |tree| !tree.has("board"));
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
        self.expect_zone(name, "the folder is a zone");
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

    /// The zones are these, in any order.
    pub fn expect_zones(&mut self, zones: &[&str], says: &str) {
        self.0.expect(says, |tree| {
            let mut drawn = tree.texts("board-zone-open");
            let mut wanted = zones.to_vec();
            drawn.sort();
            wanted.sort_unstable();
            drawn == wanted
        });
    }

    /// A zone is drawn.
    pub fn expect_zone(&mut self, zone: &str, says: &str) {
        self.0.expect(says, |tree| zone_of(tree, zone).is_some());
    }

    /// A zone holds these notes.
    pub fn expect_in_zone(&mut self, zone: &str, notes: &[&str], says: &str) {
        self.0.expect(says, |tree| held(tree, zone) == notes);
    }

    /// A zone holds this note, among others.
    pub fn expect_holding(&mut self, zone: &str, note: &str, says: &str) {
        self.0.expect(says, |tree| held(tree, zone).iter().any(|card| card == note));
    }

    /// These notes stand loose, beside the zones, in any order.
    pub fn expect_loose(&mut self, notes: &[&str], says: &str) {
        self.0.expect(says, |tree| {
            let mut drawn = tree.texts("board-loose-card");
            let mut wanted = notes.to_vec();
            drawn.sort();
            wanted.sort_unstable();
            drawn == wanted
        });
    }

    /// A zone is elsewhere than `before`, of the same size.
    pub fn expect_moved(&mut self, zone: &str, before: Place, says: &str) {
        self.0.expect(says, |tree| {
            zone_of(tree, zone).map(place).is_some_and(|now| {
                ((now.x - before.x).abs() > 0.5 || (now.y - before.y).abs() > 0.5)
                    && (now.width - before.width).abs() < 0.5
            })
        });
    }

    /// A zone is elsewhere than `before`, whatever its size.
    pub fn expect_moved_anywhere(&mut self, zone: &str, before: Place, says: &str) {
        self.0
            .expect(says, |tree| zone_of(tree, zone).map(place).is_some_and(|now| now != before));
    }

    /// A zone is wider than `before`, where it was.
    pub fn expect_wider(&mut self, zone: &str, before: Place, says: &str) {
        self.0.expect(says, |tree| {
            zone_of(tree, zone)
                .map(place)
                .is_some_and(|now| now.width > before.width + 100.0 && (now.x - before.x).abs() < 0.5)
        });
    }

    /// A zone stands exactly where and as large as `before`.
    pub fn expect_place(&mut self, zone: &str, before: Place, says: &str) {
        self.0.expect(says, |tree| zone_of(tree, zone).map(place) == Some(before));
    }

    /// A note the search leaves out stays on the board, dimmed.
    pub fn expect_dimmed(&mut self, note: &str, says: &str) {
        self.0.expect(says, |tree| {
            let loose = tree.all("board-loose-card").into_iter();
            let mut cards = loose.chain(tree.all("board-zone-card"));
            cards.any(|card| said(card) == note && card.is_disabled())
        });
    }

    /// The board is on the screen.
    pub fn expect(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("board"));
    }

    /// The space is listed, not on a board.
    pub fn expect_list(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("board") && tree.is_on("view-list"));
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
