use engine::Engine;
use engine::error::ErrorCode;
use engine::notes::{create_note, query_notes};
use engine::transfer::model::ExportScope;
use engine::transfer::{
    count_export, export_is_protected, export_notes, import_notes, share_notes,
};

use super::common::snippet;
use super::{Session, code};

/// Twelve characters at least, as any phrase chosen here.
const PHRASE: &str = "a long export phrase";

fn note(session: &Session, space_id: &str, title: &str) -> String {
    let draft = engine::notes::model::NoteDraft {
        title: title.to_string(),
        ..snippet(space_id)
    };
    session.call(|e| create_note(e, draft)).unwrap().note.id
}

fn path_in(scratch: &tempfile::TempDir, name: &str) -> String {
    scratch.path().join(name).to_string_lossy().to_string()
}

fn titles(session: &Session) -> Vec<String> {
    let query = engine::notes::view::NotesQuery {
        space_id: None,
        folder_id: None,
        search: String::new(),
        filter: engine::notes::view::NoteFilter::All,
        tags: Vec::new(),
        languages: Vec::new(),
        kinds: Vec::new(),
        priorities: Vec::new(),
        order: engine::notes::view::NoteOrder::default(),
        grouping: engine::notes::view::Grouping::default(),
        ranked: false,
        now: chrono::Utc::now(),
        tz_offset_minutes: 0,
        pinned_first: true,
    };
    let view = session.call(|e| query_notes(e, &query)).unwrap();
    let mut titles: Vec<String> = view
        .cards()
        .map(|card| view.display(card).note.title.clone())
        .collect();
    titles.sort();
    titles
}

#[test]
fn nothing_answers_before_a_library_is_open() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::locked();
    let export = path_in(&scratch, "notes.devnotes");
    std::fs::write(&export, b"{}").unwrap();

    let codes = [
        code(session.wait(|e| export_notes(e, export.clone(), ExportScope::Library, None))),
        code(session.call(|e| count_export(e, &ExportScope::Library))),
        code(session.call(|e| share_notes(e, &["n".to_string()]))),
    ];

    assert!(
        codes.iter().all(|found| *found == ErrorCode::Locked),
        "{codes:?}"
    );
}

/// Checked before anything is read or written: no file chosen, or a phrase too short to protect.
#[test]
fn an_export_without_a_file_or_with_a_short_phrase_is_refused_as_input() {
    let session = Session::locked();
    let scratch = tempfile::tempdir().unwrap();
    let export = path_in(&scratch, "notes.devnotes");

    let answers = [
        code(session.wait(|e| export_notes(e, " ".to_string(), ExportScope::Library, None))),
        code(
            session
                .wait(|e| export_notes(e, export, ExportScope::Library, Some("short".to_string()))),
        ),
        code(session.wait(|e| import_notes(e, String::new(), None))),
        code(export_is_protected("")),
    ];

    assert!(
        answers
            .iter()
            .all(|found| *found == ErrorCode::InvalidInput),
        "{answers:?}"
    );
}

/// An empty file would read as an export of something.
#[test]
fn an_export_of_nothing_writes_no_file() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(&scratch.path().join("library"));
    let export = path_in(&scratch, "notes.devnotes");

    let report = session
        .wait(|e| {
            export_notes(
                e,
                export.clone(),
                ExportScope::Library,
                Some(PHRASE.to_string()),
            )
        })
        .unwrap();

    assert_eq!(report.notes, 0);
    assert!(report.protected);
    assert!(!std::path::Path::new(&export).exists());
    assert_eq!(
        session
            .call(|e| count_export(e, &ExportScope::Library))
            .unwrap(),
        0
    );
}

/// From one library to another, through a protected file: the second asks for the phrase,
/// refuses another, and takes every note with the right one.
#[test]
fn a_protected_export_imports_into_another_library_with_its_phrase() {
    let scratch = tempfile::tempdir().unwrap();
    let sender = Session::on_disk(&scratch.path().join("sender"));
    let work = sender.space("Work");
    note(&sender, &work, "Deploy");
    note(&sender, &work, "Rollback");
    let export = path_in(&scratch, "notes.devnotes");
    assert_eq!(
        sender
            .call(|e| count_export(e, &ExportScope::Library))
            .unwrap(),
        2
    );

    let sent = sender
        .wait(|e| {
            export_notes(
                e,
                export.clone(),
                ExportScope::Library,
                Some(PHRASE.to_string()),
            )
        })
        .unwrap();

    assert_eq!((sent.notes, sent.spaces, sent.protected), (2, 1, true));
    assert!(export_is_protected(&export).unwrap());
    let receiver = Session::on_disk(&scratch.path().join("receiver"));
    receiver.wait(engine::index::fill);
    assert_eq!(
        code(receiver.wait(|e| import_notes(e, export.clone(), None))),
        ErrorCode::PassphraseRequired
    );
    let wrong = Some("another long phrase".to_string());
    assert_eq!(
        code(receiver.wait(|e| import_notes(e, export.clone(), wrong))),
        ErrorCode::WrongPassphrase
    );
    let report = receiver
        .wait(|e| import_notes(e, export.clone(), Some(PHRASE.to_string())))
        .unwrap();
    assert_eq!((report.spaces_created, report.notes_imported), (1, 2));
    assert_eq!(titles(&receiver), ["Deploy", "Rollback"]);
    assert_eq!(receiver.call(Engine::index_matches_library), Ok(()));
}

/// Without a phrase the file is readable by anyone who has it, and says so.
#[test]
fn an_unprotected_export_imports_without_a_phrase() {
    let scratch = tempfile::tempdir().unwrap();
    let sender = Session::on_disk(&scratch.path().join("sender"));
    let work = sender.space("Work");
    let kept = note(&sender, &work, "Kept");
    note(&sender, &work, "Left");
    let export = path_in(&scratch, "notes.devnotes");
    let chosen = ExportScope::Notes { ids: vec![kept] };

    let sent = sender
        .wait(|e| export_notes(e, export.clone(), chosen, None))
        .unwrap();

    assert_eq!((sent.notes, sent.protected), (1, false));
    assert!(!export_is_protected(&export).unwrap());
    let receiver = Session::on_disk(&scratch.path().join("receiver"));
    receiver.wait(|e| import_notes(e, export, None)).unwrap();
    assert_eq!(titles(&receiver), ["Kept"]);
}

#[test]
fn a_file_that_is_no_export_is_answered_by_its_code() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(&scratch.path().join("library"));
    let garbage = path_in(&scratch, "garbage.json");
    std::fs::write(&garbage, b"not an export").unwrap();
    let missing = path_in(&scratch, "missing.devnotes");

    assert_eq!(
        code(session.wait(|e| import_notes(e, garbage, None))),
        ErrorCode::ImportFormat
    );
    assert_eq!(
        code(session.wait(|e| import_notes(e, missing, None))),
        ErrorCode::FileAccess
    );
}

/// Nothing is sent anywhere: "share" stops at Markdown for the clipboard.
#[test]
fn shared_notes_are_markdown_named_by_their_space() {
    let session = Session::open();
    let work = session.space("Work");
    let id = note(&session, &work, "Deploy");

    let shared = session.call(|e| share_notes(e, &[id])).unwrap();

    assert!(shared.starts_with("## Deploy\n\n_Work"), "{shared}");
}
