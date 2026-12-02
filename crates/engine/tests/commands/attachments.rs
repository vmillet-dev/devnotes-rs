use std::path::{Path, PathBuf};

use engine::Engine;
use engine::attachments::{
    attach_file, attach_image, decrypted_copy, delete_attachment, list_attachments,
    read_attachment, save_attachment, sweep_copies,
};
use engine::error::ErrorCode;
use engine::notes::create_note;

use super::common::snippet;
use super::{Session, code};

const RED: [u8; 4] = [255, 0, 0, 255];

fn a_note(session: &Session) -> String {
    let space = session.space("Work");
    session
        .call(|e| create_note(e, snippet(&space)))
        .unwrap()
        .note
        .id
}

fn source(directory: &Path, name: &str, bytes: &[u8]) -> String {
    let path = directory.join(name);
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().to_string()
}

fn stored_files(directory: &Path) -> Vec<PathBuf> {
    let attachments = directory.join("attachments");
    let entries = std::fs::read_dir(attachments).unwrap();
    entries.map(|entry| entry.unwrap().path()).collect()
}

#[test]
fn nothing_answers_before_a_library_is_open() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::locked();
    let path = source(scratch.path(), "report.pdf", b"pdf");
    let saved = scratch.path().join("saved").to_string_lossy().to_string();

    let codes = [
        code(session.wait(|e| attach_file(e, "n".to_string(), path))),
        code(session.call(|e| attach_image(e, "n".to_string(), "", (1, 1), &RED))),
        code(session.call(|e| list_attachments(e, "n"))),
        code(session.call(|e| read_attachment(e, "a"))),
        code(session.call(|e| decrypted_copy(e, "a"))),
        code(session.call(|e| save_attachment(e, "a", &saved))),
        code(session.call(|e| delete_attachment(e, "a"))),
    ];

    assert!(
        codes.iter().all(|found| *found == ErrorCode::Locked),
        "{codes:?}"
    );
}

/// Under its own name, whatever path it came from; read back opened, with its type.
#[test]
fn a_file_is_attached_under_its_own_name_and_read_back_whole() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(&scratch.path().join("library"));
    let note = a_note(&session);
    let path = source(scratch.path(), "report.pdf", b"%PDF-1.7");
    session.wait(engine::index::fill);

    let attached = session
        .wait(|e| attach_file(e, note.clone(), path))
        .unwrap();

    assert_eq!(attached.file_name, "report.pdf");
    assert_eq!(
        (attached.mime_type.as_str(), attached.byte_size),
        ("application/pdf", 8)
    );
    let listed = session.call(|e| list_attachments(e, &note)).unwrap();
    assert_eq!(listed.len(), 1);
    let read = session.call(|e| read_attachment(e, &attached.id)).unwrap();
    assert_eq!(read, ("application/pdf".to_string(), b"%PDF-1.7".to_vec()));
    assert_eq!(session.call(Engine::index_matches_library), Ok(()));
}

#[test]
fn a_file_past_ten_megabytes_or_unreadable_is_refused_by_its_code() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(&scratch.path().join("library"));
    let note = a_note(&session);
    let big = vec![0u8; 10 * 1024 * 1024 + 1];
    let too_big = source(scratch.path(), "big.bin", &big);
    let missing = scratch
        .path()
        .join("missing.bin")
        .to_string_lossy()
        .to_string();

    let refused = session
        .wait(|e| attach_file(e, note.clone(), too_big))
        .unwrap_err();
    assert_eq!(refused.code, ErrorCode::FileTooLarge);
    assert_eq!(
        refused.params.get("name").map(String::as_str),
        Some("big.bin")
    );
    assert_eq!(refused.params.get("limit").map(String::as_str), Some("10"));
    assert_eq!(
        code(session.wait(|e| attach_file(e, note.clone(), missing))),
        ErrorCode::FileAccess
    );
    assert!(
        session
            .call(|e| list_attachments(e, &note))
            .unwrap()
            .is_empty()
    );
}

/// What the clipboard hands over, raw, comes out a PNG under a name the preview knows.
#[test]
fn a_pasted_image_is_stored_as_a_png() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let note = a_note(&session);

    let attached = session
        .call(|e| attach_image(e, note.clone(), " ", (1, 1), &RED))
        .unwrap();

    assert_eq!(attached.file_name, "capture.png");
    let (mime, bytes) = session.call(|e| read_attachment(e, &attached.id)).unwrap();
    assert_eq!(mime, "image/png");
    assert!(bytes.starts_with(b"\x89PNG"));
}

#[test]
fn an_image_short_of_its_pixels_or_for_a_note_not_there_is_refused_by_its_code() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let note = a_note(&session);

    assert_eq!(
        code(session.call(|e| attach_image(e, note.clone(), "", (2, 2), &RED))),
        ErrorCode::FileAccess
    );
    assert_eq!(
        code(session.call(|e| attach_image(e, "missing".to_string(), "", (1, 1), &RED))),
        ErrorCode::NoteNotFound
    );
    assert!(stored_files(scratch.path()).is_empty());
}

/// The one place a decrypted copy reaches the disk, under the profile, gone by the next sweep.
#[test]
fn an_attachment_opened_is_a_decrypted_copy_under_the_profile_until_the_sweep() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(&scratch.path().join("library"));
    let note = a_note(&session);
    let attached = session
        .call(|e| attach_image(e, note, "shot", (1, 1), &RED))
        .unwrap();

    let copy = session.call(|e| decrypted_copy(e, &attached.id)).unwrap();

    let profile = session.engine.paths().profile.clone();
    assert!(copy.starts_with(&profile));
    assert!(std::fs::read(&copy).unwrap().starts_with(b"\x89PNG"));
    session.call(sweep_copies).unwrap();
    assert!(!copy.exists());
}

/// That is what "save as" means: in the clear, where the user chose.
#[test]
fn an_attachment_saved_as_is_written_in_the_clear() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(&scratch.path().join("library"));
    let note = a_note(&session);
    let path = source(scratch.path(), "notes.txt", b"plain words");
    let attached = session.wait(|e| attach_file(e, note, path)).unwrap();
    let saved = scratch.path().join("saved.txt");

    let target = saved.to_string_lossy().to_string();
    session
        .call(|e| save_attachment(e, &attached.id, &target))
        .unwrap();

    assert_eq!(std::fs::read(&saved).unwrap(), b"plain words");
}

/// The record, then its file; a second deletion has nothing left to name.
#[test]
fn an_attachment_deleted_takes_its_file_with_it() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let note = a_note(&session);
    let attached = session
        .call(|e| attach_image(e, note.clone(), "", (1, 1), &RED))
        .unwrap();
    session.wait(engine::index::fill);

    session
        .call(|e| delete_attachment(e, &attached.id))
        .unwrap();

    assert!(
        session
            .call(|e| list_attachments(e, &note))
            .unwrap()
            .is_empty()
    );
    assert!(stored_files(scratch.path()).is_empty());
    assert_eq!(
        code(session.call(|e| delete_attachment(e, &attached.id))),
        ErrorCode::AttachmentNotFound
    );
    assert_eq!(session.call(Engine::index_matches_library), Ok(()));
}

#[test]
fn an_attachment_not_there_is_answered_by_its_code() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());
    let saved = scratch.path().join("saved").to_string_lossy().to_string();

    for answer in [
        code(session.call(|e| read_attachment(e, "missing"))),
        code(session.call(|e| decrypted_copy(e, "missing"))),
        code(session.call(|e| save_attachment(e, "missing", &saved))),
    ] {
        assert_eq!(answer, ErrorCode::AttachmentNotFound);
    }
}
