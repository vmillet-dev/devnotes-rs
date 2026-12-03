//! The HTTP area: its rail of collections beside the open requests. The rail is the library's,
//! and so is its width.

mod close;
mod code;
mod console;
mod container_settings;
mod cookie_jar;
mod environment_picker;
mod environments;
mod extract;
mod history;
pub(crate) mod leave;
mod rail;
mod request;
mod response;
mod runner;
pub(crate) mod save_as_note;
mod save_request;
mod scripts;
mod socket_log;
mod tabs;
mod variables_table;

use crate::theme::tokens::radius;
use egui::{Color32, Rect, Ui, UiBuilder, Vec2};
use engine::http::model::{HttpMethod, RequestKind};
use i18n::keys;

use crate::action::{Action as Asked, Actions, AppAction};
use crate::state::AppState;
use crate::state::http::Page;
use crate::state::http::tree::Badge;
use crate::theme::{palette, spacing};
use crate::widgets::{self};

/// What the area's controls ask, applied at the end of the frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A collection or a folder folded or unfolded.
    Toggle(String),
    Write(crate::state::http::Write),
    /// `Alt` and an arrow on a row: moved, then shown and said.
    KeyMove {
        item: engine::http::model::HttpItem,
        name: String,
        key: crate::state::http::moves::KeyMove,
    },
    /// The question, once Rust has counted what goes with it.
    AskDelete(engine::http::model::HttpItem),
    CancelDelete,
    /// A request of the rail, in its tab.
    OpenRequest(String),
    /// A draft of that kind, written nowhere until saved.
    NewRequest(engine::http::model::RequestKind),
    Activate(String),
    /// A tab dropped in the strip at a gap between two others: 0 before the first.
    MoveTab {
        key: String,
        gap: usize,
    },
    /// `Alt` and an arrow on a tab: one place to the left or to the right.
    NudgeTab {
        key: String,
        right: bool,
    },
    /// Closed at once, or asked first when it holds changes.
    AskClose(String),
    /// Closed, what was typed left.
    Close(String),
    CancelClose,
    Save(String),
    SaveAndClose(String),
    /// `Ctrl+S`: the tab in front, when it holds changes.
    SaveActive,
    Edit {
        key: String,
        edit: crate::state::http::tabs::DraftEdit,
    },
    /// Another kind of body; the one left is set aside.
    ChooseBody {
        key: String,
        kind: crate::state::http::bodies::BodyKind,
    },
    /// A part of the draft formatted, or its variables completed, by the core.
    Rewrite {
        key: String,
        part: crate::state::http::Rewritten,
    },
    /// The system's dialog, for the file a body sends.
    PickFile {
        key: String,
        target: crate::state::http::bodies::FileFor,
    },
    /// A rule made from the answer; one on the same variable gives way to it.
    AddExtraction {
        key: String,
        rule: engine::http::model::Extraction,
    },
    /// `None` sends with the globals alone.
    ChooseEnvironment(Option<String>),
    Environments(crate::state::http::environments::Asked),
    /// A name nothing sets: a row for it, on the page.
    Define(String),
    Cookies(crate::state::http::cookies::Asked),
    History(crate::state::http::history::Asked),
    Code(crate::state::http::code::Asked),
    /// The code, to the clipboard.
    CopyCode(String),
    /// Where a draft goes the first time it is saved.
    SaveTo {
        key: String,
        target: crate::state::http::tabs::SaveTarget,
    },
    CancelSaveTo,
    /// A collection's or a folder's settings, in their dialog.
    OpenSettings(crate::state::http::containers::Container),
    EditSettings(Box<engine::http::model::ContainerSettings>),
    SaveSettings,
    CloseSettings,
    /// « Open the script »: under a tab, or in a level's settings.
    OpenScript {
        key: String,
        stop: Box<engine::http::scripts::model::ScriptStop>,
    },
    /// A level of the order: its settings, on the phase in view.
    OpenLevel {
        origin: engine::http::settings::HttpOrigin,
        phase: engine::http::scripts::model::ScriptKind,
    },
    /// The editor has shown what was asked.
    ScriptFocusTaken,
    ToggleConsole,
    ClearConsole(String),
    /// The whole body of an answer, to a file proposed under that name.
    SaveResponseFile {
        send_id: String,
        name: String,
    },
    /// An answer's text: Rust masks what the request sent, then the dialog asks where it goes.
    AskResponseNote(Box<crate::state::http::kept::ResponseNote>),
    AskNote(Box<crate::state::http::kept::NoteAsked>),
    SaveNote(crate::state::http::kept::Placement),
    CancelNote,
    /// A text on the tab's open socket.
    SendMessage {
        key: String,
        text: String,
    },
    ClearSocketLog(String),
    Runner(crate::state::http::runner::Asked),
    Leave(crate::state::http::leave::Asked),
    /// Sent all the same, under a protected environment.
    SendAnyway(String),
    /// Sent again with the file a script asked for: the tab's key, then the path.
    SendFile(String, String),
    StopAsking,
    ShowPage(crate::state::http::Page),
    /// From the rail's foot: the page shown is put away by the same button.
    TogglePage(crate::state::http::Page),
    /// The tab's draft, sent; `None` for the tab in front (`Ctrl+Enter`).
    Send(Option<String>),
    CancelSend(String),
    ClearResponse(String),
    /// The request's share of the height, in tenths of a percent; `0` for automatic.
    SetShare(u16),
    /// An answer's JSON, as the explorer asks it.
    Explore {
        send_id: String,
        query: engine::json::model::JsonQuery,
    },
    /// The image an answer is, read once.
    ResponseImage(String),
    /// An answer's text, to the clipboard.
    Copy(String),
}

/// What only the area's drawing sees (D13).
#[derive(Default)]
pub struct View {
    rail_width: widgets::RailWidth,
    rail: rail::RailView,
    tabs: tabs::TabsView,
    editor: request::EditorView,
    environments: environments::PageView,
    history: history::PageView,
    container: container_settings::DialogView,
    code: code::CodeView,
    save_form: Option<save_request::SaveForm>,
    response: response::ResponseView,
    socket_log: socket_log::LogView,
    console: console::ConsoleView,
    runner: runner::RunnerView,
    note_form: Option<save_as_note::NoteForm>,
    /// How tall the request's content was last drawn: what an automatic share follows.
    editor_height: f32,
    /// The share while the line is dragged, written once let go.
    dragged_share: Option<u16>,
}

pub fn show(ui: &mut Ui, state: &AppState, view: &mut View, actions: &mut Actions) {
    let region = widgets::area_room(
        ui,
        "area-http",
        &i18n::translate(state.language, i18n::keys::areas::HTTP, &[]),
    );
    let rail = (state.settings.rail_shown, state.settings.rail_width);
    let rest = view
        .rail_width
        .beside(ui, region, rail, "http-rail-edge", |ui| {
            rail::show(ui, state, &mut view.rail, actions);
        });
    match state.http.page() {
        Page::Environments => {
            let mut page = ui.new_child(UiBuilder::new().max_rect(rest));
            environments::show(&mut page, rest, state, &mut view.environments, actions);
        }
        Page::History => {
            let mut page = ui.new_child(UiBuilder::new().max_rect(rest));
            history::show(&mut page, rest, state, &mut view.history, actions);
        }
        Page::Runner => {
            let mut page = ui.new_child(UiBuilder::new().max_rect(rest));
            runner::show(&mut page, rest, state, &mut view.runner, actions);
        }
        Page::Requests => requests(ui, rest, state, view, actions),
    }
    close::show(ui, state, actions);
    cookie_jar::show(ui, state, actions);
    container_settings::show(ui, state, &mut view.container, actions);
    code::show(ui, state, &mut view.code, actions);
    save_request::show(ui, state, &mut view.save_form, actions);
    save_as_note::show(ui, state, &mut view.note_form, actions);
    extract::show(ui, state, view.response.extracting(), actions);
    if let Some(width) = view.rail_width.rested(ui) {
        actions.push(Asked::App(AppAction::SetRailWidth(width)));
    }
}

/// The area's dialogs: one frame, a cross, Escape and a click outside asking to close.
/// A page of the area (environments, history): its background, a head band ruled under, and
/// the body below. Answers the head's `Ui` and the body's rect.
pub(super) fn page(ui: &mut Ui, region: Rect) -> (Ui, Rect) {
    use crate::theme::tokens::{BAR_HEIGHT, BAR_INSET};
    let p = palette(ui.ctx());
    ui.painter()
        .rect_filled(region, egui::CornerRadius::ZERO, p.bg_0);
    let head = Rect::from_min_size(region.min, egui::Vec2::new(region.width(), BAR_HEIGHT));
    let inset = head.shrink2(egui::Vec2::new(BAR_INSET, 0.0));
    let top = ui.new_child(egui::UiBuilder::new().max_rect(inset));
    ui.painter().hline(
        region.x_range(),
        head.bottom() - 0.5,
        egui::Stroke::new(1.0, p.line_soft),
    );
    (
        top,
        Rect::from_min_max(egui::pos2(region.left(), head.bottom()), region.max),
    )
}

pub(crate) fn modal<T>(
    ui: &Ui,
    (id, cross): (&str, widgets::Cross<'_>),
    content: impl FnOnce(&mut Ui) -> T,
) -> widgets::Shown<T> {
    let p = palette(ui.ctx());
    #[expect(clippy::cast_possible_truncation, reason = "a few points")]
    let padding = spacing(ui.ctx()).canvas.round() as i8;
    let frame = egui::Frame::new()
        .fill(p.bg_1)
        .stroke(egui::Stroke::new(1.0, p.line))
        .corner_radius(egui::CornerRadius::same(radius::DIALOG))
        .shadow(p.shadow_overlay)
        .inner_margin(egui::Margin::same(padding));
    let shown = egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(p.backdrop.gamma_multiply(0.7))
        .frame(frame)
        .show(ui.ctx(), |ui| {
            let inner = content(ui);
            (inner, widgets::dialog::cross(ui, cross, f32::from(padding)))
        });
    widgets::dialog::shown(shown)
}

/// The open requests under their tabs.
fn requests(ui: &mut Ui, rest: Rect, state: &AppState, view: &mut View, actions: &mut Actions) {
    let mut strip = ui.new_child(UiBuilder::new().max_rect(rest));
    tabs::show(&mut strip, state, &mut view.tabs, actions);
    let below = Rect::from_min_max(rest.min + Vec2::new(0.0, tabs::HEIGHT), rest.max);
    let mut workspace = ui.new_child(UiBuilder::new().max_rect(below));
    match state.http.tabs().active() {
        Some(tab) => split(&mut workspace, below, state, (tab, view), actions),
        None => empty_workspace(&mut workspace, below, state.language, actions),
    }
}

/// What the line between a request and its answer leaves each, in points: the request line and
/// its tabs above, the status line and a few lines of body below.
const FLOORS: (f32, f32) = (148.0, 160.0);
const HANDLE: f32 = 8.0;

/// What an unfolded console takes of the answer's pane.
const CONSOLE_SHARE: f32 = 0.45;

/// The request above, its answer below, the line between them dragged to share the height.
/// Left to itself the request takes what it holds, up to 60 %.
fn split(
    ui: &mut Ui,
    region: Rect,
    state: &AppState,
    (tab, view): (&crate::state::http::tabs::Tab, &mut View),
    actions: &mut Actions,
) {
    let total = region.height();
    let share = view
        .dragged_share
        .unwrap_or(state.settings.http_request_share);
    let wanted = if share > 0 {
        total * f32::from(share) / 1000.0
    } else {
        view.editor_height.min(total * 0.6)
    };
    let upper = wanted
        .max(FLOORS.0)
        .min((total - FLOORS.1 - HANDLE).max(FLOORS.0));
    let top = Rect::from_min_size(region.min, Vec2::new(region.width(), upper));
    let line = Rect::from_min_size(top.left_bottom(), Vec2::new(region.width(), HANDLE));
    let bottom = Rect::from_min_max(line.left_bottom(), region.max);
    let mut editor = ui.new_child(UiBuilder::new().max_rect(top));
    editor.set_clip_rect(top);
    view.editor_height = request::show(&mut editor, state, (tab, &mut view.editor), actions);
    let handle = response::split_handle(ui, line, state.language);
    if let Some(at) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
        view.dragged_share = Some(share_at(at.y - region.top(), total));
    }
    if handle.drag_stopped()
        && let Some(share) = view.dragged_share.take()
    {
        actions.push(Asked::Http(Action::SetShare(share)));
    }
    if handle.double_clicked()
        || (widgets::takes_keys(ui, &handle)
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)))
    {
        actions.push(Asked::Http(Action::SetShare(0)));
    }
    if widgets::takes_keys(ui, &handle) {
        widgets::keep_arrows(ui, &handle);
        for (key, step) in [(egui::Key::ArrowUp, -16.0), (egui::Key::ArrowDown, 16.0)] {
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                actions.push(Asked::Http(Action::SetShare(share_at(upper + step, total))));
            }
        }
    }
    if tab.draft.kind == RequestKind::Websocket {
        let mut answer = ui.new_child(UiBuilder::new().max_rect(bottom));
        answer.set_clip_rect(bottom);
        socket_log::show(&mut answer, state, (tab, &mut view.socket_log), actions);
        return;
    }
    let held = if state.http.console().is_open() {
        (bottom.height() * CONSOLE_SHARE).max(console::FOLDED)
    } else {
        console::FOLDED
    };
    let (above, below) = bottom.split_top_bottom_at_y(bottom.bottom() - held);
    let mut answer = ui.new_child(UiBuilder::new().max_rect(above));
    answer.set_clip_rect(above);
    response::show(&mut answer, state, (tab, &mut view.response), actions);
    let mut lines = ui.new_child(UiBuilder::new().max_rect(below));
    lines.set_clip_rect(below);
    let of = console::Of {
        key: &tab.key,
        name: &tab.draft.name,
    };
    console::show(&mut lines, state, (of, &mut view.console), actions);
}

/// `upper` points of `total`, as tenths of a percent within the share's bounds.
fn share_at(upper: f32, total: f32) -> u16 {
    let (min, max) = crate::services::settings::HTTP_SHARE;
    let tenths = (upper / total.max(1.0) * 1000.0).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped"
    )]
    let tenths = tenths.clamp(f32::from(min), f32::from(max)) as u16;
    tenths
}

/// The first screen of the area says what it can do: the three kinds, as buttons.
fn empty_workspace(ui: &mut Ui, region: Rect, language: i18n::Language, actions: &mut Actions) {
    let words = i18n::translate(language, keys::http::workspace::EMPTY, &[]);
    let names: Vec<(String, String)> = tabs::KINDS
        .iter()
        .map(|(_, id)| {
            let name = i18n::Key::find(&format!("http.kinds.new.{id}"))
                .map(|key| i18n::translate(language, key, &[]))
                .unwrap_or_default();
            (name, format!("http-workspace-new-{id}"))
        })
        .collect();
    // The one primary action of an empty area, amber as « New note » is: a request.
    let buttons: Vec<widgets::EmptyAction<'_>> = tabs::KINDS
        .iter()
        .zip(&names)
        .map(|((kind, _), (label, author_id))| widgets::EmptyAction {
            label,
            author_id,
            primary: *kind == RequestKind::Http,
        })
        .collect();
    let said = (words.as_str(), "http-workspace-empty");
    if let Some(rank) = widgets::empty_state(ui, region, said, &buttons) {
        actions.push(Asked::Http(Action::NewRequest(tabs::KINDS[rank].0)));
    }
}

#[cfg(test)]
mod code_tests;
#[cfg(test)]
mod dialogs_tests;
#[cfg(test)]
mod environments_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod leave_tests;
#[cfg(test)]
mod runner_tests;
#[cfg(test)]
mod scripts_tests;
#[cfg(test)]
mod socket_tests;
#[cfg(test)]
pub(crate) mod tests;

/// The method in its colour, as the mockup draws it: a word, not a badge with a fill.
pub(crate) fn badge_hue(ui: &Ui, badge: Badge) -> Color32 {
    let p = palette(ui.ctx());
    match badge {
        Badge::Method(HttpMethod::Get) => p.green,
        Badge::Method(HttpMethod::Post) => p.amber_text,
        Badge::Method(HttpMethod::Put) => p.blue,
        Badge::Method(HttpMethod::Patch) => p.purple,
        Badge::Method(HttpMethod::Delete) => p.red,
        Badge::Method(HttpMethod::Head | HttpMethod::Options) => p.text_2,
        Badge::Graphql => p.pink,
        Badge::Websocket => p.teal,
    }
}
