//! What the areas are made of: a control found by its id, waited for, acted on. A failure says, in
//! the step it stops, what the person would have seen: each act takes the control's name for it.

use std::time::{Duration, Instant};

use egui::accesskit::{Node, Rect};
use egui::{Event, Key, Modifiers, PointerButton, Pos2};

use super::{App, Shortcut};
use crate::current_step;
use crate::driver::{PATIENCE, Tree, middle};

/// A toast's cross.
const DISMISS: &str = "status-dismiss";
/// How far down a card the middle of its title's band is, in points.
const CARD_BAND: f32 = 14.0;
/// Clicks closer than this are one gesture to egui.
const DOUBLE_CLICK: Duration = Duration::from_millis(300);

impl App {
    pub(super) fn tree(&mut self) -> Tree {
        self.driver.tree()
    }

    /// Reads the screen until `holds` is true of it: answers arrive from the core frames later.
    pub(super) fn until(&mut self, says: &str, holds: impl Fn(&Tree) -> bool) {
        self.seen(says, |tree| holds(tree).then_some(()));
    }

    /// What the screen shows once egui has nothing left to draw: for what must not be there.
    pub(super) fn at_rest(&mut self, says: &str, holds: impl Fn(&Tree) -> bool) {
        self.driver.settle();
        assert!(holds(&self.tree()), "« {} »: {says}", current_step());
    }

    /// What `find` finds on the screen, once it does. No pause between reads: each one renders a
    /// frame.
    pub(super) fn seen<T>(&mut self, says: &str, find: impl Fn(&Tree) -> Option<T>) -> T {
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
    pub(super) fn place(&mut self, name: &str, find: impl Fn(&Tree) -> Option<Rect>) -> Rect {
        let says = format!("{name} is on the screen");
        let until = Instant::now() + PATIENCE;
        loop {
            let first = self.seen(&says, &find);
            if find(&self.tree()) == Some(first) {
                return first;
            }
            assert!(Instant::now() < until, "« {} »: {name} never holds still", current_step());
        }
    }

    pub(super) fn click(&mut self, id: &str, name: &str) {
        self.click_where(id, name, |_| true);
    }

    /// The first `id` that `which` picks, in reading order.
    pub(super) fn click_where(&mut self, id: &str, name: &str, which: impl Fn(&Node) -> bool) {
        self.click_nth_where(id, 0, name, which);
    }

    /// The `n`th `id` in reading order, counting from 0.
    pub(super) fn click_nth(&mut self, id: &str, n: usize, name: &str) {
        self.click_nth_where(id, n, name, |_| true);
    }

    /// The `n`th `id` that `which` picks, in reading order, counting from 0.
    pub(super) fn click_nth_where(&mut self, id: &str, n: usize, name: &str, which: impl Fn(&Node) -> bool) {
        let bounds = self.place(name, |tree| {
            let picked = tree.all(id).into_iter().filter(|node| which(node)).nth(n);
            picked.and_then(Node::bounds).filter(|bounds| tree.in_window(*bounds))
        });
        if id != DISMISS && self.uncover(bounds) {
            return self.click_nth_where(id, n, name, which);
        }
        self.click_at(middle(bounds), PointerButton::Primary);
    }

    /// The first click on a button that asks before it acts: its name changes to ask for the
    /// second. The `n`th wearing `id`, in reading order, counting from 0.
    pub(super) fn arm_nth(&mut self, id: &str, n: usize, name: &str) {
        let before = self.seen(&format!("{name} is on the screen"), |tree| tree.texts(id).get(n).cloned());
        self.click_nth(id, n, name);
        self.until(&format!("{name} asks for a second click"), |tree| {
            tree.texts(id).get(n).is_some_and(|now| *now != before)
        });
    }

    /// Both clicks of a button that asks before it acts: the second once the first has armed it.
    pub(super) fn click_twice(&mut self, id: &str, name: &str) {
        self.arm_nth(id, 0, name);
        self.click(id, &format!("{name}, again"));
    }

    /// Takes a toast standing over a place off the screen: whether one was.
    fn uncover(&mut self, place: Rect) -> bool {
        let tree = self.tree();
        let bounds = |id| tree.all(id).into_iter().filter_map(Node::bounds);
        let mut toasts = bounds("status-toast").zip(bounds(DISMISS));
        let Some(at) = toasts.position(|(words, cross)| covers(words, cross, middle(place))) else {
            return false;
        };
        self.dismiss_toast(at);
        true
    }

    /// Takes the `n`th toast off the screen, if it is still there. The pointer stands over it
    /// first, which stops its time: one that went by itself between a read and the click would
    /// leave the click waiting for a cross that never comes back.
    pub(super) fn dismiss_toast(&mut self, n: usize) {
        let Some(toast) = self.tree().all("status-toast").into_iter().filter_map(Node::bounds).nth(n) else {
            return;
        };
        self.move_over(toast);
        let shown = self.tree().count(DISMISS);
        if shown <= n {
            return;
        }
        self.click_nth(DISMISS, n, "the toast's cross");
        self.until("the toast goes", |tree| tree.count(DISMISS) < shown);
    }

    /// A place by its top: a todo list's card is mostly the boxes of its items, and a drawing can end
    /// under the view.
    pub(super) fn click_top(&mut self, place: Rect) {
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let band = Pos2::new(middle(place).x, place.y0 as f32 + CARD_BAND);
        self.click_at(band, PointerButton::Primary);
    }

    fn click_at(&mut self, pos: Pos2, button: PointerButton) {
        self.driver.apply(vec![Event::PointerMoved(pos)]);
        self.driver.apply(vec![press(pos, button, true)]);
        self.driver.apply(vec![press(pos, button, false)]);
        self.clicked = Some(Instant::now());
    }

    /// The `n`th `id` clicked with a key held, Ctrl or Shift.
    pub(super) fn click_holding(&mut self, held: Modifiers, id: &str, n: usize, name: &str) {
        self.hold(held);
        self.click_nth(id, n, name);
        self.hold(Modifiers::NONE);
    }

    /// Holds a key down, or lets it go.
    pub(super) fn hold(&mut self, held: Modifiers) {
        self.driver.apply(vec![Event::ModifiersChanged(held)]);
    }

    /// The right button, on a control.
    pub(super) fn right_click(&mut self, id: &str, name: &str) {
        let bounds = self.place(name, |tree| tree.find(id).and_then(Node::bounds));
        self.click_at(middle(bounds), PointerButton::Secondary);
    }

    /// The middle button, on the `n`th `id` in reading order, counting from 0.
    pub(super) fn middle_click_nth(&mut self, id: &str, n: usize, name: &str) {
        let bounds = self.place(name, |tree| tree.all(id).get(n).and_then(|node| node.bounds()));
        self.click_at(middle(bounds), PointerButton::Middle);
    }

    /// A press and a release elsewhere, the pointer moved half way between: what a gesture needs to
    /// tell a drag from a click.
    pub(super) fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = PointerButton::Primary;
        self.driver.apply(vec![Event::PointerMoved(from)]);
        self.driver.apply(vec![press(from, button, true)]);
        self.driver.apply(vec![Event::PointerMoved(from + (to - from) / 2.0)]);
        self.driver.apply(vec![Event::PointerMoved(to)]);
        self.driver.apply(vec![press(to, button, false)]);
        self.clicked = Some(Instant::now());
    }

    /// A control dragged by so much.
    pub(super) fn drag_by(&mut self, id: &str, name: &str, by: egui::Vec2) {
        let from = middle(self.place(name, |tree| tree.find(id).and_then(Node::bounds)));
        self.drag(from, from + by);
    }

    /// Two clicks, sent together so that they are one double click however slowly the window draws.
    /// ⚠️ A click just before makes egui count three, wherever it was: they wait their turn.
    pub(super) fn double_click(&mut self, pos: Pos2) {
        while self.clicked.is_some_and(|at| at.elapsed() < DOUBLE_CLICK) {
            self.tree();
        }
        let click = || [true, false].map(|down| press(pos, PointerButton::Primary, down));
        self.driver.apply(vec![Event::PointerMoved(pos)]);
        self.driver.apply([click(), click()].concat());
        self.clicked = Some(Instant::now());
    }

    /// The pointer over a control, once it is shown.
    pub(super) fn hover(&mut self, id: &str, name: &str) {
        let bounds = self.place(name, |tree| tree.find(id).and_then(Node::bounds));
        self.move_over(bounds);
    }

    /// The pointer over a place: what a card shows on hover.
    pub(super) fn move_over(&mut self, bounds: Rect) {
        self.driver.apply(vec![Event::PointerMoved(middle(bounds))]);
    }

    /// Clicks a field, then types at the end of what it holds.
    pub(super) fn fill(&mut self, id: &str, name: &str, text: &str) {
        self.take_keyboard(id, name);
        self.type_text(text);
    }

    /// As `fill`, the `n`th field wearing `id`, in reading order, counting from 0.
    pub(super) fn fill_nth(&mut self, id: &str, n: usize, name: &str, text: &str) {
        self.take_nth_keyboard(id, n, name);
        self.type_text(text);
    }

    /// Types over what a field holds. ⚠️ Not by a second click, which selects a word only within
    /// the double click's delay: the machine's speed.
    pub(super) fn replace(&mut self, id: &str, name: &str, text: &str) {
        self.take_keyboard(id, name);
        self.press(Shortcut::SelectAll);
        self.type_text(text);
    }

    /// Clicks a field, then waits for it to hold the keyboard: what is typed a frame early goes
    /// nowhere.
    pub(super) fn take_keyboard(&mut self, id: &str, name: &str) {
        self.take_nth_keyboard(id, 0, name);
    }

    /// Clicked again, aimed anew, while it does not hold the keyboard: a panel that grows under the
    /// field — the gate's update offer arriving — moves it after it was aimed at.
    fn take_nth_keyboard(&mut self, id: &str, n: usize, name: &str) {
        let until = Instant::now() + PATIENCE;
        loop {
            self.click_nth(id, n, name);
            if (0..20).any(|_| self.tree().nth_has_focus(id, n)) {
                return;
            }
            let keyboard = self.tree().keyboard();
            assert!(
                Instant::now() < until,
                "« {} »: {name} never holds the keyboard; the keyboard is {keyboard}",
                current_step()
            );
        }
    }

    /// Takes the keyboard to a control by Tab.
    pub(super) fn tab_to(&mut self, id: &str, label: &str, name: &str) {
        for _ in 0..80 {
            self.press(Shortcut::Tab);
            let tree = self.tree();
            if tree.has_focus(id) && tree.focused_says() == label {
                return;
            }
        }
        panic!("« {} »: Tab never reached {name}", current_step());
    }

    /// A key pressed and released at its place on the keyboard.
    pub(super) fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.key_printed(key, key, modifiers);
    }

    /// As `key`, `printed` being what the layout prints on the key that stands at `place`.
    pub(super) fn key_printed(&mut self, printed: Key, place: Key, modifiers: Modifiers) {
        let physical_key = Some(place);
        let event = |pressed| Event::Key { key: printed, physical_key, pressed, repeat: false, modifiers };
        self.driver.apply(vec![event(true)]);
        self.driver.apply(vec![event(false)]);
    }

    /// Scrolls `within` down until `find` finds its place, back from the top past its end: a list
    /// draws only what is in view.
    pub(super) fn scroll_to(
        &mut self,
        within: &str,
        name: &str,
        find: impl Fn(&Tree) -> Option<Rect>,
    ) -> Rect {
        for notch in 0..60 {
            let tree = self.tree();
            let room = tree.find(within).and_then(Node::bounds);
            let in_view =
                |place: Rect| room.is_none_or(|room| place.y0 >= room.y0 && place.y1 <= room.y1 + 1.0);
            if find(&tree).is_some_and(in_view) {
                break;
            }
            // The first reads are the core's to answer.
            match notch {
                0..5 => {}
                _ if notch % 20 == 19 => self.wheel(within, 100_000.0),
                _ => self.wheel(within, -120.0),
            }
        }
        self.place(name, find)
    }

    /// Scrolls `within` until a control stands above `foot`: a panel draws what lies past its edge
    /// too, where no click reaches it.
    pub(super) fn reach(&mut self, within: &str, (id, name): (&str, &str), foot: &str) {
        self.until(&format!("{name} is on the screen"), |tree| tree.has(id));
        for _ in 0..60 {
            let tree = self.tree();
            let place = |id| tree.find(id).and_then(Node::bounds);
            let above = place(id).zip(place(foot)).is_some_and(|(target, foot)| target.y1 < foot.y0);
            if above {
                return;
            }
            self.wheel(within, -120.0);
        }
    }

    /// The wheel over `within`, in points: down is negative.
    pub(super) fn wheel(&mut self, within: &str, points: f32) {
        let Some(bounds) = self.tree().find(within).and_then(Node::bounds) else {
            return;
        };
        self.driver.apply(vec![
            Event::PointerMoved(middle(bounds)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, points),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]);
        self.driver.settle();
    }
}

/// Whether a toast, from its words to its cross and the margin around them, stands over a point.
fn covers(words: Rect, cross: Rect, at: Pos2) -> bool {
    const MARGIN: f64 = 40.0;
    let (x, y) = (f64::from(at.x), f64::from(at.y));
    let high = words.y0.min(cross.y0) - MARGIN / 2.0..words.y1.max(cross.y1) + MARGIN / 2.0;
    (words.x0 - MARGIN..cross.x1 + MARGIN).contains(&x) && high.contains(&y)
}

fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE }
}
