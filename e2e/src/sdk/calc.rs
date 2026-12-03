use egui::accesskit::Node;

use super::{App, Modifiers};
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

    /// The results, top to bottom, by their figures.
    pub fn expect_results(&mut self, figures: &[&str], says: &str) {
        self.0.expect(says, |tree| results(tree) == figures);
    }

    /// As many lines say why they have no result.
    pub fn expect_errors(&mut self, count: usize, says: &str) {
        self.0.expect(says, |tree| {
            let errors = tree.all("calc-failure");
            errors.len() == count && errors.iter().all(|error| !said(error).is_empty())
        });
    }

    /// The footer sums what is picked, by its figures.
    pub fn expect_sum(&mut self, figures: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.text("calc-summary").is_some_and(|said| digits(&said).contains(figures))
        });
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
