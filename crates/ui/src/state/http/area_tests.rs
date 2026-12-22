//! The HTTP area's state as the actions change it, without a window.

use std::sync::Arc;

use engine::folders::model::FolderColour;
use engine::http::environments::Variable;
use engine::http::model::{HttpItem, HttpItemKind, HttpMethod, HttpRequest, RequestBody, RequestKind};
use platform::dialog::{Fixed, NoDialog};

use super::bodies::{BodiesLeft, BodyKind, FileFor, body_of_kind, with_file};
use super::environments::{Asked as Env, Target};
use super::history::Asked as Hist;
use super::moves::KeyMove;
use super::runner::{Asked as Run, Phase, Target as RunTarget};
use super::sockets::{Phase as SocketPhase, Sockets};
use super::tabs::{DraftEdit, SaveTarget, ToCreate};
use super::{Page, cookies, leave, tree};
use crate::action::Action;
use crate::http::Action as Http;
use crate::http::tests as http;
use crate::state::held::{Held, held};
use crate::testing;

const GET: (RequestKind, HttpMethod) = (RequestKind::Http, HttpMethod::Get);

/// `API[Auth[Login] Users]`.
struct Area {
    held: Held,
    login: HttpRequest,
    users: HttpRequest,
    auth: String,
    api: String,
}

fn area() -> Area {
    let (backend, profile) = testing::unlocked();
    let api = http::collection(&backend, "API");
    let auth = http::folder(&backend, &api, "Auth");
    let login = http::request(&backend, (&api, Some(&auth)), "Login", GET);
    let users = http::request(&backend, (&api, None), "Users", GET);
    let mut held = held((backend, profile));
    held.state.settings.area = crate::state::Area::Http;
    held.settle();
    Area { held, login, users, auth: auth.id, api: api.id }
}

impl Area {
    fn ask(&mut self, action: Http) {
        self.held.apply(Action::Http(action));
    }

    fn env(&mut self, asked: Env) {
        self.ask(Http::Environments(asked));
    }

    /// A request open in its tab: the tab's key.
    fn open(&mut self, id: &str) -> String {
        self.ask(Http::OpenRequest(id.to_owned()));
        self.held.state.http.tabs().active_key().unwrap().to_owned()
    }

    fn edit(&mut self, key: &str, edit: DraftEdit) {
        self.ask(Http::Edit { key: key.to_owned(), edit });
    }

    /// The environment of that name, made.
    fn environment(&mut self, name: &str) -> String {
        self.env(Env::Create(name.to_owned()));
        let made = self.held.state.http.environments().all().iter().find(|set| set.name == name);
        made.unwrap().id.clone()
    }

    fn sent(&mut self, path: &str) -> String {
        let port = testing::serve();
        let key = self.open(&self.users.id.clone());
        self.edit(&key, DraftEdit::Url(format!("http://127.0.0.1:{port}{path}")));
        self.ask(Http::Send(Some(key.clone())));
        key
    }
}

fn item(kind: HttpItemKind, id: &str) -> HttpItem {
    HttpItem { kind, id: id.to_owned() }
}

fn row(name: &str, value: &str) -> Variable {
    Variable { name: name.to_owned(), value: value.to_owned(), ..Variable::default() }
}

// Environments

#[test]
fn an_environment_is_made_shown_renamed_recoloured_and_protected() {
    let mut area = area();
    let id = area.environment("Prod");
    assert_eq!(area.held.state.http.environments().target(), &Target::Environment(id.clone()));

    area.env(Env::Rename { id: id.clone(), name: "Production".to_owned() });
    area.env(Env::Recolour { id: id.clone(), colour: FolderColour::Purple });
    area.env(Env::Protect { id: id.clone(), protect: true });
    let set = area.held.state.http.environments().shown().unwrap();
    assert_eq!((set.name.as_str(), set.colour, set.protected), ("Production", FolderColour::Purple, true));
}

#[test]
fn the_rows_typed_are_written_in_the_set_they_were_typed_in() {
    let mut area = area();
    let id = area.environment("Prod");
    area.env(Env::Rows(vec![row("host", "prod.example.com")]));
    area.env(Env::Select(Target::Globals));
    area.env(Env::Rows(vec![row("token", "abc")]));
    area.env(Env::Select(Target::Environment(id)));

    let environments = area.held.state.http.environments();
    assert_eq!(environments.shown().unwrap().variables[0].value, "prod.example.com");
    assert_eq!(environments.globals()[0].value, "abc");
}

#[test]
fn an_environment_deleted_is_shown_and_used_no_more() {
    let mut area = area();
    let id = area.environment("Prod");
    area.ask(Http::ChooseEnvironment(Some(id.clone())));
    area.env(Env::Rows(vec![row("host", "typed")]));
    area.env(Env::Delete(id));

    let environments = area.held.state.http.environments();
    assert!(environments.all().is_empty());
    assert_eq!((environments.active_id(), environments.target()), (None, &Target::Globals));
    assert_eq!(area.held.failed(), None, "what was typed in it is written nowhere");
}

#[test]
fn a_copy_of_an_environment_keeps_its_rows() {
    let mut area = area();
    let id = area.environment("Prod");
    area.env(Env::Rows(vec![row("host", "prod")]));
    area.env(Env::Select(Target::Globals));
    area.env(Env::Duplicate { id, name: "Staging".to_owned() });

    let copy = area.held.state.http.environments().shown().unwrap();
    assert_eq!((copy.name.as_str(), copy.variables[0].value.as_str()), ("Staging", "prod"));
}

/// Where the send would look first: the environment chosen, or the globals without one.
#[test]
fn a_name_nothing_sets_gets_a_row_where_the_send_looks() {
    let mut area = area();
    area.ask(Http::Define("host".to_owned()));
    assert_eq!(area.held.state.http.environments().target(), &Target::Globals);
    let names = |area: &Area| -> Vec<String> {
        area.held
            .state
            .http
            .environments()
            .rows()
            .iter()
            .map(|row| row.name.clone())
            .collect()
    };
    assert_eq!(names(&area), ["host"]);
    area.ask(Http::Define("host".to_owned()));
    assert_eq!(names(&area), ["host"], "already there");

    let id = area.environment("Prod");
    area.ask(Http::ChooseEnvironment(Some(id.clone())));
    area.ask(Http::Define("token".to_owned()));
    assert_eq!(area.held.state.http.environments().target(), &Target::Environment(id));
    assert_eq!(names(&area), ["token"]);
}

/// Without waiting for the keys to rest: a send right after reads what was typed.
#[test]
fn the_rows_typed_are_written_as_the_page_is_left() {
    let mut area = area();
    area.ask(Http::ShowPage(Page::Environments));
    area.env(Env::Rows(vec![row("token", "abc")]));
    assert!(area.held.state.http.environments().globals().is_empty());

    area.ask(Http::ShowPage(Page::Requests));
    assert_eq!(area.held.state.http.environments().globals()[0].value, "abc");
}

/// The rows of the next one take the place of what waits.
#[test]
fn the_rows_typed_are_written_before_an_environment_is_made() {
    let mut area = area();
    area.ask(Http::ShowPage(Page::Environments));
    area.env(Env::Rows(vec![row("token", "abc")]));
    area.env(Env::Create("Prod".to_owned()));
    area.env(Env::Rows(vec![row("host", "x")]));
    assert_eq!(area.held.state.http.environments().globals()[0].value, "abc");
}

// Tabs

/// The row it just got would be out of sight.
#[test]
fn a_request_saved_in_a_folded_collection_unfolds_it() {
    let mut area = area();
    area.ask(Http::Toggle(area.api.clone()));
    area.ask(Http::NewRequest(RequestKind::Http));
    let key = area.held.state.http.tabs().active_key().unwrap().to_owned();
    let target = SaveTarget {
        collection_id: area.api.clone(),
        folder_id: None,
        name: "Health".to_owned(),
        create: ToCreate::Nothing,
    };
    area.ask(Http::SaveTo { key, target });

    let shown: Vec<&str> = area.held.state.http.rows().iter().map(|row| row.name.as_str()).collect();
    assert!(shown.contains(&"Health"), "{shown:?}");
}

#[test]
fn what_is_typed_while_a_new_request_is_written_stays() {
    let mut area = area();
    area.ask(Http::NewRequest(RequestKind::Http));
    let key = area.held.state.http.tabs().active_key().unwrap().to_owned();
    // The core's queue held: the request is typed in while it is written.
    let (go, held) = std::sync::mpsc::channel::<()>();
    let _busy = area.held.backend.db(move |_| {
        let _ = held.recv();
        Ok(())
    });
    let target = SaveTarget {
        collection_id: area.api.clone(),
        folder_id: None,
        name: "Health".to_owned(),
        create: ToCreate::Nothing,
    };
    let edit = DraftEdit::Url("https://api.test/health".to_owned());
    for asked in [Http::SaveTo { key: key.clone(), target }, Http::Edit { key, edit }] {
        area.held.state.apply(Action::Http(asked), &area.held.ctx, &area.held.backend);
    }
    go.send(()).unwrap();
    area.held.settle();

    let tab = area.held.state.http.tabs().active().unwrap();
    assert!(tab.request_id.is_some());
    assert_eq!(
        (tab.draft.name.as_str(), tab.draft.document.url.as_str()),
        ("Health", "https://api.test/health")
    );
    assert!(tab.is_dirty(), "what was typed after is not saved yet");
}

/// Both requests open, with changes.
fn modified() -> Area {
    let mut area = area();
    for id in [area.users.id.clone(), area.login.id.clone()] {
        let key = area.open(&id);
        area.edit(&key, DraftEdit::Method(HttpMethod::Put));
    }
    assert!(!area.held.state.http.ask_leave(leave::Reason::Quit));
    area
}

#[test]
fn every_request_is_saved_before_the_window_goes() {
    let mut area = modified();
    // The core's queue held: frames go by while the first request is written.
    let (go, held) = std::sync::mpsc::channel::<()>();
    let _busy = area.held.backend.db(move |_| {
        let _ = held.recv();
        Ok(())
    });
    let save = Action::Http(Http::Leave(leave::Asked::SaveAll));
    area.held.state.apply(save, &area.held.ctx, &area.held.backend);
    for _ in 0..3 {
        area.held.state.update_library(&area.held.ctx, &area.held.backend);
    }
    assert_eq!(area.held.state.http.modified().count(), 2);
    go.send(()).unwrap();
    area.held.settle();

    assert_eq!(area.held.state.http.modified().count(), 0);
    assert!(area.held.state.http.leave().is_released());
}

#[test]
fn a_question_cancelled_saves_nothing_more() {
    let mut area = modified();
    for asked in [leave::Asked::SaveAll, leave::Asked::Cancel] {
        area.held
            .state
            .apply(Action::Http(Http::Leave(asked)), &area.held.ctx, &area.held.backend);
    }
    area.held.settle();

    assert_eq!(area.held.state.http.modified().count(), 2);
    assert!(!area.held.state.http.leave().is_released());
}

#[test]
fn what_is_typed_in_a_request_is_written_once_saved() {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    area.edit(&key, DraftEdit::Name("People".to_owned()));
    area.edit(&key, DraftEdit::Method(HttpMethod::Post));
    assert!(area.held.state.http.tabs().active().unwrap().is_dirty());

    area.ask(Http::SaveActive);
    assert!(!area.held.state.http.tabs().active().unwrap().is_dirty());
    let found = tree::find_request(area.held.state.http.tree(), &area.users.id).unwrap();
    assert_eq!((found.name.as_str(), found.method), ("People", HttpMethod::Post));
}

#[test]
fn a_modified_tab_asks_before_it_closes_and_a_clean_one_does_not() {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    area.ask(Http::AskClose(key));
    assert!(area.held.state.http.tabs().tabs().is_empty());

    let key = area.open(&area.users.id.clone());
    area.edit(&key, DraftEdit::Method(HttpMethod::Put));
    area.ask(Http::AskClose(key.clone()));
    assert!(area.held.state.http.tabs().closing().is_some());
    area.ask(Http::CancelClose);
    assert_eq!(area.held.state.http.tabs().tabs().len(), 1);
    area.ask(Http::SaveAndClose(key));
    assert!(area.held.state.http.tabs().tabs().is_empty());
    let found = tree::find_request(area.held.state.http.tree(), &area.users.id).unwrap();
    assert_eq!(found.method, HttpMethod::Put);
}

#[test]
fn a_tab_is_moved_one_place_at_a_time_and_stays_within_the_strip() {
    let mut area = area();
    let first = area.open(&area.users.id.clone());
    let second = area.open(&area.login.id.clone());
    let order = |area: &Area| -> Vec<String> {
        area.held.state.http.tabs().tabs().iter().map(|tab| tab.key.clone()).collect()
    };
    for (key, right, expected) in [
        (&first, true, [&second, &first]),
        (&first, true, [&second, &first]),
        (&first, false, [&first, &second]),
        (&first, false, [&first, &second]),
    ] {
        area.ask(Http::NudgeTab { key: key.clone(), right });
        assert_eq!(order(&area), expected.map(Clone::clone));
    }
}

#[test]
fn what_is_asked_of_a_tab_that_is_gone_does_nothing() {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    let gone = || "gone".to_owned();
    for action in [
        Http::NudgeTab { key: gone(), right: true },
        Http::MoveTab { key: gone(), gap: 0 },
        Http::AskClose(gone()),
        Http::Close(gone()),
        Http::Save(gone()),
        Http::SaveAndClose(gone()),
        Http::ChooseBody { key: gone(), kind: BodyKind::Json },
        Http::Send(Some(gone())),
        Http::SendAnyway(gone()),
        Http::SendFile(gone(), "a.txt".to_owned()),
        Http::CancelSend(gone()),
        Http::ClearResponse(gone()),
        Http::SendMessage { key: gone(), text: "a".to_owned() },
        Http::ClearSocketLog(gone()),
        Http::Activate(gone()),
    ] {
        area.ask(action);
    }

    assert_eq!(area.held.state.http.tabs().active_key(), Some(key.as_str()));
    assert!(!area.held.state.http.tabs().active().unwrap().is_dirty());
    assert_eq!(area.held.failed(), None);
}

#[test]
fn a_request_deleted_elsewhere_cannot_be_opened_and_says_so() {
    let mut area = area();
    area.ask(Http::OpenRequest("gone".to_owned()));

    assert!(area.held.state.http.tabs().tabs().is_empty());
    assert!(area.held.failed().is_some());
}

// Bodies

#[test]
fn a_file_chosen_goes_where_it_was_asked_for() {
    let path = || "a.png".to_owned();
    assert_eq!(
        with_file(&RequestBody::Binary { path: String::new() }, FileFor::Body, path()),
        Some(RequestBody::Binary { path: path() })
    );
    let parts = RequestBody::Multipart { parts: Vec::new() };
    let Some(RequestBody::Multipart { parts: filled }) = with_file(&parts, FileFor::Part(0), path()) else {
        panic!("a part");
    };
    assert!(filled.len() == 1 && filled[0].file && filled[0].value == "a.png");
    for (body, target) in [
        (&parts, FileFor::Part(1)),
        (&parts, FileFor::Body),
        (&RequestBody::None, FileFor::Body),
        (&RequestBody::Text { text: String::new() }, FileFor::Part(0)),
    ] {
        assert_eq!(with_file(body, target, path()), None, "{target:?}");
    }
}

#[test]
fn each_kind_of_body_starts_empty_and_is_read_back_as_its_kind() {
    for kind in BodyKind::ALL {
        assert_eq!(BodyKind::of(&body_of_kind(kind, &BodiesLeft::new())), kind);
    }
}

#[test]
fn a_file_is_picked_for_a_body_and_a_dialog_cancelled_leaves_it() {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    area.ask(Http::ChooseBody { key: key.clone(), kind: BodyKind::Binary });
    let pick = || Http::PickFile { key: key.clone(), target: FileFor::Body };
    area.held.state.dialog = Arc::new(NoDialog);
    area.ask(pick());
    area.held.state.dialog = Arc::new(Fixed("plan.bin".into()));
    let body = |area: &Area| area.held.state.http.tabs().active().unwrap().draft.document.body.clone();
    assert_eq!(body(&area), RequestBody::Binary { path: String::new() });

    area.ask(pick());
    assert_eq!(body(&area), RequestBody::Binary { path: "plan.bin".to_owned() });
}

/// The tab closed while the dialog was open.
#[test]
fn a_file_picked_for_a_tab_closed_since_goes_nowhere() {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    area.held.state.dialog = Arc::new(Fixed("plan.bin".into()));
    let pick = Http::PickFile { key: key.clone(), target: FileFor::Body };
    area.held.state.apply(Action::Http(pick), &area.held.ctx, &area.held.backend);
    area.ask(Http::Close(key));

    assert!(area.held.state.http.tabs().tabs().is_empty());
    assert_eq!(area.held.failed(), None);
}

// Moves with the keys

#[test]
fn a_move_with_nowhere_to_go_says_why() {
    use i18n::keys::http::rail::moved::refused;
    let mut area = area();
    let folder = item(HttpItemKind::Folder, &area.auth);
    let collection = item(HttpItemKind::Collection, &area.api);
    let users = item(HttpItemKind::Request, &area.users.id);
    for (moved, key, said) in [
        (&folder, KeyMove::Up, refused::FIRST),
        (&users, KeyMove::Down, refused::LAST),
        (&folder, KeyMove::Out, refused::AT_ROOT),
        (&collection, KeyMove::In, refused::COLLECTION),
    ] {
        area.ask(Http::KeyMove { item: moved.clone(), name: "it".to_owned(), key });
        assert_eq!(area.held.state.http.said().unwrap().1.key, said, "{key:?}");
    }
}

#[test]
fn a_container_is_found_by_its_id_at_any_depth() {
    let area = area();
    let tree = area.held.state.http.tree();

    let auth = tree::container_of(tree, &area.auth).unwrap();
    assert_eq!((auth.name.as_str(), auth.collection_id.as_str()), ("Auth", area.api.as_str()));
    assert_eq!(tree::container_of(tree, &area.api).unwrap().name, "API");
    for id in [area.users.id.as_str(), "gone"] {
        assert!(tree::container_of(tree, id).is_none(), "{id}");
    }
}

// Answers

#[test]
fn an_answer_is_saved_to_a_file_and_a_dialog_cancelled_saves_none() {
    let mut area = area();
    let key = area.sent("/json");
    let sent = area.held.state.http.sends().of(&key).unwrap();
    let id = sent.id.clone();
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("answer.json");
    let save = || Http::SaveResponseFile { send_id: id.clone(), name: "answer.json".to_owned() };
    area.held.state.dialog = Arc::new(NoDialog);
    area.ask(save());
    assert_eq!(area.held.done(), None);

    area.held.state.dialog = Arc::new(Fixed(file.clone()));
    area.ask(save());
    assert!(std::fs::read_to_string(&file).unwrap().contains("Ada"));
    assert!(area.held.done().unwrap().contains("answer.json"));
}

#[test]
fn an_answer_that_cannot_be_written_there_says_so() {
    let mut area = area();
    let key = area.sent("/json");
    let send_id = area.held.state.http.sends().of(&key).unwrap().id.clone();
    let directory = tempfile::tempdir().unwrap();
    area.held.state.dialog = Arc::new(Fixed(directory.path().join("gone").join("answer.json")));
    area.ask(Http::SaveResponseFile { send_id, name: "answer.json".to_owned() });

    assert!(area.held.failed().is_some());
    assert_eq!(area.held.done(), None);
}

#[test]
fn a_text_kept_as_a_note_is_among_the_notes_at_once() {
    let mut area = area();
    let space = crate::notes::bench::space(&area.held.backend, "Home");
    let asked = super::kept::NoteAsked {
        title: "curl".to_owned(),
        language: engine::notes::language::Language::Sh,
        content: "curl https://example.com".to_owned(),
        what: i18n::keys::http::code::COPIED,
        tags: String::new(),
        source: String::new(),
        warning: None,
    };
    area.ask(Http::AskNote(Box::new(asked)));
    let placement = super::kept::Placement {
        title: "curl".to_owned(),
        space_id: space.id,
        folder_id: None,
        tags: vec!["http".to_owned()],
        place: "Home".to_owned(),
    };
    area.ask(Http::SaveNote(placement));

    assert_eq!(area.held.shown(), ["curl"]);
    assert!(area.held.done().unwrap().contains("Home"));
}

/// Each file is a yes of its own, and a send asked anew has none.
#[test]
fn the_files_agreed_to_go_with_the_send_they_were_agreed_to_for() {
    let mut area = area();
    let key = area.sent("/json");
    let files = |area: &Area| area.held.state.http.sends().of(&key).unwrap().consent.files.clone();
    for path in ["a.txt", "b.txt"] {
        area.ask(Http::SendFile(key.clone(), path.to_owned()));
    }
    assert_eq!(files(&area), ["a.txt", "b.txt"]);

    area.ask(Http::Send(Some(key.clone())));
    assert!(files(&area).is_empty());
}

#[test]
fn an_answer_let_go_cannot_be_saved_and_says_so() {
    let mut area = area();
    let directory = tempfile::tempdir().unwrap();
    area.held.state.dialog = Arc::new(Fixed(directory.path().join("answer.json")));
    area.ask(Http::SaveResponseFile { send_id: "gone".to_owned(), name: "a".to_owned() });

    assert_eq!(area.held.state.status.latest().unwrap().1.key, i18n::keys::http::response::SAVE_FAILED);
}

#[test]
fn an_answer_copied_is_on_the_clipboard_and_said() {
    let mut area = area();
    area.ask(Http::Copy("text".to_owned()));

    assert_eq!(area.held.state.status.latest().unwrap().1.key, i18n::keys::settings::COPIED);
}

// The history

#[test]
fn an_entry_deleted_is_selected_no_more_and_comes_back_by_undo() {
    let mut area = area();
    area.sent("/json");
    area.ask(Http::ShowPage(super::Page::History));
    let entry = area.held.state.http.history().days()[0].items[0].id.clone();
    area.ask(Http::History(Hist::Select(entry.clone())));
    assert_eq!(area.held.state.http.history().selected(), Some(entry.as_str()));
    area.ask(Http::History(Hist::Delete(entry)));
    assert!(area.held.state.http.history().days().is_empty());
    assert_eq!(area.held.state.http.history().selected(), None);

    area.ask(Http::History(Hist::Undo));
    assert_eq!(area.held.state.http.history().days().len(), 1);
}

#[test]
fn an_undo_put_away_is_offered_no_more() {
    let mut area = area();
    area.sent("/json");
    area.ask(Http::ShowPage(super::Page::History));
    let entry = area.held.state.http.history().days()[0].items[0].id.clone();
    area.ask(Http::History(Hist::Delete(entry)));
    assert!(area.held.state.http.history().removed().is_some());

    area.ask(Http::History(Hist::DismissUndo));
    assert!(area.held.state.http.history().removed().is_none());
    area.ask(Http::History(Hist::Undo));
    assert!(area.held.state.http.history().days().is_empty());
}

#[test]
fn the_history_is_emptied_once_its_count_was_agreed_to() {
    let mut area = area();
    area.sent("/json");
    area.ask(Http::ShowPage(super::Page::History));
    area.ask(Http::History(Hist::AskClear));
    assert_eq!(area.held.state.http.history().confirming(), Some(1));
    area.ask(Http::History(Hist::CancelClear));
    assert_eq!(area.held.state.http.history().days().len(), 1);

    area.ask(Http::History(Hist::AskClear));
    area.ask(Http::History(Hist::Clear));
    assert!(area.held.state.http.history().days().is_empty());
    assert!(area.held.done().is_some());
}

// The cookies

#[test]
fn the_cookies_of_a_domain_go_together_and_the_jar_once_agreed_to() {
    let mut area = area();
    area.sent("/json");
    area.ask(Http::Cookies(cookies::Asked::Open));
    let domains = |area: &Area| area.held.state.http.cookies().domains().map_or(0, <[_]>::len);
    assert_eq!(domains(&area), 1);
    area.ask(Http::Cookies(cookies::Asked::RemoveDomain("127.0.0.1".to_owned())));
    assert_eq!(domains(&area), 0);

    area.ask(Http::Cookies(cookies::Asked::AskClear));
    assert_eq!(area.held.state.http.cookies().confirming(), Some(0));
    area.ask(Http::Cookies(cookies::Asked::CancelClear));
    assert_eq!(area.held.state.http.cookies().confirming(), None);
    area.ask(Http::Cookies(cookies::Asked::Close));
    assert!(!area.held.state.http.cookies().is_open());
}

// The runner

fn collection_run(area: &mut Area) {
    let target = RunTarget { item: item(HttpItemKind::Collection, &area.api), name: "API".to_owned() };
    area.ask(Http::Runner(Run::Open(target)));
}

#[test]
fn a_run_is_set_up_and_keeps_its_options() {
    let mut area = area();
    collection_run(&mut area);
    for asked in [
        Run::Iterations(3),
        Run::Delay(250),
        Run::StopOnFailure(true),
        Run::KeepVariables(true),
        Run::KeepResponses(true),
    ] {
        area.ask(Http::Runner(asked));
    }

    let runner = area.held.state.http.runner();
    assert_eq!((runner.runs(), runner.delay_ms()), (3, 250));
    assert!(runner.stop_on_failure() && runner.keep_variables() && runner.keep_responses());
}

/// Kept with the collection, whatever was opened in between.
#[test]
fn a_collection_opened_again_has_the_requests_left_out_of_its_run() {
    let mut area = area();
    collection_run(&mut area);
    area.ask(Http::Runner(Run::Toggle(0)));
    let folder = RunTarget { item: item(HttpItemKind::Folder, &area.auth), name: "Auth".to_owned() };
    area.ask(Http::Runner(Run::Open(folder)));
    assert_eq!(area.held.state.http.runner().enabled_count(), 1);

    collection_run(&mut area);
    let enabled: Vec<bool> = area.held.state.http.runner().rows().iter().map(|row| row.enabled).collect();
    assert_eq!(enabled, [false, true]);
}

#[test]
fn a_run_that_only_reads_asks_nothing_under_a_protected_environment() {
    let mut area = area();
    area.sent("/json");
    area.ask(Http::SaveActive);
    let id = area.environment("Prod");
    area.env(Env::Protect { id: id.clone(), protect: true });
    area.ask(Http::ChooseEnvironment(Some(id)));
    collection_run(&mut area);
    let login = area.held.state.http.runner().rows().iter().position(|row| row.name == "Login");
    area.ask(Http::Runner(Run::Toggle(login.unwrap())));

    area.ask(Http::Runner(Run::Start));
    assert_eq!(area.held.state.http.runner().phase(), Phase::Done);
}

#[test]
fn a_run_of_nothing_never_starts() {
    let mut area = area();
    collection_run(&mut area);
    let rows = area.held.state.http.runner().rows().len();
    assert_eq!(rows, 2);
    for at in 0..rows {
        area.ask(Http::Runner(Run::Toggle(at)));
    }
    assert_eq!(area.held.state.http.runner().enabled_count(), 0);

    area.ask(Http::Runner(Run::Start));
    assert!(!area.held.state.http.runner().is_running());
    assert_eq!(area.held.state.http.runner().phase(), Phase::Idle);
}

#[test]
fn a_data_file_not_chosen_leaves_the_run_without_one() {
    let mut area = area();
    collection_run(&mut area);
    area.held.state.dialog = Arc::new(NoDialog);
    area.ask(Http::Runner(Run::ChooseData));
    assert!(area.held.state.http.runner().data().is_none());

    area.held.state.dialog = Arc::new(Fixed("no-such-file.csv".into()));
    area.ask(Http::Runner(Run::ChooseData));
    assert!(area.held.state.http.runner().data().is_none());
    assert!(area.held.failed().is_some());
}

// What the core refuses

#[test]
fn what_is_refused_in_the_area_is_said() {
    type Asks = fn(&mut Area);
    let gestures: [(&str, Asks); 11] = [
        ("open", |a| a.ask(Http::OpenRequest(a.login.id.clone()))),
        ("ask a deletion", |a| {
            a.ask(Http::AskDelete(item(HttpItemKind::Collection, &a.api)));
        }),
        ("settings", |a| {
            let container = tree::container_of(a.held.state.http.tree(), &a.auth).unwrap();
            a.ask(Http::OpenSettings(container));
        }),
        ("move", |a| {
            let moved = item(HttpItemKind::Request, &a.users.id);
            a.ask(Http::KeyMove { item: moved, name: "Users".to_owned(), key: KeyMove::Up });
        }),
        ("create an environment", |a| {
            a.env(Env::Create("Prod".to_owned()));
        }),
        ("rename an environment", |a| {
            a.env(Env::Rename { id: "a".to_owned(), name: "b".to_owned() });
        }),
        ("the cookies", |a| {
            a.ask(Http::Cookies(cookies::Asked::Open));
        }),
        ("the history", |a| {
            a.ask(Http::ShowPage(super::Page::History));
        }),
        ("empty the history", |a| {
            a.ask(Http::History(Hist::AskClear));
        }),
        ("delete from the history", |a| {
            a.ask(Http::History(Hist::Delete("a".to_owned())));
        }),
        ("a run", collection_run),
    ];
    for (name, asks) in gestures {
        let mut area = area();
        assert_eq!(area.held.failed(), None, "{name}: before");
        area.held.close_library();
        asks(&mut area);
        assert!(area.held.failed().is_some(), "{name} is refused and nothing says it");
    }
}

#[test]
fn a_request_that_cannot_be_written_says_so_and_stays_modified() {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    area.edit(&key, DraftEdit::Method(HttpMethod::Delete));
    area.held.close_library();
    area.ask(Http::SaveAndClose(key));

    assert!(area.held.failed().is_some());
    assert!(area.held.state.http.tabs().active().unwrap().is_dirty());
}

// The sockets

/// A tab's socket, on its way to an address nothing answers.
fn connecting() -> (Area, Sockets, String) {
    let mut area = area();
    let key = area.open(&area.users.id.clone());
    let tab = area.held.state.http.tabs().tab(&key).unwrap().clone();
    let mut sockets = Sockets::default();
    sockets.connect(&area.held.backend, &tab, None);
    (area, sockets, key)
}

fn event(
    sockets: &Sockets,
    key: &str,
    event: engine::http::websocket::SocketEvent,
) -> engine::http::websocket::WebsocketEvent {
    engine::http::websocket::WebsocketEvent {
        id: sockets.of(key).unwrap().socket_id().to_owned(),
        at: chrono::Utc::now(),
        event,
    }
}

/// The shortcut connects and never cuts.
#[test]
fn a_live_socket_is_closed_by_its_button_alone() {
    let (backend, profile) = testing::unlocked();
    let api = http::collection(&backend, "API");
    let socket = http::request(&backend, (&api, None), "Socket", (RequestKind::Websocket, HttpMethod::Get));
    let mut held = held((backend, profile));
    held.state.settings.area = crate::state::Area::Http;
    held.apply(Action::Http(Http::OpenRequest(socket.id)));
    let key = held.state.http.tabs().active_key().unwrap().to_owned();
    // Accepted by the system and never answered: the socket stays on its way.
    let silent = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!("ws://{}/", silent.local_addr().unwrap());
    held.apply(Action::Http(Http::Edit { key: key.clone(), edit: DraftEdit::Url(url) }));

    for (asked, phase) in [
        (Some(key.clone()), SocketPhase::Connecting),
        (None, SocketPhase::Connecting),
        (Some(key.clone()), SocketPhase::Closing),
    ] {
        held.state.apply(Action::Http(Http::Send(asked)), &held.ctx, &held.backend);
        assert_eq!(held.state.http.sockets().of(&key).unwrap().phase, phase);
    }
}

#[test]
fn a_socket_follows_its_events_to_its_end() {
    use engine::http::websocket::SocketEvent;
    let (_area, mut sockets, key) = connecting();
    assert!(sockets.is_live(&key) && !sockets.is_open(&key));

    let opened =
        event(&sockets, &key, SocketEvent::Opened { url: String::new(), protocol: Some("chat".to_owned()) });
    sockets.receive(opened);
    assert!(sockets.is_open(&key));
    assert_eq!(sockets.of(&key).unwrap().protocol.as_deref(), Some("chat"));

    let failed = event(
        &sockets,
        &key,
        SocketEvent::Failed {
            code: engine::error::ErrorCode::HttpNetwork,
            params: std::collections::BTreeMap::new(),
            detail: "reset".to_owned(),
        },
    );
    sockets.receive(failed);
    let state = sockets.of(&key).unwrap();
    assert_eq!(state.phase, SocketPhase::Closed);
    assert_eq!(state.notice.as_ref().unwrap().code, engine::error::ErrorCode::HttpNetwork);
    assert!(!sockets.is_live(&key));
}

#[test]
fn an_event_of_another_connection_changes_nothing() {
    use engine::http::websocket::SocketEvent;
    let (_area, mut sockets, key) = connecting();
    let mut other = event(&sockets, &key, SocketEvent::Opened { url: String::new(), protocol: None });
    "another".clone_into(&mut other.id);
    sockets.receive(other);

    assert!(!sockets.is_open(&key));
}

#[test]
fn one_socket_a_tab_while_it_lives_and_its_log_kept_for_the_next() {
    use engine::http::websocket::SocketEvent;
    let (area, mut sockets, key) = connecting();
    let tab = area.held.state.http.tabs().tab(&key).unwrap().clone();
    let first = sockets.of(&key).unwrap().socket_id().to_owned();
    sockets.connect(&area.held.backend, &tab, None);
    assert_eq!(sockets.of(&key).unwrap().socket_id(), first);

    let closed = event(&sockets, &key, SocketEvent::Closed { code: Some(1000), reason: String::new() });
    sockets.receive(closed);
    let logged = sockets.of(&key).unwrap().log.len();
    assert!(logged > 0);
    sockets.connect(&area.held.backend, &tab, None);
    assert_ne!(sockets.of(&key).unwrap().socket_id(), first);
    assert_eq!(sockets.of(&key).unwrap().log.len(), logged);
    sockets.clear_log(&key);
    assert!(sockets.of(&key).unwrap().log.is_empty());
}

#[test]
fn a_socket_closed_by_the_person_is_closing_until_it_is_closed() {
    let (area, mut sockets, key) = connecting();
    sockets.close(&area.held.backend, &key);
    assert_eq!(sockets.of(&key).unwrap().phase, SocketPhase::Closing);
    let before = area.held.backend.launched();
    sockets.close(&area.held.backend, &key);
    sockets.send(&area.held.backend, &key, "late".to_owned());
    assert_eq!(area.held.backend.launched(), before, "nothing more is asked of it");
}

#[test]
fn a_tab_saved_keeps_its_socket_and_a_tab_closed_lets_it_go() {
    let (area, mut sockets, key) = connecting();
    sockets.rekey(&key, "saved");
    assert!(sockets.of(&key).is_none() && sockets.is_live("saved"));
    sockets.rekey("gone", "elsewhere");
    assert!(sockets.of("elsewhere").is_none());

    sockets.forget(&area.held.backend, "saved");
    assert_eq!(sockets.keys().count(), 0);
}
