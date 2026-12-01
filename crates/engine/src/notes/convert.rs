//! A note changing kind: what its text becomes, decided here and nowhere else.

use super::checklist::{self, ChecklistItem};
use super::drawing;
use super::kind::NoteKind;
use super::language::{self, Language};
use super::model::{DisplayNote, Note};

/// What a note holds that a change of kind rewrites: the answer a conversion gives, so its undo
/// puts back exactly that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteBody {
    pub kind: NoteKind,
    pub language: Language,
    pub content: String,
    pub items: Vec<ChecklistItem>,
}

impl NoteBody {
    pub fn of(note: &Note) -> Self {
        Self {
            kind: note.kind,
            language: note.language,
            content: note.content.clone(),
            items: note.items.clone(),
        }
    }
}

/// The note's body once it is of `into`. A snippet and a Note keep the text as it is; a todo
/// list gives its items as a task list to a Note and as lines to a snippet, and takes one item
/// per line that is not blank. Only a snippet reads its text for a language.
pub fn convert(note: &Note, into: NoteKind) -> NoteBody {
    let content = match (note.kind, into) {
        (NoteKind::Drawing, NoteKind::Drawing) => note.content.clone(),
        (_, NoteKind::Checklist | NoteKind::Drawing) => String::new(),
        (NoteKind::Drawing, _) => drawing::words(&note.content),
        (NoteKind::Checklist, NoteKind::Note) => checklist::to_markdown(&note.items),
        (NoteKind::Checklist, _) => note
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => note.content.clone(),
    };
    let items = match (note.kind, into) {
        (NoteKind::Checklist, NoteKind::Checklist) => note.items.clone(),
        (NoteKind::Drawing, NoteKind::Checklist) => items_of(&drawing::words(&note.content)),
        (_, NoteKind::Checklist) => items_of(&note.content),
        _ => Vec::new(),
    };
    let language = if into.has_language() {
        language::from_content(&content)
    } else {
        Language::default()
    };

    NoteBody {
        kind: into,
        language,
        content,
        items,
    }
}

/// One item per line that is not blank: a list's marker dropped, a task's box read as done.
pub fn items_of(text: &str) -> Vec<ChecklistItem> {
    let items: Vec<ChecklistItem> = text
        .lines()
        .map(|line| {
            let line = without_marker(line.trim());
            let (done, text) = without_box(line);
            ChecklistItem {
                text: text.to_string(),
                done,
            }
        })
        .collect();

    checklist::normalize_items(&items)
}

/// What follows `mark` at the start of `line`, when a space or the end of the line closes it:
/// `-a` is a word, `-` alone an empty item.
fn after<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(mark)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

fn without_marker(line: &str) -> &str {
    if let Some(rest) = ["-", "*", "+"].iter().find_map(|mark| after(line, mark)) {
        return rest;
    }

    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0
        && let Some(rest) = after(&line[digits..], ".").or_else(|| after(&line[digits..], ")"))
    {
        return rest;
    }

    line
}

fn without_box(line: &str) -> (bool, &str) {
    for (mark, done) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
        if let Some(rest) = after(line, mark) {
            return (done, rest);
        }
    }

    (false, line)
}

/// What a conversion answers: the note as it now is, and the body it had, which its undo puts
/// back.
#[derive(Debug, Clone)]
pub struct NoteConversion {
    pub note: DisplayNote,
    pub previous: NoteBody,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notes::fixtures;

    const PYTHON: &str = "#!/usr/bin/env python\nprint(1)";

    fn item(text: &str, done: bool) -> ChecklistItem {
        ChecklistItem {
            text: text.into(),
            done,
        }
    }

    fn note(kind: NoteKind, content: &str) -> Note {
        Note {
            kind,
            content: content.into(),
            ..fixtures::note()
        }
    }

    fn checklist(items: Vec<ChecklistItem>) -> Note {
        Note {
            kind: NoteKind::Checklist,
            content: String::new(),
            items,
            ..fixtures::note()
        }
    }

    fn scene(texts: &[&str]) -> String {
        let objects: Vec<_> = texts
            .iter()
            .map(|text| serde_json::json!({ "type": "textbox", "text": text }))
            .collect();
        serde_json::json!({ "scene": { "objects": objects } }).to_string()
    }

    #[test]
    fn text_kinds_keep_the_text_as_it_is() {
        for from in [NoteKind::Snippet, NoteKind::Note, NoteKind::Calc] {
            for into in [NoteKind::Snippet, NoteKind::Note, NoteKind::Calc] {
                let body = convert(&note(from, "a\n**b**"), into);

                assert_eq!(body.content, "a\n**b**", "{from} → {into}");
                assert!(body.items.is_empty());
                assert_eq!(body.kind, into);
            }
        }
    }

    #[test]
    fn only_a_snippet_reads_its_text_for_a_language() {
        for (into, language) in [
            (NoteKind::Snippet, Language::Py),
            (NoteKind::Note, Language::Txt),
            (NoteKind::Calc, Language::Txt),
            (NoteKind::Checklist, Language::Txt),
        ] {
            assert_eq!(
                convert(&note(NoteKind::Note, PYTHON), into).language,
                language,
                "{into}"
            );
        }
    }

    #[test]
    fn a_text_becomes_one_item_per_line_that_is_not_blank() {
        let body = convert(
            &note(NoteKind::Note, "- [ ] write\n\n  - [x] ship  \n plain"),
            NoteKind::Checklist,
        );

        assert_eq!(body.content, "");
        assert_eq!(
            body.items,
            [
                item("write", false),
                item("ship", true),
                item("plain", false)
            ]
        );
    }

    #[test]
    fn a_todo_list_becomes_a_task_list_in_a_note() {
        let body = convert(
            &checklist(vec![item("write", true), item("ship", false)]),
            NoteKind::Note,
        );

        assert_eq!(body.content, "- [x] write\n- [ ] ship");
        assert!(body.items.is_empty());
    }

    #[test]
    fn a_todo_list_becomes_its_texts_one_a_line_elsewhere() {
        for into in [NoteKind::Snippet, NoteKind::Calc] {
            let body = convert(
                &checklist(vec![item("2 + 2", true), item("3 * 3", false)]),
                into,
            );

            assert_eq!(body.content, "2 + 2\n3 * 3", "{into}");
            assert!(body.items.is_empty());
        }
    }

    #[test]
    fn a_todo_list_kept_a_todo_list_keeps_its_items_and_their_state() {
        let items = vec![item("write", true), item("ship", false)];

        let body = convert(&checklist(items.clone()), NoteKind::Checklist);

        assert_eq!(body.items, items);
        assert_eq!(body.content, "");
    }

    #[test]
    fn a_drawing_gives_its_words_to_a_text_and_to_a_todo_list() {
        let drawing = note(NoteKind::Drawing, &scene(&["Login", "Logout"]));

        assert_eq!(convert(&drawing, NoteKind::Note).content, "Login\nLogout");
        assert_eq!(
            convert(&drawing, NoteKind::Checklist).items,
            [item("Login", false), item("Logout", false)]
        );
    }

    #[test]
    fn a_drawing_kept_a_drawing_keeps_its_scene() {
        let content = scene(&["Login"]);

        let body = convert(&note(NoteKind::Drawing, &content), NoteKind::Drawing);

        assert_eq!(body.content, content);
    }

    #[test]
    fn nothing_written_becomes_a_drawing() {
        let sources = [
            note(NoteKind::Snippet, PYTHON),
            checklist(vec![item("a", false)]),
        ];

        for source in sources {
            let body = convert(&source, NoteKind::Drawing);

            assert_eq!(body.content, "");
            assert!(body.items.is_empty());
        }
    }

    #[test]
    fn the_body_before_a_conversion_is_the_note_s_own() {
        let source = checklist(vec![item("a", true)]);

        assert_eq!(
            NoteBody::of(&source),
            NoteBody {
                kind: NoteKind::Checklist,
                language: Language::Txt,
                content: String::new(),
                items: vec![item("a", true)],
            }
        );
    }

    #[test]
    fn a_list_marker_is_dropped_from_an_item() {
        let items = items_of("- a\n* b\n+ c\n1. d\n12) e\n-   f");

        let texts: Vec<_> = items.iter().map(|item| item.text.as_str()).collect();
        assert_eq!(texts, ["a", "b", "c", "d", "e", "f"]);
    }

    #[test]
    fn a_task_box_is_read_as_the_item_s_state() {
        let items = items_of("[ ] a\n[x] b\n[X] c\n- [x]   d");

        assert_eq!(
            items,
            [
                item("a", false),
                item("b", true),
                item("c", true),
                item("d", true)
            ]
        );
    }

    #[test]
    fn what_only_looks_like_a_marker_is_kept_as_written() {
        let items = items_of("-a\n2024 report\n1.5 kg\n[x]done\n(1) first");

        let texts: Vec<_> = items.iter().map(|item| item.text.as_str()).collect();
        assert_eq!(
            texts,
            ["-a", "2024 report", "1.5 kg", "[x]done", "(1) first"]
        );
        assert!(items.iter().all(|item| !item.done));
    }

    #[test]
    fn a_todo_list_goes_round_a_note_and_back_unchanged() {
        let items = vec![item("One", true), item("Two", false)];

        let as_note = convert(&checklist(items.clone()), NoteKind::Note);
        let back = convert(&note(NoteKind::Note, &as_note.content), NoteKind::Checklist);

        assert_eq!(back.items, items);
    }

    #[test]
    fn a_text_with_nothing_written_gives_no_item() {
        for text in ["", "\n \n\t"] {
            assert!(items_of(text).is_empty(), "{text:?}");
        }
    }

    /// The rich editor writes an empty task as `- [ ] `.
    #[test]
    fn a_line_with_only_a_marker_or_a_box_gives_no_item() {
        let items = items_of("- [ ] \n- [x]\n-\n*  \n+\n1.\n2)\n[ ]\n[X]\nkept");

        assert_eq!(items, [item("kept", false)]);
    }
}
