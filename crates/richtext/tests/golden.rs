//! A Note read in and written back (`golden/markdown`), and typed text as it is stored
//! (`golden/markdown-escape`): byte for byte.

use richtext::picture::{ATTACHMENT_SOURCE, DRAWING_SOURCE};
use serde_json::Value;

fn cases(json: &str) -> Vec<Value> {
    serde_json::from_str(json).unwrap()
}

/// A drawing's and an attachment's addresses are the application's: the cases name them
/// `{{drawing}}` and `{{attachment}}`.
fn filled(case: &Value, side: &str) -> String {
    let written = case[side].as_str().unwrap();
    written
        .replace("{{drawing}}", DRAWING_SOURCE)
        .replace("{{attachment}}", ATTACHMENT_SOURCE)
}

#[test]
fn markdown_is_read_and_written_back_as_stored() {
    let differing: Vec<String> = cases(include_str!("../../../golden/markdown/cases.json"))
        .iter()
        .filter_map(|case| {
            let input = filled(case, "input");
            let written = richtext::write(&richtext::read(&input));
            let expected = filled(case, "output");
            (written != expected).then(|| format!("{input:?}\n  gave {written:?}\n  want {expected:?}"))
        })
        .collect();
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

#[test]
fn typed_text_is_escaped_only_where_it_would_read_as_syntax() {
    let differing: Vec<String> = cases(include_str!("../../../golden/markdown-escape/cases.json"))
        .iter()
        .filter_map(|case| {
            let input = case["input"].as_str().unwrap();
            let starts_line = case["options"]["startsLine"].as_bool().unwrap();
            let written = richtext::escape(input, starts_line);
            let expected = case["output"].as_str().unwrap();
            (written != expected)
                .then(|| format!("{input:?} ({starts_line}) gave {written:?}, want {expected:?}"))
        })
        .collect();
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}
