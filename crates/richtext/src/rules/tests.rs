//! Each rule typed a `char` at a time, as the editor runs it after every one.

use super::*;
use crate::model::{Marks, Position};
use crate::{read, write};

/// What `markdown` holds once `text` is typed at the end of its last text, each rule applied as
/// it closes.
fn typed_in(markdown: &str, text: &str) -> Document {
    let mut document = read(markdown);
    if document.blocks.is_empty() {
        document.blocks.push(Block::Paragraph(Vec::new()));
    }
    let path = tree::leaves(&document).pop().unwrap();
    let offset = tree::leaf(&document, &path).unwrap().len();
    let mut selection = Selection::caret(Position { path, offset });
    for glyph in text.chars() {
        let glyph = glyph.to_string();
        selection = edit::insert_text(&mut document, &selection, &glyph, &Marks::default());
        if let Some(applied) = after_typing(&mut document, &selection) {
            selection = applied.selection;
        }
    }
    document
}

fn typed(text: &str) -> String {
    write(&typed_in("", text))
}

/// Read back, what was typed is one paragraph of that text.
fn stays(text: &str) -> bool {
    let expected = Block::Paragraph(vec![Inline::text(text)]);
    typed_in("", text).blocks == [expected]
}

#[test]
fn a_paragraph_s_start_becomes_the_block_it_writes() {
    for (text, markdown) in [
        ("# a", "# a"),
        ("###### a", "###### a"),
        ("> a", "> a"),
        (" > a", "> a"),
        ("- a", "- a"),
        ("+ a", "- a"),
        ("* a", "- a"),
        ("1. a", "1. a"),
        ("12. a", "12. a"),
        ("[] a", "- [ ] a"),
        ("[ ] a", "- [ ] a"),
        ("[(] a", "- [ ] a"),
        ("[x] a", "- [x] a"),
        ("``` a", "```\na\n```"),
        ("~~~ a", "```\na\n```"),
        ("```sql a", "```sql\na\n```"),
        ("---", "---"),
        ("—-", "---"),
        ("___ ", "---"),
        ("*** ", "---"),
    ] {
        assert_eq!(typed(text), markdown, "{text}");
    }
}

#[test]
fn a_start_that_writes_no_block_stays_text() {
    for text in [
        "####### a",
        "#a",
        "a # b",
        "a - b",
        "1 . a",
        "1) a",
        ". a",
        "a1. b",
        "-a",
        "--",
        "__ ",
        "** ",
        "[y] a",
        "[xx] a",
        "```C a",
        ">a",
        "a > b",
        "a ---",
        "—— ",
    ] {
        let document = typed_in("", text);
        assert!(
            matches!(document.blocks.as_slice(), [Block::Paragraph(_)]),
            "{text}: {document:?}"
        );
    }
}

/// The rule reads what is before the caret; what is after it stays in the block.
#[test]
fn a_rule_typed_before_a_text_keeps_it() {
    let mut document = read("a");
    let start = Selection::caret(Position {
        path: vec![0],
        offset: 0,
    });
    let hash = edit::insert_text(&mut document, &start, "# ", &Marks::default());

    let applied = after_typing(&mut document, &hash).unwrap();
    assert_eq!(write(&document), "# a");
    assert_eq!(applied.selection, start);
    assert_eq!(applied.mark, None);
}

#[test]
fn a_block_rule_is_for_a_paragraph_alone() {
    for markdown in ["# ", "| a |\n| --- |", "```\n```"] {
        let after = typed_in(markdown, "# ");
        let path = tree::leaves(&after).pop().unwrap();
        let text = match tree::leaf(&after, &path) {
            Some(Leaf::Inlines(content)) => inlines::plain(content),
            Some(Leaf::Code(text)) => text.clone(),
            None => String::new(),
        };
        assert!(text.ends_with("# "), "{markdown}: {text:?}");
    }
}

#[test]
fn a_rule_in_an_item_is_of_that_item() {
    for (text, markdown) in [
        ("- # a", "- # a"),
        ("- [ ] a", "- [ ] a"),
        ("- [x] a", "- [x] a"),
        ("- 1. a", "1. a"),
        ("- ```js a", "- ```js\n  a\n  ```"),
    ] {
        assert_eq!(typed(text), markdown, "{text}");
    }
}

#[test]
fn a_mark_closed_at_the_caret_is_put_on_what_it_encloses() {
    for (text, markdown) in [
        ("**a b**", "**a b**"),
        ("du **gras** ici", "du **gras** ici"),
        ("__a__", "**a**"),
        ("un *mot*", "un *mot*"),
        ("un _mot_", "un *mot*"),
        ("~~a~~", "~~a~~"),
        ("a `b` c", "a `b` c"),
        ("a`b`", "a`b`"),
        ("`a b `", "`a b `"),
        ("**é**x", "**é**x"),
    ] {
        assert_eq!(typed(text), markdown, "{text}");
    }
}

/// What is typed next does not wear it.
#[test]
fn the_mark_applied_is_named() {
    for (text, mark) in [
        ("**a**", Mark::Bold),
        ("*a*", Mark::Italic),
        ("~~a~~", Mark::Strike),
        ("`a`", Mark::Code),
    ] {
        let mut document = read("");
        document
            .blocks
            .push(Block::Paragraph(vec![Inline::text(text)]));
        let end = Position {
            path: vec![0],
            offset: text.chars().count(),
        };

        let applied = after_typing(&mut document, &Selection::caret(end)).unwrap();
        assert_eq!(applied.mark, Some(mark), "{text}");
        assert_eq!(
            applied.selection,
            Selection::caret(Position {
                path: vec![0],
                offset: 1
            })
        );
    }
}

#[test]
fn what_encloses_nothing_or_stands_in_a_word_stays_text() {
    for text in [
        "2 * 3 * 4",
        "2 *3 * 4",
        "2 * 3* 4",
        "a*b*",
        "snake_case_name",
        "a**b**",
        "a~~b~~",
        "****",
        "** **",
        "a * *",
        "~~~~",
        "~a~",
        "`",
        "``",
        "``a`",
        "** a",
        "*a",
        "__",
        "_ _",
        "**a*",
    ] {
        assert!(stays(text), "{text}: {:?}", typed_in("", text));
    }
}

#[test]
fn nothing_is_read_inside_code() {
    let mut document = read("`a *b`");
    let code = Marks {
        code: true,
        ..Marks::default()
    };
    let end = Selection::caret(Position {
        path: vec![0],
        offset: 4,
    });

    let after = edit::insert_text(&mut document, &end, "*", &code);
    assert!(after_typing(&mut document, &after).is_none());
    assert_eq!(write(&document), "`a *b*`");
}

#[test]
fn nothing_is_read_over_a_selection_or_off_a_text() {
    let mut document = read("*a*");
    let place = |path: usize, offset| Position {
        path: vec![path],
        offset,
    };
    document.blocks = vec![Block::Paragraph(vec![Inline::text("*a*")])];

    let selected = Selection {
        anchor: place(0, 0),
        head: place(0, 3),
    };
    assert!(after_typing(&mut document, &selected).is_none());
    assert!(after_typing(&mut document, &Selection::caret(place(4, 0))).is_none());
    let mut code = read("```\n*a*\n```");
    assert!(after_typing(&mut code, &Selection::caret(place(0, 3))).is_none());
}

/// Under a hundred billion billions: past that, a number has no start of its own.
#[test]
fn a_number_too_long_to_hold_starts_at_one() {
    assert_eq!(typed(&format!("{}. a", "9".repeat(30))), "1. a");
}

/// Enter has opened the next item already: its marker typed by habit is not a second one.
#[test]
fn a_marker_typed_in_its_own_list_or_quote_is_only_taken_out() {
    for (markdown, marker, after) in [
        ("- a\n- b", "- ", "- a\n- b\n- c"),
        ("1. a\n2. b", "3. ", "1. a\n2. b\n3. c"),
        ("- [ ] a", "[ ] ", "- [ ] a\n- [ ] c"),
        ("- [ ] a", "[x] ", "- [ ] a\n- [x] c"),
        ("> a", "> ", "> a\n>\n> c"),
        ("- a", "[ ] ", "- [ ] a\n- [ ] c"),
        ("- a", "1. ", "1. a\n2. c"),
    ] {
        let mut document = read(markdown);
        let path = tree::leaves(&document).pop().unwrap();
        let end = Selection::caret(Position { path, offset: 1 });
        let mut selection = edit::split(&mut document, &end);
        for glyph in format!("{marker}c").chars() {
            let glyph = glyph.to_string();
            selection = edit::insert_text(&mut document, &selection, &glyph, &Marks::default());
            if let Some(applied) = after_typing(&mut document, &selection) {
                selection = applied.selection;
            }
        }
        assert_eq!(write(&document), after, "{marker:?} in {markdown:?}");
    }
}
