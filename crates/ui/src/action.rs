//! What drawing asks for, applied at the end of the frame (D13): drawing reads a
//! screen's state and pushes actions; the state changes only in `AppState::apply`. Keys, menus,
//! the palette, the tray and a second launch all speak this one language.

use crate::state::Area;
use crate::theme::Appearance;

#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
pub enum Action {
    App(AppAction),
    Gate(crate::gate::Action),
    Notes(crate::notes::Action),
    Http(crate::http::Action),
    Tools(crate::tools::Action),
    Menu(crate::titlebar::Action),
    Palette(crate::palette::Asked),
    Global(GlobalAction),
}

impl Action {
    /// What the person did, by the names of the variants alone (`Notes::Editor::Close`): never
    /// the payload, which may be a title, a body, a URL or a field's value. ⚠️ Never `{:?}`.
    pub fn name(&self) -> String {
        let mut path: Vec<&'static str> = vec![self.into()];
        match self {
            Self::App(action) => {
                path.push(action.into());
                if let AppAction::Window(ask) = action {
                    path.push(ask.into());
                }
            }
            Self::Gate(action) => path.push(action.into()),
            Self::Notes(action) => notes(action, &mut path),
            Self::Http(action) => http(action, &mut path),
            Self::Tools(action) => path.push(action.into()),
            Self::Menu(action) => menu(action, &mut path),
            Self::Palette(asked) => path.push(asked.into()),
            Self::Global(action) => path.push(action.into()),
        }
        path.join("::")
    }

    /// Once, as it is applied, under its number in the session.
    pub fn log(&self, number: u64, state: &crate::state::AppState) {
        let name = self.name();
        let level = if FREQUENT.contains(&name.as_str()) { log::Level::Trace } else { log::Level::Info };
        if !log::log_enabled!(target: "ui::action", level) {
            return;
        }
        let context = self.context(state);
        log::log!(target: "ui::action", level, "#{number} {name}{context}");
    }

    /// What the name leaves out, read from the state before the action applies: the note open,
    /// the card a key acts on, the selection. Ids, kinds and part names only; what is written in
    /// them is the core's line to say.
    fn context(&self, state: &crate::state::AppState) -> String {
        use crate::notes::canvas::shortcuts::CanvasKey;
        use crate::notes::{Action, Editing};
        let Self::Notes(action) = self else {
            return String::new();
        };
        match action {
            Action::NewNote(Some(kind)) | Action::Canvas(CanvasKey::New(kind)) => format!(" · {kind}"),
            Action::OpenNote(id) => format!(" · note {id}"),
            Action::Editor(Editing::Save { session, edit }) => {
                format!("{}: {}", opened(state), state.editor.saving(*session, edit))
            }
            Action::Editor(_) => opened(state),
            Action::Canvas(key) => {
                let Some(id) = state.notes_view.canvas.focused.as_deref() else {
                    return " · no card focused".to_owned();
                };
                match key {
                    CanvasKey::Trash if state.selection.armed() == Some(id) => {
                        format!(" · card {id}, deleted")
                    }
                    CanvasKey::Trash => format!(" · card {id}, armed: a second press deletes"),
                    _ => format!(" · card {id}"),
                }
            }
            Action::Batch(_) => format!(" · {} selected", state.selection.count()),
            _ => String::new(),
        }
    }
}

/// The note the editor holds: its id, or `a new note` while it is a draft, and its kind.
fn opened(state: &crate::state::AppState) -> String {
    let Some(open) = state.editor.opened() else {
        return " · no note open".to_owned();
    };
    let kind = open.note().map_or_else(String::new, |note| format!(" ({})", note.note.kind));
    match open.id() {
        Some(id) => format!(" · note {id}{kind}"),
        None => format!(" · a new note{kind}"),
    }
}

/// Sent at each key typed, or by the screen itself as it shows something: at `trace`, so that
/// the terminal reads as what the person did.
const FREQUENT: [&str; 14] = [
    "Notes::Search",
    "Notes::Trash::Search",
    "Notes::Thumbnail",
    "Notes::Picture",
    "Notes::Editor::Fields::Preview",
    "Notes::Editor::Evaluate",
    "Notes::Editor::Explore",
    "Http::Edit",
    "Http::EditSettings",
    "Http::Environments::Rows",
    "Http::Explore",
    "Http::ResponseImage",
    "Menu::Preferences::TypedCurrent",
    "Palette::Type",
];

/// A variant that carries what is asked of a part of the area is named by that too.
fn notes(action: &crate::notes::Action, path: &mut Vec<&'static str>) {
    use crate::notes::{Action, Editing};
    path.push(action.into());
    match action {
        Action::Editor(editing) => {
            path.push(editing.into());
            match editing {
                Editing::Fields(fields) => path.push(fields.into()),
                Editing::Attachment(asked) => path.push(asked.into()),
                Editing::Revisions(asked) => path.push(asked.into()),
                _ => {}
            }
        }
        Action::Board(gesture) => path.push(gesture.into()),
        Action::Canvas(key) => path.push(key.into()),
        Action::Batch(batch) => path.push(batch.into()),
        Action::Trash(trash) => path.push(trash.into()),
        Action::Tags(tags) => path.push(tags.into()),
        Action::Fill(fill) => path.push(fill.into()),
        _ => {}
    }
}

fn http(action: &crate::http::Action, path: &mut Vec<&'static str>) {
    use crate::http::Action;
    path.push(action.into());
    match action {
        Action::Write(write) => path.push(write.into()),
        Action::Environments(asked) => path.push(asked.into()),
        Action::Cookies(asked) => path.push(asked.into()),
        Action::History(asked) => path.push(asked.into()),
        Action::Code(asked) => path.push(asked.into()),
        Action::Runner(asked) => path.push(asked.into()),
        Action::Leave(asked) => path.push(asked.into()),
        _ => {}
    }
}

fn menu(action: &crate::titlebar::Action, path: &mut Vec<&'static str>) {
    use crate::titlebar::Action;
    path.push(action.into());
    match action {
        Action::Libraries(ask) => path.push(ask.into()),
        Action::Preferences(ask) => path.push(ask.into()),
        Action::Update(ask) => path.push(ask.into()),
        _ => {}
    }
}

/// The frame's: the areas, the look, the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
pub enum AppAction {
    ShowArea(Area),
    SetAppearance(Appearance),
    /// The failure of that number, as of the report.
    DismissError(u64),
    DismissStatus(u64),
    /// The library rail's width, once its edge rests.
    SetRailWidth(u16),
    /// The history list's width, once its edge rests.
    SetHistoryWidth(u16),
    /// The note editor's panel beside the cards, once its edge rests.
    SetEditorPanelWidth(u16),
    /// The library rail shown or put away: the switchers take its place.
    ToggleRail,
    /// `Ctrl+Shift+T`: the tools' search, from any area.
    SearchTools,
    /// The title bar's controls, its empty space, the window's edges.
    Window(crate::titlebar::window::Ask),
}

/// Asked from outside the window: a global shortcut, the tray, a second launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
pub enum GlobalAction {
    Capture,
    NewNote,
    /// Asked from another application: a note copied from it puts the window away again.
    Palette,
    /// Asked with the window already in front: it only opens.
    PaletteHere,
    Quit,
}

impl GlobalAction {
    pub const ALL: [Self; 5] = [Self::Capture, Self::NewNote, Self::Palette, Self::PaletteHere, Self::Quit];

    /// The name a second launch of the `e2e` flavour hands over (`--action new-note`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::NewNote => "new-note",
            Self::Palette => "palette",
            Self::PaletteHere => "palette-here",
            Self::Quit => "quit",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.name() == name)
    }
}

/// The frame's queue of actions, in the order they were pushed.
#[derive(Debug, Default)]
pub struct Actions(Vec<Action>);

impl Actions {
    pub fn push(&mut self, action: Action) {
        self.0.push(action);
    }

    pub fn drain(&mut self) -> impl Iterator<Item = Action> + '_ {
        self.0.drain(..)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use engine::notes::checklist::ChecklistItem;

    use super::*;
    use crate::notes::canvas::shortcuts::CanvasKey;
    use crate::notes::{Action as Notes, Editing, Fields};
    use crate::state::editor::{Body, Edit};
    use crate::state::held::held;
    use crate::state::http::tabs::DraftEdit;
    use crate::testing;

    #[test]
    fn each_action_is_logged_once_by_name_numbered_in_order() {
        let heard = testing::listen();
        let mut held = held(testing::unlocked());
        let before = heard.here("ui::action").len();

        for action in [
            Action::App(AppAction::ToggleRail),
            Action::Gate(crate::gate::Action::ToggleReveal),
            Action::Notes(Notes::ClearSearch),
            Action::Notes(Notes::Editor(Editing::Close)),
            Action::Http(crate::http::Action::ToggleConsole),
            Action::Tools(crate::tools::Action::SearchAsked),
            Action::Menu(crate::titlebar::Action::CloseHelp),
            Action::Global(GlobalAction::PaletteHere),
            Action::Palette(crate::palette::Asked::Type("walrus".to_owned())),
            Action::Palette(crate::palette::Asked::Close),
        ] {
            held.apply(action);
        }

        let lines = &heard.here("ui::action")[before..];
        let (numbers, said): (Vec<u64>, Vec<(log::Level, &str)>) = lines
            .iter()
            .map(|(level, text)| {
                let (number, name) = text.strip_prefix('#').unwrap().split_once(' ').unwrap();
                (number.parse::<u64>().unwrap(), (*level, name))
            })
            .unzip();
        let info = log::Level::Info;
        assert_eq!(
            said,
            [
                (info, "App::ToggleRail"),
                (info, "Gate::ToggleReveal"),
                (info, "Notes::ClearSearch"),
                (info, "Notes::Editor::Close · no note open"),
                (info, "Http::ToggleConsole"),
                (info, "Tools::SearchAsked"),
                (info, "Menu::CloseHelp"),
                (info, "Global::PaletteHere"),
                (log::Level::Trace, "Palette::Type"),
                (info, "Palette::Close"),
            ]
        );
        assert!(numbers.windows(2).all(|pair| pair[1] == pair[0] + 1), "{numbers:?}");
    }

    #[test]
    fn an_action_says_the_note_or_card_it_is_about_and_what_a_save_writes() {
        let heard = testing::listen();
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "psql").id.clone();
        let mut held = held((backend, profile));
        let before = heard.here("ui::action").len();

        held.apply(Action::Notes(Notes::OpenNote(id.clone())));
        let session = held.state.editor.opened().unwrap().session;
        let title = held.state.editor.opened().unwrap().note().unwrap().note.title.clone();
        let same = Edit { title: Some(title), ..Edit::default() };
        held.apply(Action::Notes(Notes::Editor(Editing::Save { session, edit: same })));
        let edit = Edit { body: Some(Body::Content("changed".to_owned())), ..Edit::default() };
        held.apply(Action::Notes(Notes::Editor(Editing::Save { session, edit })));
        held.apply(Action::Notes(Notes::Editor(Editing::Close)));
        held.state.notes_view.canvas.focused = Some(id.clone());
        held.apply(Action::Notes(Notes::Canvas(CanvasKey::Trash)));
        held.apply(Action::Notes(Notes::Canvas(CanvasKey::Trash)));

        let said: Vec<String> = heard.here("ui::action")[before..]
            .iter()
            .map(|(_, text)| text.split_once(' ').unwrap().1.to_owned())
            .collect();
        assert_eq!(
            said,
            [
                format!("Notes::OpenNote · note {id}"),
                format!("Notes::Editor::Save · note {id} (snippet): nothing to write"),
                format!("Notes::Editor::Save · note {id} (snippet): content"),
                format!("Notes::Editor::Close · note {id} (snippet)"),
                format!("Notes::Canvas::Trash · card {id}, armed: a second press deletes"),
                format!("Notes::Canvas::Trash · card {id}, deleted"),
            ]
        );
    }

    #[test]
    fn what_an_action_carries_is_never_logged() {
        const TITLE: &str = "sentinel-title-6c1e";
        const BODY: &str = "sentinel-body-6c1e";
        const ITEM: &str = "sentinel-item-6c1e";
        const URL: &str = "https://sentinel-url-6c1e.example";
        const VALUE: &str = "sentinel-value-6c1e";
        let heard = testing::listen();
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "psql").id.clone();
        let mut held = held((backend, profile));

        held.apply(Action::Notes(Notes::Duplicate { id: id.clone(), title: TITLE.to_owned() }));
        let item = ChecklistItem { text: ITEM.to_owned(), done: true };
        held.apply(Action::Notes(Notes::SetItems { id: id.clone(), items: vec![item] }));
        held.apply(Action::Notes(Notes::OpenNote(id)));
        let session = held.state.editor.opened().unwrap().session;
        let edit = Edit { body: Some(Body::Content(format!("{BODY} {{{{user}}}}"))), ..Edit::default() };
        held.apply(Action::Notes(Notes::Editor(Editing::Save { session, edit })));
        let values = BTreeMap::from([("user".to_owned(), VALUE.to_owned())]);
        held.apply(Action::Notes(Notes::Editor(Editing::Fields(Fields::Keep(values)))));
        held.apply(Action::Http(crate::http::Action::NewRequest(engine::http::model::RequestKind::Http)));
        let key = held.state.http.tabs().active().unwrap().key.clone();
        held.apply(Action::Http(crate::http::Action::Edit { key, edit: DraftEdit::Url(URL.to_owned()) }));

        let named: Vec<String> = heard.here("ui::action").into_iter().map(|(_, text)| text).collect();
        assert!(named.iter().any(|text| text.contains(" Notes::Editor::Fields::Keep ")), "{named:?}");
        for line in heard.lines() {
            for sentinel in [TITLE, BODY, ITEM, URL, VALUE] {
                assert!(!line.text.contains(sentinel), "{} logged {sentinel}: {}", line.target, line.text);
            }
        }
    }

    #[test]
    fn every_global_action_is_found_by_its_name() {
        for action in GlobalAction::ALL {
            assert_eq!(GlobalAction::named(action.name()), Some(action));
        }
        assert_eq!(GlobalAction::named("format-disk"), None);
    }
}
