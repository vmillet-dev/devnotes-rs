//! What an edit of the table makes of its rows.

use super::*;

fn row(name: &str) -> Variable {
    Variable {
        name: name.to_owned(),
        ..Variable::default()
    }
}

fn names(changed: Changed) -> Vec<String> {
    match changed {
        Changed::Rows(rows) => rows.into_iter().map(|row| row.name).collect(),
        Changed::Filler(filler) => vec![format!("filled by {}", filler.name)],
    }
}

#[test]
fn an_edit_lands_on_its_row_and_the_blank_one_becomes_a_row() {
    let rows = [row("a"), row("b")];
    for (at, edited, after) in [
        (0, Row::Edited(row("x")), vec!["x", "b"]),
        (2, Row::Edited(row("x")), vec!["a", "b", "x"]),
        (1, Row::Removed, vec!["a"]),
    ] {
        assert_eq!(
            names(applied(&rows, at, edited, &mut Revealed::default())),
            after
        );
    }
}

#[test]
fn the_request_that_filled_a_row_is_answered_as_such() {
    let filler = FilledBy {
        request_id: Some("id".to_owned()),
        name: "Login".to_owned(),
    };
    let changed = applied(
        &[row("a")],
        0,
        Row::Filler(filler),
        &mut Revealed::default(),
    );

    assert_eq!(names(changed), ["filled by Login"]);
}
