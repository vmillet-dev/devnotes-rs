use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::said;

/// A collection's run: its order, its settings and its results.
pub struct Runner<'a>(pub(super) &'a mut App);

impl Runner<'_> {
    /// Opens the run of a collection, from its ⋯ menu.
    pub fn open(&mut self, collection: &str) {
        self.0.http().open_menu(collection);
        self.0.click("http-node-run", "« Run »");
        self.0.expect("its requests are listed", |tree| tree.has("http-runner-row"));
    }

    /// Types over how many times the collection runs.
    pub fn set_iterations(&mut self, count: &str) {
        self.0.replace("http-runner-iterations", "the iterations", count);
        self.0.expect("as many iterations are asked", |tree| {
            tree.find("http-runner-iterations").and_then(Node::value) == Some(count)
        });
    }

    /// Takes the data file answered to the dialog: an iteration a row.
    pub fn choose_data(&mut self) {
        self.0.click("http-runner-data-choose", "« Data file »");
        self.0.expect("the file is read", |tree| tree.has("http-runner-data"));
    }

    /// Leaves a request out, or takes it back, by Space on its row.
    pub fn flip_request(&mut self, name: &str) {
        self.take_request(name);
        self.0.press(Shortcut::Space);
    }

    /// Moves a request down, by Alt+↓ on its row.
    pub fn move_down(&mut self, name: &str) {
        self.take_request(name);
        self.0.press(Shortcut::MoveDown);
    }

    /// Turns *Stop at the first failure* over.
    pub fn flip_stop(&mut self) {
        self.0.click("http-runner-stop", "« Stop at the first failure »");
    }

    /// Runs the collection until it is over.
    pub fn run(&mut self) {
        self.0.click("http-runner-start", "« Run »");
        self.0.expect("the run is over", |tree| {
            let figures = tree.text("http-runner-figures");
            !tree.has("http-runner-cancel") && figures.is_some_and(|said| said.ends_with(" s"))
        });
    }

    /// Shows the requests that failed alone.
    pub fn show_failed(&mut self) {
        self.0.click("http-runner-filter-failed", "« Failed »");
    }

    /// Shows every request that ran again.
    pub fn show_all(&mut self) {
        self.0.click("http-runner-filter-all", "« All »");
    }

    /// The requests run in this order.
    pub fn expect_order(&mut self, names: &[&str], says: &str) {
        self.0.expect(says, |tree| tree.texts("http-runner-row") == names);
    }

    /// The results list as many iterations, requests that passed and requests that failed.
    pub fn expect_results(&mut self, iterations: usize, (passed, failed): (usize, usize), says: &str) {
        self.0.expect(says, |tree| {
            tree.count("http-runner-iteration") == iterations
                && tree.count("http-runner-result-passed") == passed
                && tree.count("http-runner-result-failed") == failed
        });
    }

    /// A request is nowhere among the results.
    pub fn expect_not_run(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| {
            let results = ["http-runner-result-passed", "http-runner-result-failed"];
            let listed = |id: &&str| tree.texts(id).iter().any(|result| result.ends_with(name));
            tree.has("http-runner-figures") && !results.iter().any(listed)
        });
    }

    /// What failed is open on the assertion that did.
    pub fn expect_assertion(&mut self, test: &str, versus: &str, says: &str) {
        self.0.expect(says, |tree| {
            let mut tests = tree.all("http-runner-test").into_iter();
            tests.any(|line| said(line).contains(test) && said(line).contains(versus))
        });
    }

    fn take_request(&mut self, name: &str) {
        self.0
            .click_where("http-runner-row", "the request in the run", |row| said(row) == name);
        self.0.expect("the row has the keyboard", |tree| {
            tree.has_focus("http-runner-row") && tree.focused_says() == name
        });
    }
}
