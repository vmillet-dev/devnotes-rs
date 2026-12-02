//! What reaches the profile the engine was given: the registry of libraries, the gate's state,
//! the recovery commands; and the identity tool, which reads nothing there.

use engine::error::ErrorCode;
use engine::libraries::{
    create_library, delete_library, list_libraries, open_library, open_library_directory,
    rename_library,
};
use engine::recovery::{archive_locked_library, set_aside_damaged_library};
use engine::spaces::list_spaces;
use engine::tools::generate_identity;
use engine::tools::identity::{Country, IdentityRequest};
use engine::vault::{VaultState, vault_state};

use super::{Session, code};

fn names(session: &Session) -> Vec<String> {
    let registry = session.call(list_libraries);
    registry
        .libraries
        .into_iter()
        .map(|library| library.name)
        .collect()
}

/// Added closed and renamed; opened, it closes the one open, whose commands answer `Locked`
/// and send the interface back to the gate for the other phrase.
#[test]
fn a_library_opened_closes_the_one_open_and_the_gate_asks_for_it() {
    let session = Session::open();
    let work = session.call(|e| create_library(e, "Work")).unwrap();
    session
        .call(|e| rename_library(e, &work.id, "Archive"))
        .unwrap();
    assert!(names(&session).contains(&"Archive".to_string()));
    assert_eq!(session.call(vault_state).unwrap(), VaultState::Unlocked);

    session.call(|e| open_library(e, &work.id)).unwrap();

    assert_eq!(
        session.call(list_libraries).open.as_deref(),
        Some(work.id.as_str())
    );
    assert_eq!(code(session.call(list_spaces)), ErrorCode::Locked);
    assert_eq!(
        code(session.call(open_library_directory)),
        ErrorCode::Locked
    );
    assert_eq!(session.call(vault_state).unwrap(), VaultState::Absent);
}

/// Deleting files under a live connection takes the process down; another one is deleted, and an
/// id not listed is answered by its code.
#[test]
fn a_library_is_deleted_unless_it_is_open_and_unlocked() {
    let session = Session::open();
    let open = session.call(list_libraries).open.unwrap();
    let other = session.call(|e| create_library(e, "Other")).unwrap();

    assert_eq!(
        code(session.call(|e| delete_library(e, &open))),
        ErrorCode::LibraryOpen
    );
    session.call(|e| delete_library(e, &other.id)).unwrap();
    assert_eq!(names(&session).len(), 1);
    assert_eq!(
        code(session.call(|e| rename_library(e, "missing", "x"))),
        ErrorCode::LibraryNotFound
    );
}

/// Locked, the open library may go: no connection holds its files. The last one never does.
#[test]
fn the_open_library_is_deleted_once_it_is_locked_but_never_the_last() {
    let session = Session::locked();
    let open = session.call(list_libraries).open.unwrap();
    session.call(|e| create_library(e, "Other")).unwrap();

    session.call(|e| delete_library(e, &open)).unwrap();

    assert_eq!(names(&session), ["Other"]);
    let last = session.call(list_libraries).open.unwrap();
    assert_eq!(
        code(session.call(|e| delete_library(e, &last))),
        ErrorCode::LastLibrary
    );
}

/// Its own `preferences.json` sits there.
#[test]
fn the_open_library_s_folder_is_where_its_database_is() {
    let scratch = tempfile::tempdir().unwrap();
    let session = Session::on_disk(scratch.path());

    let directory = session.call(open_library_directory).unwrap();

    assert_eq!(directory, scratch.path());
}

#[test]
fn an_open_library_is_never_set_aside() {
    let session = Session::open();

    assert!(matches!(
        code(session.call(set_aside_damaged_library)),
        ErrorCode::LibraryOpen
    ));
    assert!(matches!(
        code(session.call(archive_locked_library)),
        ErrorCode::LibraryOpen
    ));
}

/// The lists are compiled in: a profile with no folder of lists beside it, as the standalone
/// executable runs, draws a person in every country.
#[test]
fn the_identity_tool_draws_a_person_in_every_country_with_no_folder_to_read() {
    let session = Session::open();
    for country in Country::ALL {
        let request = IdentityRequest {
            country,
            sex: None,
            age_min: 18,
            age_max: 80,
            seed: Some("devnotes".to_string()),
        };

        let answer = session.call(|_| generate_identity(&request));

        assert_eq!(answer.person.country, country);
        assert!(!answer.person.surname.is_empty(), "{country}");
    }
}

#[test]
fn a_qr_code_is_drawn_as_square_rgba_for_the_shell_to_copy() {
    use engine::tools::qr::{QrContent, QrCorrection, QrRequest};

    let request = |text: &str| QrRequest {
        content: QrContent::Text {
            text: text.to_string(),
        },
        correction: QrCorrection::Medium,
        margin: 2,
    };

    let drawn = engine::tools::qr::rgba(&request("devnotes"));
    let nothing = engine::tools::qr::rgba(&request(""));

    let (side, rgba) = drawn.unwrap();
    assert_eq!(rgba.len(), (side * side * 4) as usize);
    assert!(nothing.is_none());
}
