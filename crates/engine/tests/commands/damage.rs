//! One bit wrong on the disk, which SQLite does not see: a sealed value no longer opens, and it
//! alone is lost.

use diesel::prelude::*;
use engine::folders::model::FolderDraft;
use engine::folders::{create_folder, list_folders};
use engine::http::{create_http_collection, create_http_environment, http_environments, http_tree};
use engine::notes::checklist::ChecklistItem;
use engine::notes::kind::NoteKind;
use engine::notes::model::{NoteDraft, NotePatch};
use engine::notes::{create_note, get_note, update_note};
use engine::transfer::export_notes;
use engine::transfer::model::ExportScope;
use engine::vault::key::UNREADABLE as MARK;

use super::Session;
use super::common::snippet;
use super::notes::listed;

/// One character of the sealed cells changed, as a bad sector leaves them.
fn damage(session: &Session, table: &str, column: &str, only: &str) {
    let changed = format!(
        "UPDATE {table} SET {column} = substr({column}, 1, 20) \
         || CASE substr({column}, 21, 1) WHEN 'A' THEN 'B' ELSE 'A' END \
         || substr({column}, 22) WHERE {only}"
    );
    let mut library = session.engine.db().lock().unwrap();
    let rows = diesel::sql_query(changed).execute(library.as_mut().unwrap().db()).unwrap();
    assert!(rows > 0, "{table}.{column}");
}

fn title_on_disk(session: &Session, id: &str) -> String {
    use engine::db::schema::notes;

    let mut library = session.engine.db().lock().unwrap();
    let connection = library.as_mut().unwrap().db();
    notes::table.find(id).select(notes::title).first(connection).unwrap()
}

#[test]
fn a_value_that_no_longer_opens_is_lost_alone() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let space = session.space("Work");
    let folder = FolderDraft { space_id: space.clone(), parent_id: None, name: "Bases".to_owned() };
    session.call(|e| create_folder(e, &folder)).unwrap();
    let note = |title: &str| NoteDraft { title: title.to_owned(), ..snippet(&space) };
    let whole = session.call(|e| create_note(e, note("Whole"))).unwrap().id.clone();
    let damaged = session.call(|e| create_note(e, note("Damaged"))).unwrap().id.clone();
    let items = ["buy", "sell"].map(|text| ChecklistItem { text: text.to_owned(), done: false });
    let list = NoteDraft { kind: NoteKind::Checklist, items: items.to_vec(), ..note("List") };
    let list = session.call(|e| create_note(e, list)).unwrap().id.clone();
    damage(&session, "notes", "title", &format!("id = '{damaged}'"));
    damage(&session, "note_items", "text", "position = 0");
    damage(&session, "folders", "name", "1");
    damage(&session, "spaces", "name", "1");
    let on_disk = title_on_disk(&session, &damaged);
    drop(session);

    let session = Session::on_disk(scratch.path());
    session.wait(engine::index::fill);

    let mut titles = listed(&session);
    titles.sort();
    assert_eq!(titles, ["List", "Whole", MARK]);
    let said = session.heard.events();
    assert!(
        said.iter()
            .any(|event| matches!(event, engine::EngineEvent::IndexReady { damaged: true }))
    );
    assert_eq!(session.spaces(), [MARK]);
    assert_eq!(session.call(|e| list_folders(e, None)).unwrap()[0].name, MARK);
    let items = session.call(|e| get_note(e, &list)).unwrap().items.clone();
    assert_eq!(items.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(), [MARK, "sell"]);
    assert_eq!(session.call(|e| get_note(e, &whole)).unwrap().title, "Whole");

    // What the person did not change is not written: the damage is left as a backup finds it.
    let typed = NotePatch { content: Some("typed since".to_owned()), ..NotePatch::default() };
    session.call(|e| update_note(e, &damaged, &typed)).unwrap();
    assert_eq!(session.call(|e| get_note(e, &damaged)).unwrap().content, "typed since");
    assert_eq!(title_on_disk(&session, &damaged), on_disk);

    let path = scratch.path().join("out.zip").to_string_lossy().into_owned();
    let report = session.wait(|e| export_notes(e, path, ExportScope::Library, None)).unwrap();
    assert_eq!(report.notes, 3);
}

#[test]
fn a_collection_and_an_environment_that_no_longer_open_leave_the_others() {
    let session = Session::open();
    for name in ["Billing", "Users"] {
        session.call(|e| create_http_collection(e, name)).unwrap();
        session.call(|e| create_http_environment(e, name)).unwrap();
    }
    damage(&session, "http_collections", "name", "position = 0");
    damage(&session, "http_environments", "document", "kind = 'environment' AND position = 0");

    let tree = session.call(http_tree).unwrap();
    let names: Vec<&str> = tree.collections.iter().map(|node| node.collection.name.as_str()).collect();
    assert_eq!(names, [MARK, "Users"]);
    let environments = session.call(http_environments).unwrap().environments;
    let names: Vec<&str> = environments.iter().map(|each| each.name.as_str()).collect();
    assert_eq!(names, [MARK, "Users"]);
}
