use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::{Tree, is_on};

/// The todo list open.
pub struct Todo<'a>(pub(super) &'a mut App);

impl Todo<'_> {
    /// Adds a task, typed.
    pub fn add(&mut self, words: &str) {
        self.add_empty();
        self.0.type_text(words);
    }

    /// Adds an empty task, the keyboard in it.
    pub fn add_empty(&mut self) {
        let before = self.0.tree().count("checklist-text");
        self.0.click("checklist-add", "« Add a task »");
        self.0.expect("a new row takes the keyboard", |tree| {
            tree.count("checklist-text") == before + 1 && tree.has_focus("checklist-text")
        });
    }

    /// Splits a task before its last word, by Enter.
    pub fn split_before(&mut self, task: usize, last_word: &str) {
        self.take(task);
        self.0.press(Shortcut::LineEnd);
        for _ in last_word.chars() {
            self.0.press(Shortcut::Left);
        }
        self.0.press(Shortcut::Enter);
    }

    /// Moves a task up, Alt+↑.
    pub fn move_up(&mut self, task: usize) {
        self.take(task);
        self.0.press(Shortcut::MoveUp);
    }

    /// Ticks or unticks a task.
    pub fn tick(&mut self, task: usize) {
        self.0.click_nth("checklist-check", task, "the task's box");
    }

    /// Removes a task by its cross.
    pub fn remove(&mut self, task: usize) {
        self.0.click_nth("checklist-remove", task, "the task's cross");
    }

    /// The tasks, top to bottom.
    pub fn expect(&mut self, tasks: &[&str], says: &str) {
        self.0.expect(says, |tree| words(tree) == tasks);
    }

    /// Which tasks are ticked, top to bottom.
    pub fn expect_ticked(&mut self, ticked: &[bool], says: &str) {
        self.0.expect(says, |tree| {
            let boxes: Vec<bool> = tree.all("checklist-check").into_iter().map(is_on).collect();
            boxes == ticked
        });
    }

    fn take(&mut self, task: usize) {
        self.0.click_nth("checklist-text", task, "the task");
        self.0
            .expect("the task has the keyboard", |tree| tree.has_focus("checklist-text"));
    }
}

fn words(tree: &Tree) -> Vec<String> {
    let rows = tree.all("checklist-text").into_iter();
    rows.map(|row| Node::value(row).unwrap_or_default().to_owned()).collect()
}
