use egui::accesskit::Node;

use super::{App, Screen, Shortcut};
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
        self.0.until("a new row takes the keyboard", |tree| {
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

    fn take(&mut self, task: usize) {
        self.0.click_nth("checklist-text", task, "the task");
        self.0
            .until("the task has the keyboard", |tree| tree.has_focus("checklist-text"));
    }
}

fn words(tree: &Tree) -> Vec<String> {
    let rows = tree.all("checklist-text").into_iter();
    rows.map(|row| Node::value(row).unwrap_or_default().to_owned()).collect()
}

impl Screen {
    /// The tasks of the list open, top to bottom.
    pub fn tasks(&self) -> Vec<String> {
        words(&self.0)
    }

    /// Which tasks of the list open are ticked, top to bottom.
    pub fn ticked_tasks(&self) -> Vec<bool> {
        self.0.all("checklist-check").into_iter().map(is_on).collect()
    }
}
