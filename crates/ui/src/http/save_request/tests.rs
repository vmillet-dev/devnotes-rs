//! What a first save asks for, or lacks.

use super::*;

fn form(name: &str, place: usize) -> SaveForm {
    SaveForm {
        key: "key".to_owned(),
        name: name.to_owned(),
        place,
        collection: String::new(),
        folder: None,
        missing: None,
    }
}

fn places() -> Vec<SavePlace> {
    let place = |folder: Option<&str>| SavePlace {
        collection_id: "c".to_owned(),
        folder_id: folder.map(str::to_owned),
        path: "API".to_owned(),
    };
    vec![place(None), place(Some("f"))]
}

#[test]
fn a_request_needs_a_name_and_a_place_that_has_one() {
    let new = places().len();
    let blank = SaveForm {
        folder: Some("  ".to_owned()),
        ..form("Login", 0)
    };
    for (form, missing) in [
        (form("  ", 0), Missing::Name),
        (form("Login", new), Missing::Collection),
        (blank, Missing::Folder),
    ] {
        assert_eq!(form.target(&places()).err(), Some(missing));
    }
}

#[test]
fn it_goes_where_the_form_says_under_its_name_trimmed() {
    let target = |form: SaveForm| form.target(&places()).ok().unwrap();
    let in_folder = target(form(" Login ", 1));
    assert_eq!(in_folder.name, "Login");
    assert_eq!(
        (
            in_folder.collection_id.as_str(),
            in_folder.folder_id.as_deref()
        ),
        ("c", Some("f"))
    );
    assert!(matches!(in_folder.create, ToCreate::Nothing));

    let made = target(SaveForm {
        folder: Some(" Auth ".to_owned()),
        ..form("Login", 0)
    });
    assert!(matches!(made.create, ToCreate::Folder(name) if name == "Auth"));
    let first = target(SaveForm {
        collection: " API ".to_owned(),
        ..form("Login", 2)
    });
    assert!(matches!(first.create, ToCreate::Collection(name) if name == "API"));
}
