use egui::accesskit::Node;

use super::{App, Modifiers, Screen};
use crate::driver::Tree;

/// The calculation open. Its results are read by their figures: the language on the screen writes
/// the decimal mark and the units.
pub struct Calc<'a>(pub(super) &'a mut App);

impl Calc<'_> {
    /// Picks a result, counted from 0.
    pub fn pick(&mut self, result: usize) {
        self.0.click_nth("calc-result", result, "the result");
    }

    /// Picks a result beside those picked, Ctrl held.
    pub fn pick_also(&mut self, result: usize) {
        self.0.click_holding(Modifiers::COMMAND, "calc-result", result, "the result");
    }
}

fn results(tree: &Tree) -> Vec<String> {
    tree.all("calc-result").into_iter().map(|node| digits(said(node))).collect()
}

fn said(node: &Node) -> &str {
    node.value().unwrap_or_default()
}

pub(super) fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

impl Screen {
    /// The results of the calculation open, top to bottom, by their figures: the language on the
    /// screen writes the decimal mark and the units.
    pub fn results(&self) -> Vec<String> {
        results(&self.0)
    }

    /// What the lines that have no result say of why, top to bottom.
    pub fn calc_errors(&self) -> Vec<String> {
        self.0
            .all("calc-failure")
            .into_iter()
            .map(|node| said(node).to_owned())
            .collect()
    }

    /// The figures of what the footer sums of the results picked.
    pub fn calc_sum(&self) -> String {
        digits(&self.0.text("calc-summary").unwrap_or_default())
    }
}
