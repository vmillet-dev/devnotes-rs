use diesel::prelude::*;
use engine::db::schema::http_environments as table;
use engine::error::ErrorCode;
use engine::folders::model::FolderColour;
use engine::http::environments::{EnvironmentPatch, Variable, VariableFault, VariableKind};
use engine::http::{
    check_http_variables, create_http_environment, delete_http_environment,
    duplicate_http_environment, http_environments, save_http_environment, save_http_globals,
};

use super::{Session, code};

fn variable(name: &str, value: &str) -> Variable {
    Variable {
        name: name.to_string(),
        value: value.to_string(),
        ..Variable::default()
    }
}

fn secret(name: &str, value: &str) -> Variable {
    Variable {
        kind: VariableKind::Secret,
        ..variable(name, value)
    }
}

fn names(session: &Session) -> Vec<String> {
    let sets = session.call(http_environments).unwrap();
    sets.environments
        .into_iter()
        .map(|environment| environment.name)
        .collect()
}

fn create(session: &Session, name: &str) -> String {
    session
        .call(|e| create_http_environment(e, name))
        .unwrap()
        .id
}

#[test]
fn environments_answer_locked_before_a_library_is_open() {
    let session = Session::locked();

    assert_eq!(code(session.call(http_environments)), ErrorCode::Locked);
    assert_eq!(
        code(session.call(|e| create_http_environment(e, "Prod"))),
        ErrorCode::Locked
    );
}

/// Trimmed, last, unprotected and empty, in the next of the five colours: two made one after the other
/// differ, and a sixth comes round to the first.
#[test]
fn an_environment_is_made_last_in_the_next_colour() {
    let session = Session::open();

    let made: Vec<_> = ["Dev", "Staging", "Prod", "Demo", "Local", "  Sixth "]
        .iter()
        .map(|name| session.call(|e| create_http_environment(e, name)).unwrap())
        .collect();

    assert_eq!(
        names(&session),
        ["Dev", "Staging", "Prod", "Demo", "Local", "Sixth"]
    );
    let colours: Vec<FolderColour> = made.iter().map(|environment| environment.colour).collect();
    assert_eq!(colours, [0, 1, 2, 3, 4, 0].map(FolderColour::nth));
    assert!(!made[0].protected && made[0].variables.is_empty());
}

/// Case aside, as everywhere names are compared in Rust; a set may still correct its own case.
/// A blank name is refused before anything is read.
#[test]
fn an_environment_s_name_is_its_own() {
    let session = Session::open();
    let prod = create(&session, "Prod");
    create(&session, "Staging");
    let rename = |name: &str| EnvironmentPatch {
        name: Some(name.to_string()),
        ..EnvironmentPatch::default()
    };

    assert_eq!(
        code(session.call(|e| create_http_environment(e, "prod"))),
        ErrorCode::DuplicateEnvironmentName
    );
    assert_eq!(
        code(session.call(|e| save_http_environment(e, &prod, &rename("STAGING")))),
        ErrorCode::DuplicateEnvironmentName
    );
    session
        .call(|e| save_http_environment(e, &prod, &rename(" PROD ")))
        .unwrap();
    assert_eq!(names(&session), ["PROD", "Staging"]);
    assert_eq!(
        code(session.call(|e| create_http_environment(e, "  "))),
        ErrorCode::InvalidInput
    );
}

/// A field left out is untouched; what is saved reads back.
#[test]
fn an_environment_saved_keeps_the_fields_left_out() {
    let session = Session::open();
    let prod = create(&session, "Prod");
    let variables = EnvironmentPatch {
        variables: Some(vec![
            variable("host", "shop.test"),
            secret("token", "t0k3n"),
        ]),
        ..EnvironmentPatch::default()
    };
    let protect = EnvironmentPatch {
        protected: Some(true),
        colour: Some(FolderColour::Red),
        ..EnvironmentPatch::default()
    };

    session
        .call(|e| save_http_environment(e, &prod, &variables))
        .unwrap();
    let saved = session
        .call(|e| save_http_environment(e, &prod, &protect))
        .unwrap();

    let listed = session
        .call(http_environments)
        .unwrap()
        .environments
        .remove(0);
    assert_eq!(saved, listed);
    assert_eq!(
        (listed.name.as_str(), listed.protected, listed.colour),
        ("Prod", true, FolderColour::Red)
    );
    assert_eq!(
        listed.variables,
        [variable("host", "shop.test"), secret("token", "t0k3n")]
    );
}

/// Written whole, the row made the first time; never listed as an environment.
#[test]
fn the_globals_are_written_whole_apart_from_the_environments() {
    let session = Session::open();
    assert!(session.call(http_environments).unwrap().globals.is_empty());

    session
        .call(|e| save_http_globals(e, &[variable("a", "1"), variable("b", "2")]))
        .unwrap();
    session
        .call(|e| save_http_globals(e, &[variable("c", "3")]))
        .unwrap();

    let sets = session.call(http_environments).unwrap();
    assert_eq!(sets.globals, [variable("c", "3")]);
    assert!(sets.environments.is_empty());
}

/// Right after its original, secrets included, under the name the interface gives it.
#[test]
fn an_environment_is_copied_right_after_its_original_with_its_secrets() {
    let session = Session::open();
    let prod = create(&session, "Prod");
    create(&session, "Staging");
    let with_secret = EnvironmentPatch {
        variables: Some(vec![secret("token", "t0k3n")]),
        ..EnvironmentPatch::default()
    };
    session
        .call(|e| save_http_environment(e, &prod, &with_secret))
        .unwrap();

    let copy = session
        .call(|e| duplicate_http_environment(e, &prod, "Prod (copy)"))
        .unwrap();

    assert_eq!(names(&session), ["Prod", "Prod (copy)", "Staging"]);
    assert_eq!(copy.variables, [secret("token", "t0k3n")]);
    assert_eq!(
        code(session.call(|e| duplicate_http_environment(e, &prod, "staging"))),
        ErrorCode::DuplicateEnvironmentName
    );
}

#[test]
fn an_environment_is_deleted_and_one_not_there_is_named() {
    let session = Session::open();
    let prod = create(&session, "Prod");
    create(&session, "Staging");

    session.call(|e| delete_http_environment(e, &prod)).unwrap();

    assert_eq!(names(&session), ["Staging"]);
    for answer in [
        session.call(|e| delete_http_environment(e, &prod)),
        session
            .call(|e| save_http_environment(e, &prod, &EnvironmentPatch::default()))
            .map(|_| ()),
        session
            .call(|e| duplicate_http_environment(e, &prod, "Again"))
            .map(|_| ()),
    ] {
        assert_eq!(code(answer), ErrorCode::HttpEnvironmentNotFound);
    }
}

/// Sealed whole: neither a name nor a secret's value is in the database in the clear.
#[test]
fn an_environment_is_sealed_whole() {
    let session = Session::open();
    let prod = create(&session, "Production");
    let with_secret = EnvironmentPatch {
        variables: Some(vec![secret("token", "t0k3n-in-clear")]),
        ..EnvironmentPatch::default()
    };
    session
        .call(|e| save_http_environment(e, &prod, &with_secret))
        .unwrap();
    session
        .call(|e| save_http_globals(e, &[secret("global", "g10bal-in-clear")]))
        .unwrap();

    let mut db = session.engine.db().lock().unwrap();
    let stored: Vec<String> = table::table
        .select(table::document)
        .load(db.as_mut().unwrap().db())
        .unwrap();
    assert_eq!(stored.len(), 2);
    for document in stored {
        for clear in ["Production", "t0k3n-in-clear", "g10bal-in-clear", "token"] {
            assert!(!document.contains(clear), "{clear} in the clear");
        }
    }
}

/// The table marks each row by the model's rule.
#[test]
fn the_variables_are_checked_by_the_model_s_rule() {
    let session = Session::open();

    let faults = session
        .call(|_| check_http_variables(&[variable("ok", "1"), variable("bad name", "x")]))
        .unwrap();

    assert_eq!(faults, [None, Some(VariableFault::Name)]);
}

/// A set whose sealed document does not read fails the list rather than vanishing from it.
#[test]
fn a_set_that_does_not_read_fails_the_list() {
    let session = Session::open();
    create(&session, "Prod");
    {
        let mut db = session.engine.db().lock().unwrap();
        let library = db.as_mut().unwrap();
        let garbage = library.vault().seal("not json").unwrap();
        diesel::update(table::table)
            .set(table::document.eq(garbage))
            .execute(library.db())
            .unwrap();
    }

    assert_eq!(code(session.call(http_environments)), ErrorCode::Storage);
}
