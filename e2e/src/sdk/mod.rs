//! What a person does with the application, area by area. Each method waits until the window can
//! take its act and until it has taken it: a journey never waits on its own.

mod act;
mod attachments;
mod board;
mod calc;
mod clipboard;
mod code;
mod disk;
mod drawing;
mod editor;
mod environments;
mod fields;
mod files;
mod filters;
mod gate;
mod help;
mod history;
mod http;
mod json;
mod libraries;
mod notes;
mod palette;
mod prefs;
mod rail;
mod request;
mod response;
mod rich;
mod runner;
mod screen;
mod security;
mod selection;
mod sends;
mod shortcut;
mod socket;
mod tags;
mod todo;
mod tools;
mod transfer;
mod trash;
mod tray;
mod window;

pub use attachments::Attachments;
pub use board::{Board, Place};
pub use calc::Calc;
pub use clipboard::Clipboard;
pub use code::Code;
pub use disk::Disk;
pub use drawing::{Drawing, Spot, Tool};
pub use editor::{Editor, OpenNote};
pub use egui::Key;
pub use environments::Environments;
pub use fields::Fields;
pub use files::Files;
pub use filters::{FilterMenu, Filters, GroupBy, SortBy};
pub use gate::{Gate, GateView};
pub use help::{Help, VERSION};
pub use history::History;
pub use http::Http;
pub use json::{Json, JsonView};
pub use libraries::Libraries;
pub use notes::{Card, Kind, Named, Notes, QuickFilter, Sample};
pub use palette::Palette;
pub use prefs::{CardKey, DefaultKind, Density, Indent, Language, Page, Prefs, Switch, Theme};
pub use rail::Rail;
pub use request::{Auth, Body, Method, OpenRequest, Request, Script, VariableCard};
pub use response::{Answer, BodyView, Part, Response};
pub use rich::{DrawingSize, Presentation, Rich, RichTool};
pub use runner::{Run, Runner};
pub use screen::Screen;
use screen::figure;
pub use security::Security;
pub use selection::Selection;
pub use sends::Sends;
pub use shortcut::Shortcut;
pub use socket::Socket;
pub use tags::Tags;
pub use todo::Todo;
pub use tools::{Copied, Given, Tools};
pub use transfer::{Export, Transfer};
pub use trash::Trash;
pub use tray::{Tray, TrayEntry};
pub use window::{Area, Window};

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Event, Modifiers};
use tempfile::TempDir;

use crate::driver::Driver;
use crate::{PASSPHRASE, current_step, server};

/// The application as a person has it in front of them, on a profile of the journey's own.
pub struct App {
    driver: Driver,
    /// The profile, the person's files and the terminal's lines: gone once the application is.
    room: TempDir,
    /// When the last click was.
    clicked: Option<Instant>,
    /// How many times the window had gone out of sight before it last did.
    put_away: u32,
    /// The journey widened the window: a launch again does too, the system having fitted it to its
    /// screen.
    wide: bool,
    /// Every launch's gate offers the version the journey published, until it is silenced.
    offers_an_update: bool,
    /// The bus the tray is served on.
    #[cfg(target_os = "linux")]
    session: Option<tray::linux::Session>,
}

/// What a person asks of the application from anywhere, by a key of the whole machine. A second
/// launch stands for the key, which no driver presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    Palette,
    NewNote,
    PasteFromClipboard,
}

impl App {
    /// The application launched for the first time: nothing on the disk, the gate on the screen.
    pub fn first_launch(journey: &'static str) -> Self {
        Self::launch(journey, Vec::new())
    }

    /// The application with its library made and open on its sample notes: where a journey starts.
    pub fn open(journey: &'static str) -> Self {
        Self::launch(journey, Vec::new()).with_a_library()
    }

    /// As `open`, a new version published on a server of the journey's own.
    pub fn open_before_an_update(journey: &'static str) -> Self {
        let served = server::publish_update();
        let mut app = Self::launch(journey, vec![(platform::updater::E2E_UPDATES, served.into())]);
        app.offers_an_update = true;
        app.with_a_library()
    }

    /// As `open`, the tray on a bus of the journey's own under Linux.
    pub fn open_with_a_tray(journey: &'static str) -> Self {
        #[cfg(target_os = "linux")]
        {
            let session = tray::linux::Session::start();
            let bus = vec![("DBUS_SESSION_BUS_ADDRESS", session.address.clone().into())];
            let mut app = Self::launch(journey, bus);
            app.session = Some(session);
            app.with_a_library()
        }
        #[cfg(not(target_os = "linux"))]
        Self::open(journey)
    }

    /// The application launched on a profile that outlives it, for a measure: the gate on the
    /// screen.
    pub fn launch_on(profile: &Path) -> Self {
        Self::start("measure", room(), profile.to_owned(), Vec::new())
    }

    fn launch(journey: &'static str, set: Vec<(&'static str, OsString)>) -> Self {
        let room = room();
        let profile = room.path().join("profile");
        std::fs::create_dir(&profile).expect("the journey's profile is made");
        Self::start(journey, room, profile, set)
    }

    fn start(
        journey: &'static str,
        room: TempDir,
        profile: PathBuf,
        mut set: Vec<(&'static str, OsString)>,
    ) -> Self {
        set.push((platform::dialog::E2E_DIALOG, files::answer(room.path()).into()));
        let driver = Driver::launch(journey, profile, terminal(room.path()), set);
        App {
            driver,
            room,
            clicked: None,
            put_away: 0,
            wide: false,
            offers_an_update: false,
            #[cfg(target_os = "linux")]
            session: None,
        }
    }

    fn with_a_library(mut self) -> Self {
        self.gate().create_library(PASSPHRASE);
        self.notes().expect_samples("the sample notes are on the screen");
        self
    }

    /// The gate, where a library is made or opened.
    pub fn gate(&mut self) -> Gate<'_> {
        Gate(self)
    }

    /// The notes area: its rail, its header and its cards.
    pub fn notes(&mut self) -> Notes<'_> {
        Notes(self)
    }

    /// The rail of the notes: its spaces and their folders.
    pub fn rail(&mut self) -> Rail<'_> {
        Rail(self)
    }

    /// The board of the space shown.
    pub fn board(&mut self) -> Board<'_> {
        Board(self)
    }

    /// The header's filters, and the order of the cards.
    pub fn filters(&mut self) -> Filters<'_> {
        Filters(self)
    }

    /// The cards ticked together.
    pub fn selection(&mut self) -> Selection<'_> {
        Selection(self)
    }

    /// The manager of the library's tags.
    pub fn tags(&mut self) -> Tags<'_> {
        Tags(self)
    }

    /// The note open.
    pub fn editor(&mut self) -> Editor<'_> {
        Editor(self)
    }

    /// The Note open, written formatted.
    pub fn rich(&mut self) -> Rich<'_> {
        Rich(self)
    }

    /// The Note open, presented.
    pub fn presentation(&mut self) -> Presentation<'_> {
        Presentation(self)
    }

    /// The todo list open.
    pub fn todo(&mut self) -> Todo<'_> {
        Todo(self)
    }

    /// The calculation open.
    pub fn calc(&mut self) -> Calc<'_> {
        Calc(self)
    }

    /// The drawing open.
    pub fn drawing(&mut self) -> Drawing<'_> {
        Drawing(self)
    }

    /// The files attached to the note open.
    pub fn attachments(&mut self) -> Attachments<'_> {
        Attachments(self)
    }

    /// The versions of the note open.
    pub fn history(&mut self) -> History<'_> {
        History(self)
    }

    /// The trash's panel.
    pub fn trash(&mut self) -> Trash<'_> {
        Trash(self)
    }

    /// The JSON snippet open, explored.
    pub fn json(&mut self) -> Json<'_> {
        Json(self)
    }

    /// The form that asks for a snippet's fields.
    pub fn fields(&mut self) -> Fields<'_> {
        Fields(self)
    }

    /// The tools area.
    pub fn tools(&mut self) -> Tools<'_> {
        Tools(self)
    }

    /// The HTTP area.
    pub fn http(&mut self) -> Http<'_> {
        Http(self)
    }

    /// The request open.
    pub fn request(&mut self) -> Request<'_> {
        Request(self)
    }

    /// The answer under the request open.
    pub fn response(&mut self) -> Response<'_> {
        Response(self)
    }

    /// The WebSocket open.
    pub fn socket(&mut self) -> Socket<'_> {
        Socket(self)
    }

    /// The environments requests are sent with.
    pub fn environments(&mut self) -> Environments<'_> {
        Environments(self)
    }

    /// The request open, written as code.
    pub fn code(&mut self) -> Code<'_> {
        Code(self)
    }

    /// The history of what was sent.
    pub fn sends(&mut self) -> Sends<'_> {
        Sends(self)
    }

    /// A collection's run.
    pub fn runner(&mut self) -> Runner<'_> {
        Runner(self)
    }

    /// A server on this machine that answers the journey's requests: its address.
    pub fn serve_api(&mut self) -> String {
        format!("http://127.0.0.1:{}", server::serve())
    }

    /// A WebSocket server on this machine that sends each text back: its address.
    pub fn serve_socket(&mut self) -> String {
        format!("ws://127.0.0.1:{}", server::serve_socket())
    }

    /// The libraries of the profile.
    pub fn libraries(&mut self) -> Libraries<'_> {
        Libraries(self)
    }

    /// What leaves the library and what comes in.
    pub fn transfer(&mut self) -> Transfer<'_> {
        Transfer(self)
    }

    /// The library's passphrase and its copies.
    pub fn security(&mut self) -> Security<'_> {
        Security(self)
    }

    /// The preferences.
    pub fn prefs(&mut self) -> Prefs<'_> {
        Prefs(self)
    }

    /// The *About* menu and what it opens.
    pub fn help(&mut self) -> Help<'_> {
        Help(self)
    }

    /// The palette.
    pub fn palette(&mut self) -> Palette<'_> {
        Palette(self)
    }

    /// The icon in the system's tray.
    pub fn tray(&mut self) -> Tray<'_> {
        Tray(self)
    }

    /// The window itself.
    pub fn window(&mut self) -> Window<'_> {
        Window(self)
    }

    /// The system's clipboard.
    pub fn clipboard(&mut self) -> Clipboard<'_> {
        Clipboard(self)
    }

    /// The person's own files, and what they answer to the file dialogs.
    pub fn files(&mut self) -> Files<'_> {
        Files(self)
    }

    /// What the application leaves on the disk, read from outside.
    pub fn disk(&mut self) -> Disk<'_> {
        Disk(self)
    }

    /// Presses a shortcut.
    pub fn press(&mut self, shortcut: Shortcut) {
        let (key, modifiers) = shortcut.keys();
        self.key(key, modifiers);
    }

    /// Presses a shortcut on a keyboard of another layout: its keys stand where they do on QWERTY,
    /// another character printed on them.
    pub fn press_on_another_layout(&mut self, shortcut: Shortcut) {
        let (place, modifiers) = shortcut.keys();
        self.key_printed(Key::Semicolon, place, modifiers);
    }

    /// Asks for something from anywhere on the machine, the window in sight or not.
    pub fn press_global(&mut self, global: Global) {
        self.driver.hand_over(Some(match global {
            Global::Palette => "palette",
            Global::NewNote => "new-note",
            Global::PasteFromClipboard => "capture",
        }));
        self.driver.settle();
    }

    /// The application ends by itself, everything written; started again, its library is unlocked.
    pub fn start_after_the_end(&mut self) {
        self.driver.ended();
        self.start_again();
        self.gate().unlock(PASSPHRASE);
    }

    /// Types a text where the keyboard is.
    pub fn type_text(&mut self, text: &str) {
        self.driver.apply(vec![Event::Text(text.to_owned())]);
    }

    /// Pastes a text where the keyboard is, as the window delivers it.
    pub fn paste(&mut self, text: &str) {
        self.driver.apply(vec![Event::Paste(text.to_owned())]);
    }

    /// Copies what is selected, as the window delivers Ctrl+C.
    pub fn copy(&mut self) {
        self.driver.apply(vec![Event::Copy]);
    }

    /// Quits and starts the application again, as a person closing it and coming back: the gate
    /// asks.
    pub fn relaunch(&mut self) {
        self.driver.hand_over(Some("quit"));
        self.driver.ended();
        self.start_again();
    }

    /// As `relaunch`, through the gate with the journey's phrase.
    pub fn relaunch_and_unlock(&mut self) {
        self.relaunch();
        self.gate().unlock(PASSPHRASE);
    }

    /// Takes the banner that says what went wrong off the screen, by its cross.
    pub fn dismiss_banner(&mut self) {
        self.click("error-dismiss", "the banner's cross");
        self.expect(|s| !s.banner(), "the banner goes");
    }

    /// Quits, reads the disk while the application is closed, and starts it again: the gate asks.
    pub fn while_closed(&mut self, read: impl FnOnce(&mut Disk<'_>)) {
        self.driver.hand_over(Some("quit"));
        self.driver.ended();
        read(&mut self.disk());
        self.start_again();
    }

    /// The application ends without a word, as in a crash, and is started again: the gate asks.
    pub fn crash_and_launch_again(&mut self) {
        self.driver.kill();
        self.start_again();
        self.until("the gate lists its libraries", |tree| tree.has("vault-library"));
    }

    /// Quits, has the library's database damaged while the application is closed, and starts it
    /// again.
    pub fn relaunch_damaged(&mut self) {
        self.driver.hand_over(Some("quit"));
        self.driver.ended();
        files::damage_library(self.profile());
        self.driver.start_again();
    }

    /// *File → Quit*, clicked again as it asks, and the application ends.
    pub fn quit_from_the_menu(mut self) {
        self.click("file-menu", "the « File » menu");
        self.click_twice("file-quit", "« Quit »");
        self.ended();
    }

    /// Quits the application, once the journey is over.
    pub fn quit(mut self) {
        self.driver.hand_over(Some("quit"));
        self.driver.ended();
    }

    /// The window as it stands, kept beside the journey's other captures.
    pub fn capture(&mut self, name: &str) {
        self.driver.capture(name);
    }

    /// The number the system knows the running process by.
    pub fn process(&self) -> u32 {
        self.driver.process()
    }

    /// The application was launched without a line in the terminal. Said of Linux alone, where it
    /// is launched from one often enough for its lines to be read as faults.
    pub fn expect_silent_terminal(&mut self, says: &str) {
        let wrote = std::fs::read_to_string(terminal(self.room.path())).unwrap_or_default();
        // Mesa's pair about DRI3 is Xvfb's, which has none: no desktop's X server lacks it.
        let fault = wrote
            .lines()
            .any(|line| !(line.starts_with("libEGL warning:") && line.contains("DRI3")));
        assert!(!cfg!(target_os = "linux") || !fault, "« {} »: {says}\n{wrote}", current_step());
    }

    fn start_again(&mut self) {
        self.driver.start_again();
        if self.wide {
            self.window().widen();
        }
    }

    /// The application started a second time while it runs: the window comes back on the screen.
    fn launch_again(&mut self) {
        self.driver.hand_over(None);
        self.driver.settle();
    }

    /// Waits for the application to end by itself, everything written.
    fn ended(&mut self) {
        self.driver.ended();
    }

    fn profile(&self) -> &Path {
        self.driver.profile()
    }
}

/// A directory of the journey's own, the person's files in it.
fn room() -> TempDir {
    let room = TempDir::new().expect("a directory of the journey's own");
    std::fs::create_dir(room.path().join("files")).expect("the person's directory is made");
    room
}

fn terminal(room: &Path) -> PathBuf {
    room.join("terminal.txt")
}
