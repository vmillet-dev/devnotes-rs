//! The end-to-end driver: launches the `e2e` flavour of `devnotes` on a profile of
//! its own and drives it like a person, through egui's inspection protocol. It knows of the
//! application only what its AccessKit tree shows, and finds a control by its `author_id`.
//!
//! The flavour is built apart, so that no other build overwrites it:
//! `cargo build -p app --features e2e --target-dir target/e2e`.

mod server;

pub use server::{serve, serve_socket};

use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use egui::accesskit::{Node, NodeId, TreeUpdate};
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_inspection::protocol::{self, Request, Response};

/// How long a condition may take to come true.
const PATIENCE: Duration = Duration::from_secs(30);

/// One window at a time: the tests of a file run side by side, and a window another covers stops
/// painting under xvfb.
static ONE_WINDOW: Mutex<()> = Mutex::new(());

/// A test value, never anyone's phrase.
pub const PASSPHRASE: &str = "correct horse battery staple";

/// Where the flavour is, unless `DEVNOTES_E2E_BIN` says otherwise.
fn binary() -> PathBuf {
    if let Some(path) = std::env::var_os("DEVNOTES_E2E_BIN") {
        return PathBuf::from(path);
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let binary = workspace.join(format!(
        "target/e2e/debug/devnotes{}",
        std::env::consts::EXE_SUFFIX
    ));
    assert!(
        binary.exists(),
        "no e2e flavour at {}: cargo build -p app --features e2e --target-dir target/e2e",
        binary.display()
    );
    binary
}

/// Captures and what a failed scenario leaves behind, unless `DEVNOTES_E2E_OUTPUT` says
/// otherwise.
fn output() -> PathBuf {
    std::env::var_os("DEVNOTES_E2E_OUTPUT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/e2e/scenarios"),
        PathBuf::from,
    )
}

/// One step of a scenario, named in the output so that a failure says where it stopped.
pub fn step(name: &str, run: impl FnOnce()) {
    eprintln!("▶ {name}");
    run();
}

/// What the window shows at one frame.
pub struct Tree {
    nodes: Vec<(NodeId, Node)>,
    focus: Option<NodeId>,
}

impl Tree {
    pub fn find(&self, author_id: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.author_id() == Some(author_id))
    }

    /// The control that has the focus, as a failure names it.
    pub fn focused(&self) -> String {
        let node = self
            .nodes
            .iter()
            .find(|(id, _)| Some(*id) == self.focus)
            .map(|(_, node)| node);
        match node {
            Some(node) => format!(
                "{} ({:?} {:?})",
                node.author_id().unwrap_or("no author_id"),
                node.role(),
                node.label().unwrap_or_default()
            ),
            None => "nothing".to_owned(),
        }
    }

    pub fn has(&self, author_id: &str) -> bool {
        self.find(author_id).is_some()
    }

    pub fn count(&self, author_id: &str) -> usize {
        self.all(author_id).len()
    }

    /// Every node wearing `author_id`, in reading order: top to bottom, then left to right.
    pub fn all(&self, author_id: &str) -> Vec<&Node> {
        let mut found: Vec<&Node> = self
            .nodes
            .iter()
            .map(|(_, node)| node)
            .filter(|node| node.author_id() == Some(author_id))
            .collect();
        // The tree is in no order of its own.
        found.sort_by(|a, b| top(a).total_cmp(&top(b)).then(left(a).total_cmp(&left(b))));
        found
    }

    /// What each of them says, as [`Self::text`] does.
    pub fn texts(&self, author_id: &str) -> Vec<String> {
        self.all(author_id)
            .into_iter()
            .map(|node| node.label().or(node.value()).unwrap_or_default().to_owned())
            .collect()
    }

    /// Whether any node says `words`, read with plain spaces: a tool's answer is one of many.
    pub fn mentions(&self, words: &str) -> bool {
        let plain = |text: &str| text.replace([' ', ' '], " ");
        self.nodes.iter().any(|(_, node)| {
            [node.label(), node.value()]
                .into_iter()
                .flatten()
                .any(|text| plain(text).contains(words))
        })
    }

    /// What a node says: its name, or its value for a node that has no name.
    pub fn text(&self, author_id: &str) -> Option<String> {
        let node = self.find(author_id)?;
        node.label().or(node.value()).map(str::to_owned)
    }
}

fn top(node: &Node) -> f64 {
    node.bounds().map_or(f64::INFINITY, |bounds| bounds.y0)
}

fn left(node: &Node) -> f64 {
    node.bounds().map_or(f64::INFINITY, |bounds| bounds.x0)
}

/// The application, running on `profile`: a real process, a real window.
pub struct App {
    scenario: &'static str,
    profile: PathBuf,
    child: Child,
    stream: TcpStream,
    _alone: MutexGuard<'static, ()>,
}

impl App {
    /// Launches the flavour on `profile` and waits until it answers.
    pub fn launch(scenario: &'static str, profile: &Path) -> Self {
        Self::start(scenario, profile, Command::new(binary()))
    }

    /// As `launch`, every file dialog answering `dialog`: no driver reaches the system's.
    pub fn launch_answering(scenario: &'static str, profile: &Path, dialog: &Path) -> Self {
        let mut command = Command::new(binary());
        command.env(platform::dialog::E2E_DIALOG, dialog);
        Self::start(scenario, profile, command)
    }

    /// As `launch`, on the session bus at `address`: the one a scenario serves itself.
    pub fn launch_on_bus(scenario: &'static str, profile: &Path, address: &str) -> Self {
        let mut command = Command::new(binary());
        command.env("DBUS_SESSION_BUS_ADDRESS", address);
        Self::start(scenario, profile, command)
    }

    /// As `launch`, what the process writes on stderr — a terminal's — kept in `terminal`. A
    /// file and not a pipe: what was written before a frame is there once the frame is.
    pub fn launch_writing_to(scenario: &'static str, profile: &Path, terminal: &Path) -> Self {
        let mut command = Command::new(binary());
        command.stderr(std::fs::File::create(terminal).expect("the terminal's file is created"));
        Self::start(scenario, profile, command)
    }

    fn start(scenario: &'static str, profile: &Path, mut command: Command) -> Self {
        let alone = ONE_WINDOW
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let port = free_port();
        let mut child = command
            .arg("--profile")
            .arg(profile)
            .env(
                egui_inspection::INSPECTION_ENV_VAR,
                format!("127.0.0.1:{port}"),
            )
            .stdout(Stdio::null())
            .spawn()
            .expect("the e2e flavour starts");
        let stream = connect(port, &mut child);
        App {
            scenario,
            profile: profile.to_path_buf(),
            child,
            stream,
            _alone: alone,
        }
    }

    /// The process, for what is read from outside it.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// A second launch on the same profile asking for `action`: it hands it to this one and
    /// exits, as the global shortcut's will.
    pub fn act(&mut self, action: &str) {
        self.hand_over(Some(action));
        self.ask(&Request::Settle { max_steps: 10 });
    }

    /// As `act`, for an action that puts the window out of sight. macOS minimises it, and a
    /// minimised window paints nothing: the frame waited for is answered « not painting » there,
    /// which says the action was done, the window away and its process alive.
    pub fn act_hiding(&mut self, action: &str) {
        self.hand_over(Some(action));
        let request = Request::Settle { max_steps: 10 };
        match exchange(&mut self.stream, &request) {
            Ok(Response::Error { message })
                if cfg!(target_os = "macos") && message.contains("not painting") => {}
            Ok(Response::Error { message }) => {
                panic!("the application refused {request:?}: {message}")
            }
            Ok(_) => {}
            Err(error) => panic!("the application stopped answering {request:?}: {error}"),
        }
    }

    /// A second launch asking for nothing, as the menu's entry starts one: the window comes back.
    pub fn launch_again(&mut self) {
        self.hand_over(None);
        self.ask(&Request::Settle { max_steps: 10 });
    }

    /// A second launch asking for `action`, after which the process ends by itself.
    pub fn ends_on(self, action: &str) {
        self.hand_over(Some(action));
        self.ended();
    }

    /// Whether the process still runs: a window out of sight is not an application gone.
    pub fn running(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_none()
    }

    fn hand_over(&self, action: Option<&str>) {
        let mut command = Command::new(binary());
        command.arg("--profile").arg(&self.profile);
        if let Some(action) = action {
            command.arg("--action").arg(action);
        }
        let status = command
            .stdout(Stdio::null())
            .status()
            .expect("the second launch runs");
        assert!(
            status.success(),
            "the second launch could not hand over {action:?}"
        );
    }

    /// Closes the window as `Quit` does, waits for the process to end, and launches it again on
    /// the same profile: what a person closing and reopening the application sees.
    #[must_use]
    pub fn relaunch(self) -> Self {
        let scenario = self.scenario;
        let profile = self.profile.clone();
        self.quit();
        App::launch(scenario, &profile)
    }

    /// `Quit` with requests left with changes, the question answered without saving them.
    pub fn quit_discarding(mut self) {
        self.act("quit");
        self.click("http-leave-discard");
        self.ended();
    }

    /// As `relaunch`, for a scenario that leaves requests with changes.
    #[must_use]
    pub fn relaunch_discarding(self) -> Self {
        let scenario = self.scenario;
        let profile = self.profile.clone();
        self.quit_discarding();
        App::launch(scenario, &profile)
    }

    /// Waits for the process to end by itself, its queue drained: a quit answered in the window.
    pub fn ended(mut self) {
        let ended = self.child.wait().expect("the application ends");
        assert!(ended.success(), "the application ended with {ended}");
    }

    /// Asks for `Quit` from a second launch, the way a global shortcut would, and waits for the
    /// process to end, its queue drained.
    pub fn quit(mut self) {
        let asked = Command::new(binary())
            .arg("--profile")
            .arg(&self.profile)
            .args(["--action", "quit"])
            .status()
            .expect("a second launch starts");
        assert!(asked.success(), "the running instance heard no quit");
        let ended = self.child.wait().expect("the application ends");
        assert!(ended.success(), "the application ended with {ended}");
    }

    pub fn tree(&mut self) -> Tree {
        match self.ask(&Request::GetTree) {
            Response::Tree { accesskit, .. } => match accesskit {
                Some(TreeUpdate { nodes, focus, .. }) => Tree {
                    nodes,
                    focus: Some(focus),
                },
                None => Tree {
                    nodes: Vec::new(),
                    focus: None,
                },
            },
            other => panic!("a tree was asked, {other:?} came back"),
        }
    }

    /// Reads the tree until `holds` is true of it: answers arrive from the core frames later.
    /// No `Settle` between reads: each read renders a frame, and a frame costs up to 300 ms on
    /// WARP.
    pub fn eventually(&mut self, what: &str, holds: impl Fn(&Tree) -> bool) {
        let until = Instant::now() + PATIENCE;
        loop {
            let tree = self.tree();
            if holds(&tree) {
                return;
            }
            assert!(
                Instant::now() < until,
                "{what}: still not true after {PATIENCE:?}; the focus is on {}",
                tree.focused()
            );
        }
    }

    pub fn wait_for(&mut self, author_id: &str) {
        self.eventually(&format!("{author_id} is shown"), |tree| tree.has(author_id));
    }

    pub fn has(&mut self, author_id: &str) -> bool {
        self.ask(&Request::Settle { max_steps: 10 });
        self.tree().has(author_id)
    }

    /// Clicks the middle of a control, once it is shown.
    pub fn click(&mut self, author_id: &str) {
        self.click_where(author_id, |_| true);
    }

    /// Clicks the first `author_id` that `which` picks, once it is shown: a row of a list, by
    /// what the user named it. ⚠️ Shown means placed, and still: a node joins the tree a frame
    /// before it has bounds, and a card just written was clicked in that frame; one still moving
    /// (a menu opening, a list settling) was clicked where it no longer was. So the place is the
    /// same in two reads in a row.
    pub fn click_where(&mut self, author_id: &str, which: impl Fn(&Node) -> bool) {
        self.click_with(author_id, PointerButton::Primary, which);
    }

    /// As `click_where`, with another button: the middle one closes a tab.
    pub fn click_with(
        &mut self,
        author_id: &str,
        button: PointerButton,
        which: impl Fn(&Node) -> bool,
    ) {
        let until = Instant::now() + PATIENCE;
        let mut last = None;
        let bounds = loop {
            let tree = self.tree();
            let placed = tree
                .all(author_id)
                .into_iter()
                .find_map(|node| node.bounds().filter(|_| which(node)));
            if let Some(bounds) = placed
                && last == Some(bounds)
            {
                break bounds;
            }
            last = placed;
            assert!(
                Instant::now() < until,
                "{author_id} is shown: still not true after {PATIENCE:?}; the focus is on {}",
                tree.focused()
            );
        };
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let pos = Pos2::new(
            f64::midpoint(bounds.x0, bounds.x1) as f32,
            f64::midpoint(bounds.y0, bounds.y1) as f32,
        );
        let press = |pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.apply(vec![Event::PointerMoved(pos)]);
        self.apply(vec![press(true)]);
        self.apply(vec![press(false)]);
    }

    /// Two clicks at `at`, in points from the control's corner, sent together: one double click
    /// however slowly the window paints.
    pub fn double_click_in(&mut self, author_id: &str, at: (f32, f32)) {
        self.wait_for(author_id);
        let bounds = self
            .tree()
            .find(author_id)
            .and_then(Node::bounds)
            .unwrap_or_else(|| panic!("{author_id} has no place on screen"));
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let pos = Pos2::new(bounds.x0 as f32, bounds.y0 as f32) + at.into();
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.apply(vec![Event::PointerMoved(pos)]);
        self.apply(vec![press(true), press(false), press(true), press(false)]);
    }

    /// Ctrl+C as the window delivers it: a copy, not a key.
    pub fn copy(&mut self) {
        self.apply(vec![Event::Copy]);
    }

    /// Until the system's clipboard holds text that `holds` accepts.
    pub fn clipboard_holds(&mut self, what: &str, holds: impl Fn(&str) -> bool) {
        use platform::clipboard::Clipboard;
        let until = Instant::now() + PATIENCE;
        loop {
            let held = platform::clipboard::System.text().unwrap_or_default();
            if holds(&held) {
                return;
            }
            assert!(
                Instant::now() < until,
                "{what}: still not true after {PATIENCE:?}; the clipboard holds {held:?}"
            );
            // A frame between two reads.
            let _ = self.tree();
        }
    }

    /// A press at `from` and a release at `to`, in points from the control's corner.
    pub fn drag_in(&mut self, author_id: &str, from: (f32, f32), to: (f32, f32)) {
        self.wait_for(author_id);
        let bounds = self
            .tree()
            .find(author_id)
            .and_then(Node::bounds)
            .unwrap_or_else(|| panic!("{author_id} has no place on screen"));
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let corner = Pos2::new(bounds.x0 as f32, bounds.y0 as f32);
        let (from, to) = (corner + from.into(), corner + to.into());
        self.drag(from, to, PointerButton::Primary);
    }

    /// A press at `from` and a release at `to`, in points on the window, the pointer moved
    /// half way between: what a gesture needs to tell a drag from a click.
    pub fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.apply(vec![Event::PointerMoved(from)]);
        self.apply(vec![press(from, true)]);
        self.apply(vec![Event::PointerMoved(from + (to - from) / 2.0)]);
        self.apply(vec![Event::PointerMoved(to)]);
        self.apply(vec![press(to, false)]);
    }

    /// The pointer over the first `author_id` in reading order, once it is shown: what a card
    /// shows on hover.
    pub fn hover(&mut self, author_id: &str) {
        self.hover_nth(author_id, 0);
    }

    /// The pointer over the `n`th `author_id` in reading order, counting from 0.
    pub fn hover_nth(&mut self, author_id: &str, n: usize) {
        self.eventually(&format!("{author_id} #{n} is shown"), |tree| {
            tree.count(author_id) > n
        });
        let tree = self.tree();
        let bounds = tree
            .all(author_id)
            .get(n)
            .and_then(|node| node.bounds())
            .unwrap_or_else(|| panic!("{author_id} has no place on screen"));
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let pos = Pos2::new(
            f64::midpoint(bounds.x0, bounds.x1) as f32,
            f64::midpoint(bounds.y0, bounds.y1) as f32,
        );
        self.apply(vec![Event::PointerMoved(pos)]);
    }

    /// Clicks the `n`th `author_id` from the top, counting from 0: a choice among several whose
    /// words are the system's language.
    pub fn click_nth(&mut self, author_id: &str, n: usize) {
        self.eventually(&format!("{author_id} #{n} is shown"), |tree| {
            tree.count(author_id) > n
        });
        let tree = self.tree();
        let target = tree.all(author_id)[n];
        let label = target.label().map(str::to_owned);
        let at = top(target);
        self.click_where(author_id, |node| {
            node.label().map(str::to_owned) == label && (top(node) - at).abs() < 0.5
        });
    }

    /// Through the gate of a blank profile: the phrase twice, and the library opens.
    pub fn create_library(&mut self) {
        self.fill("vault-passphrase", PASSPHRASE);
        self.fill("vault-confirmation", PASSPHRASE);
        self.click("vault-submit");
        self.wait_for("area-notes");
    }

    /// Scrolls `within` down until `author_id` is drawn: a list draws only what is in view.
    pub fn scroll_to(&mut self, within: &str, author_id: &str) {
        self.wait_for(within);
        for _ in 0..40 {
            if self.has(author_id) {
                return;
            }
            if !self.wheel(within) {
                break;
            }
        }
        self.wait_for(author_id);
    }

    /// One notch down over `within`; `false` when nothing of that name is drawn.
    pub fn wheel(&mut self, within: &str) -> bool {
        let Some(bounds) = self.tree().find(within).and_then(Node::bounds) else {
            return false;
        };
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let pos = Pos2::new(
            f64::midpoint(bounds.x0, bounds.x1) as f32,
            f64::midpoint(bounds.y0, bounds.y1) as f32,
        );
        self.apply(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -240.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]);
        true
    }

    /// Scrolls `within` down until `author_id` stands above `under`: a panel draws what lies past
    /// its edge too, clipped, where no click reaches it.
    pub fn scroll_above(&mut self, within: &str, author_id: &str, under: &str) {
        self.wait_for(author_id);
        for _ in 0..40 {
            let tree = self.tree();
            let place = |id| tree.find(id).and_then(Node::bounds);
            let (Some(target), Some(limit)) = (place(author_id), place(under)) else {
                break;
            };
            if target.y1 < limit.y0 {
                return;
            }
            let Some(bounds) = place(within) else {
                break;
            };
            #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
            let pos = Pos2::new(
                f64::midpoint(bounds.x0, bounds.x1) as f32,
                f64::midpoint(bounds.y0, bounds.y1) as f32,
            );
            self.apply(vec![
                Event::PointerMoved(pos),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                },
            ]);
            self.ask(&Request::Settle { max_steps: 10 });
        }
        panic!("{author_id} never came above {under}");
    }

    /// Until `author_id` stands in the same place on two frames: a wheel's scroll glides, and a
    /// click aimed at where it was lands on something else.
    pub fn at_rest(&mut self, author_id: &str) {
        let place = |app: &mut Self| {
            let tree = app.tree();
            tree.find(author_id)
                .and_then(Node::bounds)
                .map(|bounds| (bounds.x0, bounds.y0))
        };
        let until = Instant::now() + PATIENCE;
        let mut last = place(self);
        loop {
            self.ask(&Request::Settle { max_steps: 10 });
            let now = place(self);
            if now.is_some() && now == last {
                return;
            }
            assert!(Instant::now() < until, "{author_id} never came to rest");
            last = now;
        }
    }

    /// Back to the top of `within`: rows out of view are not drawn, so not counted.
    pub fn scroll_top(&mut self, within: &str) {
        self.wait_for(within);
        let Some(bounds) = self.tree().find(within).and_then(Node::bounds) else {
            return;
        };
        #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
        let pos = Pos2::new(
            f64::midpoint(bounds.x0, bounds.x1) as f32,
            f64::midpoint(bounds.y0, bounds.y1) as f32,
        );
        self.apply(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, 100_000.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Modifiers::NONE,
            },
        ]);
        self.ask(&Request::Settle { max_steps: 10 });
    }

    /// Types into the control that has the focus.
    pub fn type_text(&mut self, text: &str) {
        self.apply(vec![Event::Text(text.to_owned())]);
    }

    /// What the clipboard would hand the control that has the focus, as the window delivers it.
    pub fn paste(&mut self, text: &str) {
        self.apply(vec![Event::Paste(text.to_owned())]);
    }

    /// Clicks a field, then types into it once it holds the focus: text typed a frame early
    /// goes nowhere, as a passphrase lost on a slow first launch.
    /// ⚠️ A click can land in a frame that drops it: clicked again until the focus moves. The gate
    /// moves down when its libraries are listed: a click aimed before lands beside the field,
    /// whose focus comes back by itself, and the phrase is typed into nothing.
    pub fn fill(&mut self, author_id: &str, text: &str) {
        if author_id == "vault-passphrase" {
            self.wait_for("vault-library");
            self.at_rest(author_id);
        }
        let until = Instant::now() + PATIENCE;
        'clicked: loop {
            self.click(author_id);
            // A few frames, each read renders one: a second click at once would be a double.
            for _ in 0..5 {
                let tree = self.tree();
                if tree.focused().starts_with(author_id) {
                    break 'clicked;
                }
                assert!(
                    Instant::now() < until,
                    "{author_id} never took the focus; it is on {}",
                    tree.focused()
                );
            }
        }
        self.type_text(text);
    }

    /// A key pressed and released at its place: the area keys read the position, not the letter.
    pub fn press(&mut self, key: Key, modifiers: Modifiers) {
        self.press_laid_out(key, key, modifiers);
    }

    /// A key of another layout than QWERTY: `typed` printed on it, standing where `at` does on
    /// QWERTY (AZERTY's Q is at A).
    pub fn press_laid_out(&mut self, typed: Key, at: Key, modifiers: Modifiers) {
        let event = |pressed| Event::Key {
            key: typed,
            physical_key: Some(at),
            pressed,
            repeat: false,
            modifiers,
        };
        self.apply(vec![event(true)]);
        self.apply(vec![event(false)]);
    }

    /// The window's inside, in points.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.ask(&Request::Resize { width, height });
        self.ask(&Request::Settle { max_steps: 10 });
    }

    /// The window as it stands, as `<output>/<scenario>/<name>.png`.
    pub fn capture(&mut self, name: &str) -> PathBuf {
        let png = match self.ask(&Request::GetScreenshot {
            pixels_per_point: Some(1.0),
        }) {
            Response::Screenshot(png) => png,
            other => panic!("a capture was asked, {other:?} came back"),
        };
        let directory = output().join(self.scenario);
        std::fs::create_dir_all(&directory).expect("the capture directory is made");
        let path = directory.join(format!("{name}.png"));
        std::fs::write(&path, png.bytes).expect("the capture is written");
        path
    }

    fn apply(&mut self, events: Vec<Event>) {
        self.ask(&Request::ApplyEvents { events });
    }

    fn ask(&mut self, request: &Request) -> Response {
        match exchange(&mut self.stream, request) {
            Ok(Response::Error { message }) => {
                panic!("the application refused {request:?}: {message}")
            }
            Ok(response) => response,
            Err(error) => panic!("the application stopped answering {request:?}: {error}"),
        }
    }
}

/// A failed scenario leaves its last screen and the application's log beside its captures.
impl Drop for App {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let directory = output().join(self.scenario);
            let _ = std::fs::create_dir_all(&directory);
            let screen = Request::GetScreenshot {
                pixels_per_point: Some(1.0),
            };
            if let Ok(Response::Screenshot(png)) = exchange(&mut self.stream, &screen) {
                let _ = std::fs::write(directory.join("failure.png"), png.bytes);
            }
            keep_logs(&self.profile.join("logs"), &directory);
        }
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn exchange(stream: &mut TcpStream, request: &Request) -> std::io::Result<Response> {
    protocol::write_message(&mut *stream, request)?;
    protocol::read_message(&mut *stream)
}

fn keep_logs(logs: &Path, into: &Path) {
    let Ok(entries) = std::fs::read_dir(logs) else {
        return;
    };
    for entry in entries.flatten() {
        let _ = std::fs::copy(entry.path(), into.join(entry.file_name()));
    }
}

/// A port nobody listens on now: the system's choice, given back for the application to take.
fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a local port is free");
    listener.local_addr().expect("the port is known").port()
}

/// The port opens once the window and its adapter exist, half a second on Windows.
fn connect(port: u16, child: &mut Child) -> TcpStream {
    let until = Instant::now() + PATIENCE;
    loop {
        if let Some(status) = child.try_wait().expect("the application is there") {
            panic!("the application ended before it answered: {status}");
        }
        if let Ok(mut stream) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
            let version = protocol::read_handshake(&mut stream).expect("an inspection handshake");
            assert_eq!(version, protocol::PROTOCOL_VERSION, "another protocol");
            return stream;
        }
        assert!(
            Instant::now() < until,
            "the application never opened its port"
        );
        std::thread::yield_now();
    }
}
