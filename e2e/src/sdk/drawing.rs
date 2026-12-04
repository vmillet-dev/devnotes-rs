use egui::accesskit::Node;
use egui::{Pos2, Vec2};

use super::{App, Key, Modifiers, Screen, Shortcut};
use crate::current_step;

/// The drawing open. Places on it are named by the journey and stand still, zoom aside.
pub struct Drawing<'a>(pub(super) &'a mut App);

/// A tool in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Rectangle,
    Ellipse,
    Diamond,
    Arrow,
    Text,
}

/// A place on the drawing: its left, its middle or its right, each wide enough for a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Left,
    Middle,
    Right,
    Below,
}

impl Spot {
    /// Its corner, in points from the stage's.
    fn corner(self) -> Vec2 {
        match self {
            Self::Left => Vec2::new(40.0, 40.0),
            Self::Middle => Vec2::new(200.0, 40.0),
            Self::Right => Vec2::new(360.0, 40.0),
            Self::Below => Vec2::new(200.0, 220.0),
        }
    }

    fn middle(self) -> Vec2 {
        self.corner() + SHAPE / 2.0
    }
}

const SHAPE: Vec2 = Vec2::new(100.0, 70.0);

impl Drawing<'_> {
    /// Draws a shape at a place, its tool taken by its button.
    pub fn draw(&mut self, tool: Tool, at: Spot) {
        let shapes = self.shapes();
        self.take(tool);
        self.drag(at.corner(), at.corner() + SHAPE);
        self.expect_shapes(shapes + 1, "the shape is drawn");
    }

    /// Draws an arrow from the shape of one place to the shape of another.
    pub fn draw_arrow(&mut self, from: Spot, to: Spot) {
        let shapes = self.shapes();
        self.take(Tool::Arrow);
        self.drag(from.middle(), to.middle());
        self.expect_shapes(shapes + 1, "the arrow is drawn");
    }

    /// Writes a text at a place.
    pub fn write(&mut self, text: &str, at: Spot) {
        let shapes = self.shapes();
        self.take(Tool::Text);
        self.drag(at.corner(), at.corner());
        self.0.until("a text waits to be typed", |tree| tree.has("drawing-text"));
        self.0.type_text(text);
        self.0.press(Shortcut::Escape);
        self.expect_shapes(shapes + 1, "the text is on the drawing");
    }

    /// Drags the shape of one place to another.
    pub fn move_shape(&mut self, from: Spot, to: Spot) {
        self.take_selection();
        self.drag(from.middle(), to.middle());
    }

    /// Selects the shape of a place and removes it with Delete.
    pub fn delete(&mut self, at: Spot) {
        self.take_selection();
        self.drag(at.middle(), at.middle());
        self.0.press(Shortcut::Delete);
    }

    /// Zooms in, by its button.
    pub fn zoom_in(&mut self) {
        self.0.click("drawing-zoom-in", "the button that zooms in");
    }

    /// Shows the whole drawing, by its key.
    pub fn show_whole(&mut self) {
        // The stage takes the keys from a click on its ground.
        self.take_selection();
        self.drag(Vec2::new(8.0, 8.0), Vec2::new(8.0, 8.0));
        self.0.key(Key::F, Modifiers::NONE);
    }

    /// Exports the drawing as a PNG, the dialog answering where.
    pub fn export_png(&mut self, file: &str) {
        self.0.files().answer(file);
        self.0.click("drawing-export-png", "« PNG »");
    }

    /// Exports the drawing as an SVG, the dialog answering where.
    pub fn export_svg(&mut self, file: &str) {
        self.0.files().answer(file);
        self.0.click("drawing-export-svg", "« SVG »");
    }

    /// As many shapes are on the drawing, arrows and texts among them.
    pub fn expect_shapes(&mut self, count: usize, says: &str) {
        self.0.expect_eq(Screen::shapes, count, says);
    }

    /// Between two SVG exports, the arrow moved.
    pub fn expect_arrow_moved(&mut self, before: &str, after: &str, says: &str) {
        let arrow = |bytes: Vec<u8>| {
            let picture = String::from_utf8_lossy(&bytes).into_owned();
            picture.split("<path").nth(1).map(str::to_owned)
        };
        let drawn = self.0.files().read(before, "the first export is written");
        let redrawn = self.0.files().read(after, "the second export is written");
        assert_ne!(arrow(drawn), arrow(redrawn), "« {} »: {says}", current_step());
    }

    fn shapes(&mut self) -> usize {
        self.0.until("the drawing is open", |tree| tree.has("drawing-stage"));
        let tree = self.0.tree();
        let count = tree.find("drawing-stage").and_then(Node::value);
        count.and_then(|count| count.parse().ok()).unwrap_or_default()
    }

    /// A tool by its button.
    fn take(&mut self, tool: Tool) {
        let id = match tool {
            Tool::Rectangle => "drawing-tool-rectangle",
            Tool::Ellipse => "drawing-tool-ellipse",
            Tool::Diamond => "drawing-tool-diamond",
            Tool::Arrow => "drawing-tool-arrow",
            Tool::Text => "drawing-tool-text",
        };
        self.0.click(id, "the tool's button");
        self.0.until("the tool is in hand", |tree| tree.is_on(id));
    }

    fn take_selection(&mut self) {
        self.0.click("drawing-tool-select", "the pointer's tool");
    }

    fn drag(&mut self, from: Vec2, to: Vec2) {
        let stage = self
            .0
            .place("the drawing", |tree| tree.find("drawing-stage").and_then(Node::bounds));
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let corner = Pos2::new(stage.x0 as f32, stage.y0 as f32);
        self.0.drag(corner + from, corner + to);
    }
}

impl Screen {
    /// How many shapes the drawing open holds, arrows and texts among them.
    pub fn shapes(&self) -> usize {
        let count = self.0.find("drawing-stage").and_then(Node::value);
        count.and_then(|count| count.parse().ok()).unwrap_or_default()
    }

    /// The drawing's zoom, as « 125 % ».
    pub fn zoom(&self) -> String {
        self.0.text("drawing-zoom").unwrap_or_default()
    }
}
