//! D18 over a whole session: nothing a person types reaches a line our crates log, at any level.
//! The session applies the actions a person's clicks and keys send, on the real core, and every
//! line of our crates is heard at `trace` (`testing::listen`). The application's logger adds the
//! time, the level, the thread and the target to these lines, and its file keeps some of them:
//! nothing else, so what holds here holds in the terminal and in the file.

use std::collections::BTreeMap;

use engine::http::environments::{Variable, VariableKind};
use engine::http::model::{KeyValue, RequestBody, RequestKind, RequestScripts};
use engine::notes::checklist::ChecklistItem;
use engine::notes::kind::NoteKind;
use zeroize::Zeroizing;

use super::editor::{Body, Edit};
use super::held::{Held, held};
use crate::action::Action;
use crate::http::Action as Http;
use crate::notes::destinations::Destination;
use crate::notes::{Action as Notes, Batch, Editing, Fields, Fill, Trash};
use crate::state::attachments::Asked as Attachment;
use crate::state::http::environments::Asked as Environments;
use crate::state::http::leave::Asked as Leave;
use crate::state::http::tabs::DraftEdit;
use crate::titlebar::Action as Menu;
use crate::titlebar::libraries::Ask as Libraries;
use crate::{gate, testing};

/// What every typed text holds, in lower case as a tag is kept: a line that holds it fails.
const MARK: &str = "zq7x";

/// What a person types at `place`.
fn typed(place: &str) -> String {
    format!("{MARK}-{place}")
}

/// A phrase handed to the gate, as its field hands it.
fn submit_phrase(held: &mut Held, phrase: &str) {
    held.state.gate_view.passphrase = Zeroizing::new(phrase.to_owned());
    held.state.gate_view.confirmation = Zeroizing::new(phrase.to_owned());
    held.apply(Action::Gate(gate::Action::Submit));
}

/// A new note of `kind`, written as the editor writes it, left open.
fn write(held: &mut Held, kind: NoteKind, edit: Edit) -> (String, u64) {
    held.notes(Notes::NewNote(Some(kind)));
    let session = held.state.editor.opened().unwrap().session;
    held.notes(Notes::Editor(Editing::Save { session, edit }));
    (held.state.editor.open_id().expect("the note is written").to_owned(), session)
}

fn edit(held: &mut Held, key: &str, edit: DraftEdit) {
    held.apply(Action::Http(Http::Edit { key: key.to_owned(), edit }));
}

fn variable(name: &str, value: String) -> Variable {
    Variable { enabled: true, name: name.to_owned(), value, kind: VariableKind::Text, filled_by: None }
}

#[test]
fn nothing_typed_reaches_a_line_logged_over_a_session() {
    let heard = testing::listen();
    let mut held = held(testing::backend());

    submit_phrase(&mut held, &typed("passphrase"));
    let first = engine::libraries::list_libraries(held.backend.engine())
        .open
        .expect("the library is open");
    let (space, folder) = a_space_and_a_folder(&mut held);
    let (snippet, note) = a_note_of_each_kind(&mut held);
    what_a_person_does_with_them(&mut held, [space, folder], [snippet, note]);
    a_request_sent(&mut held);
    a_tool_run(&mut held);
    another_library_and_back(&mut held, first);

    nothing_typed_in(&heard.lines());
}

/// Their ids.
fn a_space_and_a_folder(held: &mut Held) -> (String, String) {
    held.notes(Notes::CreateSpace(typed("space")));
    let spaces = held.state.spaces.spaces();
    let space = spaces.iter().find(|space| space.name == typed("space")).unwrap().id.clone();
    held.notes(Notes::ChooseSpace(Some(space.clone())));
    let name = typed("folder");
    held.notes(Notes::CreateFolder { space_id: space.clone(), parent_id: None, name: name.clone() });
    let folder = held
        .state
        .folders
        .list()
        .iter()
        .find(|each| each.name == name)
        .unwrap()
        .id
        .clone();
    (space, folder)
}

/// A snippet with a field, its value, a tag and an attachment; a Note, a list, a Calcul sheet. The
/// snippet's id and the Note's.
fn a_note_of_each_kind(held: &mut Held) -> (String, String) {
    let snippet = Edit {
        title: Some(typed("title")),
        source: Some(typed("source")),
        body: Some(Body::Content(format!("psql {} {{{{zq7x_user}}}}", typed("body")))),
        tags: Some(vec![typed("tag")]),
        ..Edit::default()
    };
    let (snippet, _) = write(held, NoteKind::Snippet, snippet);
    let values = BTreeMap::from([("zq7x_user".to_owned(), typed("value"))]);
    held.notes(Notes::Editor(Editing::Fields(Fields::Keep(values.clone()))));
    let attached = held.profile.path().join(format!("{}.txt", typed("file")));
    std::fs::write(&attached, typed("attached")).unwrap();
    held.notes(Notes::Editor(Editing::Attachment(Attachment::Dropped(
        vec![attached],
        crate::state::attachments::Place::Strip,
    ))));
    held.notes(Notes::Editor(Editing::Copy));
    held.notes(Notes::Fill(Fill::Submit(values)));
    held.notes(Notes::Editor(Editing::Close));

    let note = Edit {
        title: Some(typed("note-title")),
        body: Some(Body::Content(typed("note"))),
        ..Edit::default()
    };
    let (note, _) = write(held, NoteKind::Note, note);
    held.notes(Notes::Editor(Editing::Close));
    let item = ChecklistItem { text: typed("item"), done: false };
    write(held, NoteKind::Checklist, Edit { body: Some(Body::Items(vec![item])), ..Edit::default() });
    held.notes(Notes::Editor(Editing::Close));
    let line = format!("{} = 2 * 21", typed("calc"));
    let sheet = Edit { body: Some(Body::Content(line.clone())), ..Edit::default() };
    let (_, session) = write(held, NoteKind::Calc, sheet);
    held.notes(Notes::Editor(Editing::Evaluate { session, text: line }));
    held.notes(Notes::Editor(Editing::Close));
    (snippet, note)
}

/// Search, move, tag, rename, delete and undo, the trash.
fn what_a_person_does_with_them(held: &mut Held, [space, folder]: [String; 2], [snippet, note]: [String; 2]) {
    held.notes(Notes::Search(typed("search")));
    held.notes(Notes::ClearSearch);
    held.notes(Notes::MoveTo { id: snippet, to: Destination::Folder(folder.clone()) });
    held.notes(Notes::Check(note.clone()));
    held.notes(Notes::Batch(Batch::Tag(typed("batch"))));
    held.notes(Notes::ClearSelection);
    held.notes(Notes::Duplicate { id: note.clone(), title: typed("duplicate") });
    held.notes(Notes::RenameSpace { id: space, name: typed("space-renamed") });
    held.notes(Notes::RenameFolder { id: folder, name: typed("folder-renamed") });
    held.notes(Notes::Delete(note));
    held.notes(Notes::Undo);
    held.notes(Notes::Trash(Trash::Open));
    held.notes(Notes::Trash(Trash::Search(typed("trash"))));
    held.notes(Notes::Trash(Trash::Close));
}

/// To a server on this machine, with its header, body, variable, script and environment.
fn a_request_sent(held: &mut Held) {
    let port = testing::serve();
    held.apply(Action::Http(Http::NewRequest(RequestKind::Http)));
    let key = held.state.http.tabs().active().unwrap().key.clone();
    edit(held, &key, DraftEdit::Url(format!("http://127.0.0.1:{port}/json?q={}", typed("query"))));
    let header = KeyValue { key: "X-Typed".to_owned(), value: typed("header"), ..KeyValue::default() };
    edit(held, &key, DraftEdit::Headers(vec![header]));
    let json = format!("{{\"a\":\"{}\"}}", typed("json"));
    edit(held, &key, DraftEdit::Body(RequestBody::Json { text: json }));
    edit(held, &key, DraftEdit::Variables(vec![variable("zq7x_var", typed("variable"))]));
    let after = format!("console.log('{}')", typed("console"));
    edit(held, &key, DraftEdit::Scripts(RequestScripts { after, ..RequestScripts::default() }));
    held.apply(Action::Http(Http::Environments(Environments::Create(typed("environment")))));
    let rows = vec![variable("zq7x_env", typed("environment-value"))];
    held.apply(Action::Http(Http::Environments(Environments::Rows(rows))));
    held.apply(Action::Http(Http::Send(Some(key))));
}

fn a_tool_run(held: &mut Held) {
    let text = typed("tool");
    let request = engine::tools::stats::StatsRequest { text, fold_case: true, count_whitespace: false };
    let mut counted = crate::api::tools::text_stats(&held.backend, request);
    held.settle();
    counted.poll().expect("the tool answered").expect("the tool counts");
}

/// The request left unsaved on the way out; the first library asks for its phrase again.
fn another_library_and_back(held: &mut Held, first: String) {
    held.apply(Action::Menu(Menu::Libraries(Libraries::Create(typed("library")))));
    held.apply(Action::Http(Http::Leave(Leave::Discard)));
    submit_phrase(held, &typed("second-passphrase"));
    held.apply(Action::Menu(Menu::Libraries(Libraries::Open(first))));
    held.apply(Action::Http(Http::Leave(Leave::Discard)));
    submit_phrase(held, &typed("passphrase"));
}

/// No line holds a sentinel, and the session reached every area it means to.
fn nothing_typed_in(lines: &[testing::Line]) {
    let leaked: Vec<String> = lines
        .iter()
        .filter(|line| line.text.to_lowercase().contains(MARK))
        .map(|line| format!("{} {}: {}", line.level, line.target, line.text))
        .collect();
    assert!(leaked.is_empty(), "typed text in the log:\n{}", leaked.join("\n"));
    for done in [
        "Gate::Submit",
        "Notes::CreateFolder",
        "Notes::Editor::Attachment::Dropped",
        "Notes::Fill::Submit",
        "Notes::Batch::Tag",
        "Notes::Undo",
        "Http::Environments::Rows",
        "Menu::Libraries::Open",
        "vault::create",
        "vault::unlock",
        "libraries::create_and_open",
        "libraries::open",
        "notes::create",
        "attachments::attach",
        "notes::evaluate_calc",
        "http::send",
        "tools::text_stats",
    ] {
        assert!(lines.iter().any(|line| line.text.contains(done)), "the session never logged {done}");
    }
}
