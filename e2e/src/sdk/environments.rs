use egui::accesskit::Node;

use super::App;
use crate::driver::{Tree, said};

/// The environments requests are sent with: their page, and the menu that chooses one.
pub struct Environments<'a>(pub(super) &'a mut App);

impl Environments<'_> {
    /// Opens their page, from the menu of the environments.
    pub fn open(&mut self) {
        self.0.click("http-environment-picker", "the menu of the environments");
        self.0.click("http-environment-manage", "« Manage »");
        self.0.expect("the environments open", |tree| tree.has("http-environments"));
    }

    /// Goes back to the requests.
    pub fn leave(&mut self) {
        self.0.click("http-environments-open", "« Environments » in the rail");
        self.0.expect("the requests are back", |tree| !tree.has("http-environments"));
    }

    /// Makes an environment.
    pub fn create(&mut self, name: &str) {
        self.0.click("http-environment-create-open", "« New environment »");
        self.0.fill("http-environment-create-input", "its name", name);
        self.0.click("http-environment-create-submit", "« Create »");
        self.0.expect("it is shown", |tree| {
            tree.find("http-environment-name").and_then(Node::value) == Some(name)
        });
    }

    /// Gives the environment shown another colour, counted from 0.
    pub fn choose_colour(&mut self, n: usize) {
        self.0.click_nth("http-environment-colour", n, "a colour");
        self.0.expect("the colour is chosen", |tree| {
            let colours = tree.all("http-environment-colour");
            colours
                .get(n)
                .is_some_and(|colour| crate::driver::is_on(colour) || colour.is_selected() == Some(true))
        });
    }

    /// Adds a variable to what is shown.
    pub fn add_variable(&mut self, name: &str, value: &str) {
        let at = self.0.tree().count("http-variable-name") - 1;
        self.0.fill_nth("http-variable-name", at, "the variable's name", name);
        self.type_value(at, value);
    }

    /// Adds a secret to the environment shown: its value is masked.
    pub fn add_secret(&mut self, name: &str, value: &str) {
        let at = self.0.tree().count("http-variable-name") - 1;
        self.add_variable(name, value);
        self.0.click_nth("http-variable-kind", at, "the variable's kind");
        self.0.click("http-variable-kind-2", "« Secret »");
        self.0.expect("its value is masked", |tree| {
            tree.has("http-variable-reveal") && nth_value(tree, at).is_some_and(|held| held != value)
        });
    }

    /// Types the value of the variable a *Set in…* made.
    pub fn type_value_of(&mut self, name: &str, value: &str) {
        let at = self.0.seen("the variable is in the table", |tree| {
            let mut names = tree.all("http-variable-name").into_iter();
            names.position(|field| field.value() == Some(name))
        });
        self.type_value(at, value);
    }

    /// Asks before a request that could change something leaves with the environment shown.
    pub fn protect(&mut self) {
        self.0.click("http-environment-protected", "« Protected »");
        self.0
            .expect("the page says what it changes", |tree| tree.has("http-environment-protected-note"));
    }

    /// Chooses the environment the requests are sent with, from its menu.
    pub fn choose(&mut self, name: &str) {
        self.0.click("http-environment-picker", "the menu of the environments");
        self.0
            .click_where("http-environment-option", "the environment in the menu", |option| {
                said(option).contains(name)
            });
        self.0.expect("it is the one chosen", |tree| {
            tree.text("http-environment-picker").is_some_and(|said| said.contains(name))
        });
    }

    /// A variable of what is shown has this value, in clear.
    pub fn expect_value(&mut self, value: &str, says: &str) {
        self.0.expect(says, |tree| {
            let mut values = tree.all("http-variable-value").into_iter();
            values.any(|field| field.value() == Some(value))
        });
    }

    fn type_value(&mut self, at: usize, value: &str) {
        self.0.fill_nth("http-variable-value", at, "the variable's value", value);
        self.0.expect("the value is typed", |tree| nth_value(tree, at) == Some(value));
    }
}

fn nth_value(tree: &Tree, at: usize) -> Option<&str> {
    tree.all("http-variable-value").get(at).copied().and_then(Node::value)
}
