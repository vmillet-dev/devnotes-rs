//! What a person does with the application, area by area. Each method waits until the window can
//! take its act and until it has taken it: a journey never waits on its own.

mod gate;
mod notes;

pub use gate::Gate;
pub use notes::Notes;

use std::path::Path;
use std::time::Instant;

use egui::accesskit::{Node, Rect};
use egui::{Event, Modifiers, PointerButton, Pos2};
use tempfile::TempDir;

use crate::current_step;
use crate::driver::{Driver, PATIENCE, Tree, middle};

/// DevNotes as a person has it in front of them, on a profile of the journey's own.
pub struct App {
    driver: Driver,
    /// The profile and the terminal's lines: gone once the application is.
    room: TempDir,
}

impl App {
    /// DevNotes launched for the first time: nothing on the disk, the gate on the screen.
    pub fn first_launch(journey: &'static str) -> Self {
        let room = TempDir::new().expect("a directory of the journey's own");
        let profile = room.path().join("profile");
        std::fs::create_dir(&profile).expect("the profile's directory is made");
        let driver = Driver::launch(journey, profile, terminal(room.path()), Vec::new());
        App { driver, room }
    }

    /// The gate, where a library is made or opened.
    pub fn gate(&mut self) -> Gate<'_> {
        Gate(self)
    }

    /// The notes area: its rail, its header and its cards.
    pub fn notes(&mut self) -> Notes<'_> {
        Notes(self)
    }

    /// Quits and starts DevNotes again, as a person closing it and coming back: the gate asks.
    pub fn relaunch(&mut self) {
        self.driver.hand_over(Some("quit"));
        self.driver.ended();
        self.driver.start_again();
    }

    /// Quits DevNotes, once the journey is over.
    pub fn quit(mut self) {
        self.driver.hand_over(Some("quit"));
        self.driver.ended();
    }

    /// The window as it stands, kept beside the journey's other captures.
    pub fn capture(&mut self, name: &str) {
        self.driver.capture(name);
    }

    /// DevNotes was launched without a line in the terminal. Said of Linux alone, where it is
    /// launched from one often enough for its lines to be read as faults.
    pub fn expect_silent_terminal(&mut self, says: &str) {
        let wrote = std::fs::read_to_string(terminal(self.room.path())).unwrap_or_default();
        // Mesa's pair about DRI3 is Xvfb's, which has none: no desktop's X server lacks it.
        let fault = wrote
            .lines()
            .any(|line| !(line.starts_with("libEGL warning:") && line.contains("DRI3")));
        assert!(!cfg!(target_os = "linux") || !fault, "{}: {says}\n{wrote}", current_step());
    }

    // What the areas are made of. Each failure says, in the step it stops, what the person would
    // have seen.

    pub(crate) fn tree(&mut self) -> Tree {
        self.driver.tree()
    }

    /// Reads the screen until `holds` is true of it: answers arrive from the core frames later.
    pub(crate) fn expect(&mut self, says: &str, holds: impl Fn(&Tree) -> bool) {
        self.seen(says, |tree| holds(tree).then_some(()));
    }

    /// What `find` finds on the screen, once it does. No pause between reads: each one renders a
    /// frame.
    fn seen<T>(&mut self, says: &str, find: impl Fn(&Tree) -> Option<T>) -> T {
        let until = Instant::now() + PATIENCE;
        loop {
            let tree = self.tree();
            if let Some(found) = find(&tree) {
                return found;
            }
            assert!(
                Instant::now() < until,
                "« {} »: {says} — still not so after {PATIENCE:?}; the keyboard is {}",
                current_step(),
                tree.keyboard()
            );
        }
    }

    /// Where a control stands, once it holds still: a node joins the tree a frame before it has a
    /// place, and one still moving would be clicked where it no longer is.
    fn place(&mut self, name: &str, find: impl Fn(&Tree) -> Option<Rect>) -> Rect {
        let says = format!("{name} is on the screen");
        loop {
            let first = self.seen(&says, &find);
            if find(&self.tree()) == Some(first) {
                return first;
            }
        }
    }

    pub(crate) fn click(&mut self, id: &str, name: &str) {
        self.click_where(id, name, |_| true);
    }

    /// The first `id` that `which` picks, in reading order.
    pub(crate) fn click_where(&mut self, id: &str, name: &str, which: impl Fn(&Node) -> bool) {
        let bounds = self
            .place(name, |tree| tree.all(id).into_iter().filter(|node| which(node)).find_map(Node::bounds));
        self.click_at(middle(bounds), PointerButton::Primary);
    }

    fn click_at(&mut self, pos: Pos2, button: PointerButton) {
        let press = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.driver.apply(vec![Event::PointerMoved(pos)]);
        self.driver.apply(vec![press(true)]);
        self.driver.apply(vec![press(false)]);
    }

    /// Clicks a field, then types into it once it holds the keyboard. ⚠️ A click can land in a
    /// frame that drops it: clicked again until the focus moves, a few frames apart — two at once
    /// would be a double click.
    pub(crate) fn fill(&mut self, id: &str, name: &str, text: &str) {
        self.take_keyboard(id, name);
        self.type_text(text);
    }

    pub(crate) fn take_keyboard(&mut self, id: &str, name: &str) {
        let until = Instant::now() + PATIENCE;
        loop {
            self.click(id, name);
            if (0..5).any(|_| self.tree().has_focus(id)) {
                return;
            }
            assert!(Instant::now() < until, "« {} »: {name} never took the keyboard", current_step());
        }
    }

    pub(crate) fn type_text(&mut self, text: &str) {
        self.driver.apply(vec![Event::Text(text.to_owned())]);
    }
}

fn terminal(room: &Path) -> std::path::PathBuf {
    room.join("terminal.txt")
}
