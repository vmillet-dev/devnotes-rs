use egui::accesskit::Node;

use super::{App, Screen, Shortcut};
use crate::driver::said;

/// A collection's run: its order, its settings and its results.
pub struct Runner<'a>(pub(super) &'a mut App);

impl Runner<'_> {
    /// Opens the run of a collection, from its ⋯ menu.
    pub fn open(&mut self, collection: &str) {
        self.0.http().open_menu(collection);
        self.0.click("http-node-run", "« Run »");
        self.0.until("its requests are listed", |tree| tree.has("http-runner-row"));
    }

    /// Types over how many times the collection runs.
    pub fn set_iterations(&mut self, count: &str) {
        self.0.replace("http-runner-iterations", "the iterations", count);
        self.0.until("as many iterations are asked", |tree| {
            tree.find("http-runner-iterations").and_then(Node::value) == Some(count)
        });
    }

    /// Takes the data file answered to the dialog: an iteration a row.
    pub fn choose_data(&mut self) {
        self.0.click("http-runner-data-choose", "« Data file »");
        self.0.until("the file is read", |tree| tree.has("http-runner-data"));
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
        self.0.until("the run is over", |tree| {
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

    fn take_request(&mut self, name: &str) {
        self.0
            .click_where("http-runner-row", "the request in the run", |row| said(row) == name);
        self.0.until("the row has the keyboard", |tree| {
            tree.has_focus("http-runner-row") && tree.focused_says() == name
        });
    }
}

/// A collection's run, as its results say it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    /// The run is over, its figures said.
    pub over: bool,
    pub iterations: usize,
    /// How many requests passed, and failed, over every iteration.
    pub passed: usize,
    pub failed: usize,
    /// The requests that ran, as their results name them.
    pub results: Vec<String>,
    /// The assertions of what failed, open.
    pub assertions: Vec<String>,
}

impl Screen {
    /// The requests of the run, in the order they run.
    pub fn run_order(&self) -> Vec<String> {
        self.0.texts("http-runner-row")
    }

    /// The run's results.
    pub fn run(&self) -> Run {
        let tree = &self.0;
        let mut results = tree.texts("http-runner-result-passed");
        results.extend(tree.texts("http-runner-result-failed"));
        Run {
            over: !tree.has("http-runner-cancel") && tree.has("http-runner-figures"),
            iterations: tree.count("http-runner-iteration"),
            passed: tree.count("http-runner-result-passed"),
            failed: tree.count("http-runner-result-failed"),
            results,
            assertions: tree.all("http-runner-test").into_iter().map(said).collect(),
        }
    }
}
