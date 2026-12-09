//! The driver under the SDK: launches the `e2e` flavour of the application and speaks egui's
//! inspection protocol to it. It knows of the application only what its `AccessKit` tree shows, and
//! finds a control by its `author_id`.

use std::ffi::OsString;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use egui::accesskit::{Node, NodeId, Rect, Role, Toggled, TreeUpdate};
use egui::{Event, Pos2};
use egui_inspection::protocol::{self, Request, Response};

/// How long a condition may take to come true.
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

/// Where the flavour is, unless `DEVNOTES_E2E_BIN` says otherwise.
fn binary() -> PathBuf {
    if let Some(path) = std::env::var_os("DEVNOTES_E2E_BIN") {
        return PathBuf::from(path);
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let binary = workspace.join(format!("target/e2e/debug/{}{}", brand::SLUG, std::env::consts::EXE_SUFFIX));
    assert!(
        binary.exists(),
        "no e2e flavour at {}: cargo build -p app --features e2e --target-dir target/e2e",
        binary.display()
    );
    binary
}

/// Captures and what a failed journey leaves behind, unless `DEVNOTES_E2E_OUTPUT` says otherwise.
fn output() -> PathBuf {
    std::env::var_os("DEVNOTES_E2E_OUTPUT")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/e2e/scenarios"), PathBuf::from)
}

/// What the window shows at one frame.
pub(crate) struct Tree {
    nodes: Vec<(NodeId, Node)>,
    focus: Option<NodeId>,
}

impl Tree {
    pub(crate) fn find(&self, id: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.author_id() == Some(id))
    }

    pub(crate) fn has(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// Every node wearing `id`, in reading order: top to bottom, then left to right. The tree is in
    /// no order of its own.
    pub(crate) fn all(&self, id: &str) -> Vec<&Node> {
        let mut found: Vec<&Node> = self
            .nodes
            .iter()
            .map(|(_, node)| node)
            .filter(|node| node.author_id() == Some(id))
            .collect();
        found.sort_by(|a, b| top(a).total_cmp(&top(b)).then(left(a).total_cmp(&left(b))));
        found
    }

    /// The ids on the screen that begin so: a list's rows, each wearing its own.
    pub(crate) fn all_starting(&self, start: &str) -> Vec<&str> {
        let ids = self.nodes.iter().filter_map(|(_, node)| node.author_id());
        ids.filter(|id| id.starts_with(start)).collect()
    }

    /// The nodes whose ids begin so, in no order: a list's rows, each wearing its own.
    pub(crate) fn starting(&self, start: &str) -> Vec<&Node> {
        let nodes = self.nodes.iter().map(|(_, node)| node);
        nodes
            .filter(|node| node.author_id().is_some_and(|id| id.starts_with(start)))
            .collect()
    }

    /// The node whose id begins so and that says `name`.
    pub(crate) fn named(&self, start: &str, name: &str) -> Option<&Node> {
        let mut nodes = self.nodes.iter().map(|(_, node)| node);
        nodes.find(|node| node.author_id().is_some_and(|id| id.starts_with(start)) && said(node) == name)
    }

    /// What each node wearing `id` says, in reading order.
    pub(crate) fn texts(&self, id: &str) -> Vec<String> {
        self.all(id).into_iter().map(said).collect()
    }

    pub(crate) fn count(&self, id: &str) -> usize {
        self.all(id).len()
    }

    /// Whether anything on the screen says `words`.
    pub(crate) fn mentions(&self, words: &str) -> bool {
        let said = self.nodes.iter().flat_map(|(_, node)| [node.label(), node.value()]);
        said.flatten().any(|text| text.contains(words))
    }

    /// What says exactly `words`.
    pub(crate) fn saying(&self, words: &str) -> Option<&Node> {
        self.nodes.iter().map(|(_, node)| node).find(|node| said(node) == words)
    }

    /// Every text inside a place, in no order.
    pub(crate) fn texts_within(&self, place: Rect) -> Vec<String> {
        let inside = self.nodes.iter().map(|(_, node)| node).filter(|node| within(node, place));
        inside
            .flat_map(|node| [node.label(), node.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    /// What a node says: its name, or its value when it has no name.
    pub(crate) fn text(&self, id: &str) -> Option<String> {
        self.find(id).map(said)
    }

    /// Whether the middle of a place is inside the window, where it can be clicked.
    pub(crate) fn in_window(&self, place: Rect) -> bool {
        let window = self.nodes.iter().find(|(_, node)| node.role() == Role::Window);
        let Some(window) = window.and_then(|(_, node)| node.bounds()) else {
            return true;
        };
        let at = middle(place);
        let inside = |x: f32, from: f64, to: f64| (from..to).contains(&f64::from(x));
        inside(at.x, window.x0, window.x1) && inside(at.y, window.y0, window.y1)
    }

    pub(crate) fn is_disabled(&self, id: &str) -> bool {
        self.find(id).is_some_and(Node::is_disabled)
    }

    pub(crate) fn is_on(&self, id: &str) -> bool {
        self.find(id).is_some_and(is_on)
    }

    pub(crate) fn has_focus(&self, id: &str) -> bool {
        self.focused().is_some_and(|node| node.author_id() == Some(id))
    }

    /// Whether the `n`th control wearing `id` has the keyboard, in reading order.
    pub(crate) fn nth_has_focus(&self, id: &str, n: usize) -> bool {
        let nth = self.all(id).get(n).copied();
        nth.zip(self.focused()).is_some_and(|(nth, focused)| std::ptr::eq(nth, focused))
    }

    /// Whether a field that takes text has the keyboard: there, Esc leaves the field.
    pub(crate) fn typing(&self) -> bool {
        self.focused()
            .is_some_and(|node| matches!(node.role(), Role::TextInput | Role::MultilineTextInput))
    }

    /// What the control that has the keyboard says.
    pub(crate) fn focused_says(&self) -> String {
        self.focused().map(said).unwrap_or_default()
    }

    /// Where the keyboard is, as a failure says it.
    pub(crate) fn keyboard(&self) -> String {
        match self.focused() {
            Some(node) => format!("on « {} » ({:?})", said(node), node.role()),
            None => "nowhere".to_owned(),
        }
    }

    fn focused(&self) -> Option<&Node> {
        self.nodes.iter().find(|(id, _)| Some(*id) == self.focus).map(|(_, node)| node)
    }
}

pub(crate) fn said(node: &Node) -> String {
    node.label().or(node.value()).unwrap_or_default().to_owned()
}

/// Whether a node stands inside a place: a control of a card, a card of a zone.
pub(crate) fn within(node: &Node, place: Rect) -> bool {
    node.bounds().is_some_and(|bounds| {
        bounds.x0 >= place.x0 - 1.0
            && bounds.x1 <= place.x1 + 1.0
            && bounds.y0 >= place.y0 - 1.0
            && bounds.y1 <= place.y1 + 1.0
    })
}

pub(crate) fn is_on(node: &Node) -> bool {
    node.toggled() == Some(Toggled::True)
}

pub(crate) fn top(node: &Node) -> f64 {
    node.bounds().map_or(f64::INFINITY, |bounds| bounds.y0)
}

pub(crate) fn left(node: &Node) -> f64 {
    node.bounds().map_or(f64::INFINITY, |bounds| bounds.x0)
}

/// The middle of a control, in points on the window.
pub(crate) fn middle(bounds: Rect) -> Pos2 {
    #[expect(clippy::cast_possible_truncation, reason = "points on a screen")]
    Pos2::new(f64::midpoint(bounds.x0, bounds.x1) as f32, f64::midpoint(bounds.y0, bounds.y1) as f32)
}

/// The application, running: a real process, a real window.
pub(crate) struct Driver {
    journey: &'static str,
    profile: PathBuf,
    terminal: PathBuf,
    set: Vec<(&'static str, OsString)>,
    child: Child,
    stream: TcpStream,
}

impl Driver {
    /// Launches the flavour on `profile` and waits until it answers. What it writes on stderr — a
    /// terminal's — goes to `terminal`: a file and not a pipe, where what was written before a
    /// frame is once the frame is.
    pub(crate) fn launch(
        journey: &'static str,
        profile: PathBuf,
        terminal: PathBuf,
        set: Vec<(&'static str, OsString)>,
    ) -> Self {
        let (child, stream) = start(&profile, &terminal, &set);
        Driver { journey, profile, terminal, set, child, stream }
    }

    /// Launches it again, on the same profile, once it has ended.
    pub(crate) fn start_again(&mut self) {
        (self.child, self.stream) = start(&self.profile, &self.terminal, &self.set);
    }

    /// Waits for the process to end by itself, its queue drained.
    pub(crate) fn ended(&mut self) {
        let ended = self.child.wait().expect("the application ends");
        assert!(ended.success(), "the application ended with {ended}");
    }

    /// Ends the process at once, as a crash does: nothing is written on the way out.
    pub(crate) fn kill(&mut self) {
        self.child.kill().expect("the application is killed");
        let _ = self.child.wait();
    }

    /// A second launch on the same profile, asking for `action`: it hands it over and exits.
    pub(crate) fn hand_over(&self, action: Option<&str>) {
        let mut command = Command::new(binary());
        command.arg("--profile").arg(&self.profile);
        if let Some(action) = action {
            command.arg("--action").arg(action);
        }
        let status = command.stdout(Stdio::null()).status().expect("the second launch runs");
        assert!(status.success(), "the second launch could not hand over {action:?}");
    }

    pub(crate) fn process(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn tree(&mut self) -> Tree {
        match self.ask(&Request::GetTree) {
            Response::Tree { accesskit: Some(TreeUpdate { nodes, focus, .. }), .. } => {
                Tree { nodes, focus: Some(focus) }
            }
            Response::Tree { .. } => Tree { nodes: Vec::new(), focus: None },
            other => panic!("a tree was asked, {other:?} came back"),
        }
    }

    /// Until egui has nothing left to draw: not until the core has answered.
    pub(crate) fn settle(&mut self) {
        self.ask(&Request::Settle { max_steps: 10 });
    }

    /// Until what puts the window out of sight is done. A minimised window paints nothing, as one
    /// closed to the tray on macOS: the frame waited for is answered « not painting », which says
    /// the window is away and its process alive.
    pub(crate) fn settle_out_of_sight(&mut self) {
        match exchange(&mut self.stream, &Request::Settle { max_steps: 10 }) {
            Ok(Response::Error { message }) if message.contains("not painting") => {}
            Ok(Response::Error { message }) => panic!("the application refused to wait: {message}"),
            Ok(_) => {}
            Err(error) => panic!("the application stopped answering: {error}"),
        }
    }

    pub(crate) fn apply(&mut self, events: Vec<Event>) {
        self.ask(&Request::ApplyEvents { events });
    }

    /// The window's inside, in points.
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.ask(&Request::Resize { width, height });
        self.settle();
    }

    /// The directory of the profile the application runs on.
    pub(crate) fn profile(&self) -> &Path {
        &self.profile
    }

    /// The window as it stands, as `<output>/<journey>/<name>.png`.
    pub(crate) fn capture(&mut self, name: &str) {
        match self.ask(&Request::GetScreenshot { pixels_per_point: Some(1.0) }) {
            Response::Screenshot(png) => self.leave(&format!("{name}.png"), &png.bytes),
            other => panic!("a capture was asked, {other:?} came back"),
        }
    }

    fn leave(&self, name: &str, bytes: &[u8]) {
        let directory = output().join(self.journey);
        std::fs::create_dir_all(&directory).expect("the output directory is made");
        std::fs::write(directory.join(name), bytes).expect("the file is written");
    }

    fn ask(&mut self, request: &Request) -> Response {
        match exchange(&mut self.stream, request) {
            Ok(Response::Error { message }) => {
                panic!("the application refused {request:?}: {message}")
            }
            Ok(response) => response,
            Err(error) => {
                panic!("the application stopped answering {request:?} (waited up to {PATIENCE:?}): {error}")
            }
        }
    }
}

/// A failed journey leaves its last screen, the application's log and its terminal's lines.
impl Drop for Driver {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let screen = Request::GetScreenshot { pixels_per_point: Some(1.0) };
            if let Ok(Response::Screenshot(png)) = exchange(&mut self.stream, &screen) {
                self.leave("failure.png", &png.bytes);
            }
            let logs = std::fs::read_dir(self.profile.join("logs"));
            let kept = logs.into_iter().flatten().flatten().map(|entry| entry.path());
            for file in kept.chain([self.terminal.clone()]) {
                let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if let Ok(bytes) = std::fs::read(&file) {
                    self.leave(&name, &bytes);
                }
            }
        }
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn start(profile: &Path, terminal: &Path, set: &[(&'static str, OsString)]) -> (Child, TcpStream) {
    let port = free_port();
    let said = std::fs::File::create(terminal).expect("the terminal's file is created");
    let mut child = Command::new(binary())
        .arg("--profile")
        .arg(profile)
        .env(egui_inspection::INSPECTION_ENV_VAR, format!("127.0.0.1:{port}"))
        .envs(set.iter().map(|(name, value)| (name, value)))
        .stdout(Stdio::null())
        .stderr(said)
        .spawn()
        .expect("the e2e flavour starts");
    let stream = connect(port, &mut child);
    (child, stream)
}

/// The port opens once the window and its adapter exist, half a second on Windows.
fn connect(port: u16, child: &mut Child) -> TcpStream {
    let until = Instant::now() + PATIENCE;
    loop {
        if let Some(status) = child.try_wait().expect("the application is there") {
            panic!("the application ended before it answered: {status}");
        }
        if let Ok(mut stream) = TcpStream::connect((Ipv4Addr::LOCALHOST, port)) {
            // A window that stops drawing answers nothing: without this, the journey waits until
            // the job is cancelled, and leaves neither its screen nor its log.
            stream.set_read_timeout(Some(PATIENCE)).expect("the socket takes a timeout");
            let version = protocol::read_handshake(&mut stream).expect("an inspection handshake");
            assert_eq!(version, protocol::PROTOCOL_VERSION, "another protocol");
            return stream;
        }
        assert!(Instant::now() < until, "the application never opened its port");
        std::thread::yield_now();
    }
}

/// A port nobody listens on now: the system's choice, given back for the application to take.
fn free_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a local port is free");
    listener.local_addr().expect("the port is known").port()
}

fn exchange(stream: &mut TcpStream, request: &Request) -> std::io::Result<Response> {
    protocol::write_message(&mut *stream, request)?;
    protocol::read_message(&mut *stream)
}
