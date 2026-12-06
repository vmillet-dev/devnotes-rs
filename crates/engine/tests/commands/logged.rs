//! What a write says in the log (D35): the ids it touched and the parts it changed, what was
//! written as its length alone, the switch of `Sensitive` being off in a test.

use std::sync::Mutex;
use std::thread::ThreadId;

use engine::attachments::attach_image;
use engine::folders::board::PreviewLines;
use engine::folders::model::FolderDraft;
use engine::folders::{create_folder, file_notes, rename_folder};
use engine::http::environments::{EnvironmentPatch, Variable, VariableKind};
use engine::http::model::{HttpMethod, HttpRequestDraft, HttpRequestPatch, RequestDocument, RequestKind};
use engine::http::{
    create_http_collection, create_http_environment, create_http_request, save_http_environment,
    save_http_request, send_http_request,
};
use engine::notes::kind::NoteKind;
use engine::notes::model::{HeldNotes, NoteDraft, NotePatch};
use engine::notes::{
    convert_note, create_note, delete_notes, duplicate_note, set_placeholder_values, tag_notes, update_note,
};
use engine::spaces::model::SpaceDraft;
use engine::spaces::{create_space, delete_space, rename_space};

use super::Session;
use super::common::snippet;
use super::http_send::{request, response, serve};

/// What the person wrote, in every test: no line may hold it.
const TYPED: &str = "zq7x";

/// The binary's one logger: tests run side by side, so each reads its own thread's lines.
struct Heard(Mutex<Vec<(ThreadId, String, String)>>);

static HEARD: Heard = Heard(Mutex::new(Vec::new()));

impl log::Log for Heard {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target().starts_with("engine")
    }

    fn log(&self, record: &log::Record<'_>) {
        let line = (std::thread::current().id(), record.target().to_owned(), record.args().to_string());
        self.0.lock().unwrap().push(line);
    }

    fn flush(&self) {}
}

/// What `target` said on this thread, at `info`, since the first test listened.
fn heard(target: &str) -> Vec<String> {
    let thread = std::thread::current().id();
    let lines = HEARD.0.lock().unwrap();
    let here = lines.iter().filter(|(on, to, _)| *on == thread && to == target);
    here.map(|(_, _, text)| text.clone()).collect()
}

fn listen() {
    if log::set_logger(&HEARD).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

fn nothing_typed_in(lines: &[String]) {
    for line in lines {
        assert!(!line.contains(TYPED), "typed text in « {line} »");
    }
}

fn typed(what: &str) -> String {
    format!("{TYPED}-{what}")
}

#[test]
fn a_note_written_is_logged_by_its_id_its_kind_and_the_parts_changed() {
    listen();
    let session = Session::open();
    let space = session.space("Notes");
    let draft = NoteDraft { title: typed("title"), content: typed("body {{user}}"), ..snippet(&space) };

    let id = session.call(|e| create_note(e, draft)).unwrap().note.id;
    let patch = NotePatch { content: Some(typed("content")), ..Default::default() };
    session.call(|e| update_note(e, &id, &patch)).unwrap();
    session.call(|e| convert_note(e, &id, NoteKind::Note)).unwrap();
    let values = [("user".to_owned(), typed("value"))].into();
    session.call(|e| set_placeholder_values(e, &id, values)).unwrap();
    let copy = session.call(|e| duplicate_note(e, &id, typed("copy"))).unwrap().note.id;
    session
        .call(|e| tag_notes(e, std::slice::from_ref(&id), &[typed("tag")]))
        .unwrap();
    session.call(|e| delete_notes(e, std::slice::from_ref(&copy))).unwrap();

    let lines = heard("engine::notes");
    nothing_typed_in(&lines);
    let says = |words: &str| lines.iter().any(|line| line.contains(words));
    assert!(says(&format!("created {id} (snippet) in space {space}: title ‹10 chars›")), "{lines:#?}");
    assert!(says(&format!("updated {id} (snippet): content ‹12 chars›")), "{lines:#?}");
    assert!(says(&format!("converted {id} into note")), "{lines:#?}");
    assert!(says(&format!("fields of {id} kept: ‹15 chars›")), "{lines:#?}");
    assert!(says(&format!("duplicated {id} into {copy} (note): title ‹9 chars›")), "{lines:#?}");
    assert!(says(&format!("tagged {id} with ‹8 chars›: 1 tags added")), "{lines:#?}");
    assert!(says(&format!("1 to the trash: {copy}")), "{lines:#?}");
}

#[test]
fn spaces_folders_and_attachments_written_are_logged_by_their_ids() {
    listen();
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let space = session
        .call(|e| create_space(e, &SpaceDraft { name: typed("space") }))
        .unwrap()
        .id;
    let refuge = session.space("Refuge");
    session
        .call(|e| rename_space(e, &space, &SpaceDraft { name: typed("renamed") }))
        .unwrap();
    let draft = FolderDraft { space_id: space.clone(), name: typed("folder"), parent_id: None };
    let folder = session.call(|e| create_folder(e, &draft)).unwrap().id;
    session.call(|e| rename_folder(e, &folder, &typed("again"))).unwrap();
    let note = session.call(|e| create_note(e, snippet(&space))).unwrap().note.id;
    session
        .call(|e| file_notes(e, std::slice::from_ref(&note), Some(&folder), PreviewLines::default()))
        .unwrap();
    let image = session
        .call(|e| attach_image(e, note.clone(), &typed("image"), (1, 1), &[0; 4]))
        .unwrap()
        .id;
    session.call(|e| delete_space(e, &space, &refuge, HeldNotes::Keep)).unwrap();

    let lines = [heard("engine::spaces"), heard("engine::folders"), heard("engine::attachments")].concat();
    nothing_typed_in(&lines);
    let says = |words: &str| lines.iter().any(|line| line.contains(words));
    assert!(says(&format!("created space {space} ‹10 chars›")), "{lines:#?}");
    assert!(says(&format!("space {space} renamed ‹12 chars›")), "{lines:#?}");
    assert!(says(&format!("created folder {folder} ‹11 chars› in space {space}")), "{lines:#?}");
    assert!(says(&format!("folder {folder} renamed ‹10 chars›")), "{lines:#?}");
    assert!(says(&format!("1 filed into {folder}: {note}")), "{lines:#?}");
    assert!(says(&format!("image {image} ‹14 chars› attached to {note}")), "{lines:#?}");
    assert!(says(&format!("space {space} deleted, its 1 notes moved into {refuge}")), "{lines:#?}");
}

#[test]
fn a_request_saved_and_sent_is_logged_by_its_id_its_method_and_its_status() {
    listen();
    let session = Session::open();
    let (port, _) = serve(1, |_, _| response("200 OK", &[], b"pong"));
    let url = format!("http://127.0.0.1:{port}/{TYPED}");
    let collection = session.call(|e| create_http_collection(e, &typed("collection"))).unwrap().id;
    let draft = HttpRequestDraft {
        collection_id: collection.clone(),
        folder_id: None,
        name: typed("request"),
        kind: RequestKind::Http,
        method: HttpMethod::Get,
        document: RequestDocument { url: url.clone(), ..RequestDocument::default() },
    };
    let id = session.call(|e| create_http_request(e, &draft)).unwrap().id;
    let patch = HttpRequestPatch { name: Some(typed("renamed")), ..HttpRequestPatch::default() };
    session.call(|e| save_http_request(e, &id, &patch)).unwrap();
    let environment = session.call(|e| create_http_environment(e, &typed("environment"))).unwrap().id;
    let variable = Variable {
        enabled: true,
        name: typed("name"),
        value: typed("secret"),
        kind: VariableKind::Secret,
        filled_by: None,
    };
    let patch = EnvironmentPatch { variables: Some(vec![variable]), ..EnvironmentPatch::default() };
    session.call(|e| save_http_environment(e, &environment, &patch)).unwrap();
    let sent = engine::http::send::SendRequest { request_id: Some(id.clone()), ..request(&url) };
    session.wait(|e| send_http_request(e, sent)).unwrap();

    let lines = heard("engine::http");
    nothing_typed_in(&lines);
    let says = |words: &str| lines.iter().any(|line| line.contains(words));
    assert!(says(&format!("created collection {collection} ‹15 chars›")), "{lines:#?}");
    assert!(says(&format!("created request {id} GET ‹12 chars› in collection {collection}")), "{lines:#?}");
    assert!(says(&format!("saved request {id}: name ‹12 chars›")), "{lines:#?}");
    assert!(says(&format!("saved environment {environment}: 1 variables ‹21 chars›")), "{lines:#?}");
    assert!(says(&format!("sent {id} GET ‹{} chars›: 200 in", url.len())), "{lines:#?}");
}
