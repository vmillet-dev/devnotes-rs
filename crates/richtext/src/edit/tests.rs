//! Each operation from Markdown to Markdown, the caret written in it as `¦` and the two ends of a
//! selection as `‹` and `›`: what was read, and where the reference's editor leaves the caret.

use super::*;
use crate::{read, write};

fn open(marked: &str) -> (Document, Selection) {
    let mut document = read(marked);
    if let Some(caret) = take(&mut document, '¦') {
        return (document, Selection::caret(caret));
    }
    let anchor = take(&mut document, '‹').unwrap();
    let head = take(&mut document, '›').unwrap();
    (document, Selection { anchor, head })
}

fn take(document: &mut Document, marker: char) -> Option<Position> {
    for path in tree::leaves(document) {
        let offset = text_of(document, &path)
            .chars()
            .position(|glyph| glyph == marker);
        if let Some(offset) = offset {
            cut(document, &path, offset..offset + 1);
            return Some(at(path, offset));
        }
    }
    None
}

fn text_of(document: &Document, path: &[usize]) -> String {
    match tree::leaf(document, path).unwrap() {
        Leaf::Inlines(content) => inlines::plain(content),
        Leaf::Code(text) => text.clone(),
    }
}

fn shown(document: &Document, selection: &Selection) -> String {
    let mut document = document.clone();
    let (start, end) = ordered(selection);
    if start == end {
        mark_place(&mut document, &start, "¦");
    } else {
        mark_place(&mut document, &end, "›");
        mark_place(&mut document, &start, "‹");
    }
    write(&document)
}

fn mark_place(document: &mut Document, place: &Position, marker: &str) {
    match tree::leaf_mut(document, &place.path) {
        Some(LeafMut::Inlines(content)) => {
            let marks = inlines::marks_at(content, place.offset);
            let text = marker.to_owned();
            inlines::insert(content, place.offset, Inline::Text { text, marks });
        }
        Some(LeafMut::Code(text)) => {
            let byte = text
                .char_indices()
                .nth(place.offset)
                .map_or(text.len(), |(at, _)| at);
            text.insert_str(byte, marker);
        }
        None => panic!("the caret is on no text: {place:?}"),
    }
}

type Edit = fn(&mut Document, &Selection) -> Selection;

#[track_caller]
fn each(edit: Edit, cases: &[(&str, &str)]) {
    for (before, after) in cases {
        let (mut document, selection) = open(before);
        let selection = edit(&mut document, &selection);
        assert_eq!(shown(&document, &selection), *after, "from {before:?}");
    }
}

/// `before` typed in, the caret after it.
fn typed(before: &str, text: &str) -> String {
    let (mut document, selection) = open(before);
    let selection = insert_text(&mut document, &selection, text, &Marks::default());
    shown(&document, &selection)
}

fn pasted(before: &str, html: &str) -> String {
    let (mut document, selection) = open(before);
    let selection = insert_document(&mut document, &selection, crate::from_html(html));
    shown(&document, &selection)
}

fn marked(before: &str, edit: impl Fn(&mut Document, &Selection)) -> String {
    let (mut document, selection) = open(before);
    edit(&mut document, &selection);
    write(&document)
}

// What is selected

#[test]
fn a_selection_reads_the_same_from_either_end() {
    let (document, selection) = open("a‹b\n\nc›d");
    let backward = Selection {
        anchor: selection.head.clone(),
        head: selection.anchor.clone(),
    };

    assert_eq!(ordered(&selection), ordered(&backward));
    assert_eq!(selected_text(&document, &backward), "b\nc");
}

#[test]
fn the_text_selected_is_a_line_a_block() {
    for (marked, text) in [
        ("‹a **b**› c", "a b"),
        ("a‹b\n\n- c\n- d›e", "b\nc\nd"),
        ("# ‹a\n\n```\nb\nc\n```\n\n> d›", "a\nb\nc\nd"),
        ("x\n\n| ‹a | b› |\n| --- | --- |\n| c | d |\n\ny", "a\nb"),
        ("a‹  \n›b", "\n"),
        ("‹é›à", "é"),
    ] {
        let (document, selection) = open(marked);
        assert_eq!(selected_text(&document, &selection), text, "{marked}");
    }
}

#[test]
fn a_copy_keeps_the_markers_of_its_blocks_and_none_of_the_marks() {
    for (marked, text) in [
        ("- ‹one\n- two›", "- one\n- two"),
        ("3. ‹three\n4. four›", "3. three\n4. four"),
        ("- [ ] ‹open\n- [x] done›", "- [ ] open\n- [x] done"),
        ("- ‹one\n  - nested\n- two›", "- one\n  - nested\n- two"),
        ("> ‹quoted\n>\n> again›", "> quoted\n> again"),
        ("# ‹Title\n\n**bold** and `code`›", "Title\nbold and code"),
        ("- ‹one  \n  broken\n- two›", "- one\n  broken\n- two"),
        (
            "- ‹one\n  ```\n  a\n  b\n  ```\n- two›",
            "- one\n  a\n  b\n- two",
        ),
        ("- > ‹one\n  >\n  > two›", "- > one\n  > two"),
        ("> - ‹one\n> - two›", "> - one\n> - two"),
        ("- ‹a\n- - b\n  - c\n- d›", "- a\n- - b\n  - c\n- d"),
        (
            "- ‹a\n- | b | c |\n  | --- | --- |\n- d›",
            "- a\n- b\n  c\n- d",
        ),
        ("‹a\n\n---\n\n![b](c)\n\nd›", "a\nd"),
        ("‹a\n\n| b | c |\n| --- | --- |\n\nd›", "a\nb\nc\nd"),
    ] {
        let (document, selection) = open(marked);
        assert_eq!(copied(&document, &selection), text, "{marked}");
    }
}

#[test]
fn a_copy_cut_inside_items_keeps_their_numbers() {
    let (document, selection) = open("1. first\n2. sec‹ond\n3. th›ird");

    assert_eq!(copied(&document, &selection), "2. ond\n3. th");
}

#[test]
fn a_copy_within_one_item_is_its_text_alone() {
    let (document, selection) = open("1. first\n2. ‹second›\n3. third");

    assert_eq!(copied(&document, &selection), "second");
}

#[test]
fn copied_as_markdown_reads_back_to_the_same_blocks() {
    for markdown in [
        "- ‹one **bold**\n- two›",
        "3. ‹three\n4. four›",
        "- [ ] ‹open\n- [x] done›",
        "- ‹one\n  - nested\n- two›",
        "> ‹quoted›",
        "# ‹Title\n\n**bold** and `code`›",
        "‹a\n\n---\n\n```rust\nb\n```›",
    ] {
        let (document, selection) = open(markdown);
        let copied = copied_markdown(&document, &selection);
        assert_eq!(read(&copied), document, "{markdown} gave {copied}");
    }
}

#[test]
fn copied_as_markdown_the_first_and_the_last_block_are_cut() {
    for (marked, markdown) in [
        ("1. first\n2. ‹second\n3. third›", "2. second\n3. third"),
        ("a‹b\n\n# c›d", "b\n\n# c"),
        ("```js\na‹b\nc›d\n```", "```js\nb\nc\n```"),
        ("- a\n  - b‹c\n- d›e", "- - c\n- d"),
        ("> a‹b\n\nc›", "> b\n\nc"),
        ("a **b‹c** d› e", "**c** d"),
    ] {
        let (document, selection) = open(marked);
        assert_eq!(copied_markdown(&document, &selection), markdown, "{marked}");
    }
}

// Typing

#[test]
fn text_is_typed_at_the_caret() {
    assert_eq!(typed("a¦b", "xé"), "axé¦b");
    assert_eq!(typed("é¦b", "x"), "éx¦b");
    assert_eq!(typed("# a¦", "x"), "# ax¦");
    assert_eq!(typed("- a\n- b¦", "x"), "- a\n- bx¦");
    assert_eq!(typed("a¦", ""), "a¦");
}

#[test]
fn text_is_typed_over_what_is_selected() {
    assert_eq!(typed("a‹bc›d", "x"), "ax¦d");
    assert_eq!(typed("a‹b\n\nc›d", "x"), "ax¦d");
    assert_eq!(typed("a‹bc›d", ""), "a¦d");
}

#[test]
fn text_is_typed_with_the_marks_given() {
    let (mut document, selection) = open("ab¦");
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };

    let after = insert_text(&mut document, &selection, "c", &bold);
    assert_eq!(shown(&document, &after), "ab**c¦**");
}

#[test]
fn each_line_typed_is_a_block_or_an_item() {
    assert_eq!(typed("a¦b", "x\ny"), "ax\n\ny¦b");
    assert_eq!(typed("- a¦", "\nb"), "- a\n- b¦");
    assert_eq!(typed("a¦", "\n\nb"), "a\n\n\n\nb¦");
}

#[test]
fn lines_typed_in_a_code_block_stay_in_it() {
    assert_eq!(typed("```\né¦b\n```", "x\ny"), "```\néx\ny¦b\n```");
    assert_eq!(typed("```\na¦\n```", "\n\n\nb"), "```\na\n\n\nb¦\n```");
}

#[test]
fn a_line_typed_in_a_cell_is_a_break() {
    assert_eq!(typed("| a¦ |\n| --- |", "\nb"), "| a<br>b¦ |\n| ------- |");
}

#[test]
fn shift_enter_is_a_break_inside_the_block() {
    each(
        hard_break,
        &[
            ("a¦b", "a  \n¦b"),
            ("a‹b›c", "a  \n¦c"),
            ("- a¦b", "- a  \n  ¦b"),
            ("```\na¦b\n```", "```\na\n¦b\n```"),
        ],
    );
}

// Pasting a page

#[test]
fn one_paragraph_pasted_goes_into_the_text_with_its_marks() {
    assert_eq!(pasted("a¦b", "<b>x</b>"), "a**x¦**b");
    assert_eq!(pasted("a‹b›c", "<p>xy</p>"), "axy¦c");
    assert_eq!(pasted("# a¦", "<i>x</i>"), "# a*x¦*");
    assert_eq!(pasted("- a¦", "x"), "- ax¦");
}

#[test]
fn blocks_pasted_go_between_the_two_halves() {
    let page = "<h2>T</h2><ul><li>u</li></ul>";
    assert_eq!(pasted("a¦b", page), "a\n\n## T\n\n- u\n\n¦b");
    assert_eq!(pasted("a‹x›b", page), "a\n\n## T\n\n- u\n\n¦b");
    assert_eq!(pasted("a¦\n\nb", page), "a\n\n## T\n\n- u\n\n¦b");
    assert_eq!(pasted("x\n\n¦b", page), "x\n\n## T\n\n- u\n\n¦b");
}

/// An empty half is not kept, except the one to type in at the end.
#[test]
fn blocks_pasted_leave_no_empty_paragraph_behind() {
    let (mut document, _) = open("a¦");
    document.blocks = vec![Block::Paragraph(Vec::new())];
    let page = crate::from_html("<h2>T</h2><p>x</p>");

    let after = insert_document(&mut document, &caret(vec![0], 0), page);
    assert_eq!(shown(&document, &after), "## T\n\nx\n\n¦");
}

#[test]
fn blocks_pasted_in_an_item_stay_in_the_list() {
    assert_eq!(
        pasted("- a¦b", "<h2>T</h2><p>x</p>"),
        "- a\n- ## T\n  x\n\n  ¦b",
    );
}

#[test]
fn a_page_pasted_in_code_or_in_a_cell_is_its_markdown() {
    assert_eq!(pasted("```\na¦\n```", "<b>x</b>"), "```\na**x**¦\n```");
    assert_eq!(pasted("| a¦ |\n| --- |", "<p>x</p>"), "| ax¦ |\n| --- |",);
}

// Deleting what is selected

#[test]
fn a_selection_inside_a_block_is_taken_out() {
    each(
        delete_selection,
        &[
            ("a‹bc›d", "a¦d"),
            ("‹abc›", "¦"),
            ("```\na‹b\nc›d\n```", "```\na¦d\n```"),
            ("a¦b", "a¦b"),
        ],
    );
}

#[test]
fn a_selection_across_blocks_is_taken_out_and_its_ends_joined() {
    each(
        delete_selection,
        &[
            ("a‹b\n\nc›d", "a¦d"),
            ("a‹bc\n\n- un\n- deux\n\n---\n\nf›in", "a¦in"),
            ("a‹b\n\n![x](y)\n\nc›d", "a¦d"),
            ("# a‹b\n\nc›d", "# a¦d"),
            ("a‹b\n\n```\nc›d\n```", "a¦d"),
            ("```\na‹b\n```\n\nc›d", "```\na¦d\n```"),
            ("- a‹b\n- c›d\n- e", "- a¦d\n- e"),
            ("- a\n- b‹c\n\nd›e", "- a\n- b¦e"),
            ("a‹b\n\n> c›d\n>\n> e", "a¦d\n\n> e"),
            ("‹a\n\nb›", "¦"),
        ],
    );
}

/// A cell is emptied, never taken out of its row.
#[test]
fn a_selection_that_covers_cells_empties_them() {
    each(
        delete_selection,
        &[
            (
                "| a‹b | c |\n| --- | --- |\n| d | e›f |",
                "| a¦f |     |\n| --- | --- |\n|     |     |",
            ),
            (
                "| a | b‹c |\n| --- | --- |\n| d | e |\n\nf›g",
                "| a   | b¦g |\n| --- | --- |\n|     |     |",
            ),
        ],
    );
}

// Enter

#[test]
fn enter_splits_a_paragraph() {
    each(
        split,
        &[
            ("a¦b", "a\n\n¦b"),
            ("a¦", "a\n\n¦"),
            ("a‹b›c", "a\n\n¦c"),
            ("**a¦b**", "**a**\n\n**¦b**"),
        ],
    );
}

#[test]
fn enter_in_a_heading_keeps_its_level_and_at_its_end_opens_a_paragraph() {
    each(
        split,
        &[
            ("## a¦b", "## a\n\n## ¦b"),
            ("## a¦\n\nb", "## a\n\n¦\n\nb"),
        ],
    );
}

#[test]
fn enter_in_an_item_adds_one_under_it() {
    each(
        split,
        &[
            ("- a¦b\n- c", "- a\n- ¦b\n- c"),
            ("1. a¦", "1. a\n2. ¦"),
            ("- [x] a¦b", "- [x] a\n- [ ] ¦b"),
            ("- a\n  - b¦", "- a\n  - b\n  - ¦"),
        ],
    );
}

#[test]
fn enter_in_a_second_paragraph_of_an_item_stays_in_it() {
    each(split, &[("- a\n\n  b¦c", "- a\n\n  b\n\n  ¦c")]);
}

#[test]
fn enter_in_an_empty_item_leaves_the_list() {
    each(
        split,
        &[
            ("- a\n- ¦", "- a\n\n¦"),
            ("- a\n- ¦\n- b", "- a\n\n¦\n\n- b"),
            ("- a\n  - ¦", "- a\n- ¦"),
            ("- ¦", "¦"),
        ],
    );
}

#[test]
fn enter_in_an_empty_paragraph_of_a_quote_leaves_it() {
    each(
        split,
        &[
            ("> a\n>\n> ¦", "> a\n\n¦"),
            ("> ¦", "¦"),
            ("> a¦", "> a\n>\n> ¦"),
        ],
    );
}

#[test]
fn enter_in_a_cell_is_a_break() {
    each(split, &[("| a¦b |\n| --- |", "| a<br>¦b |\n| ------- |")]);
}

#[test]
fn enter_in_a_code_block_is_a_line_of_it() {
    each(
        split,
        &[
            ("```\na¦b\n```", "```\na\n¦b\n```"),
            ("```\na\n¦\n\nb\n```", "```\na\n\n¦\n\nb\n```"),
            ("```\na¦\n\n\n```", "```\na\n¦\n\n\n```"),
        ],
    );
}

#[test]
fn a_third_enter_at_the_end_of_a_code_block_leaves_it() {
    let (mut document, mut selection) = open("```rust\na¦\n```");
    for _ in 0..2 {
        selection = split(&mut document, &selection);
        assert_eq!(selection.head.path, [0]);
    }
    selection = split(&mut document, &selection);

    assert_eq!(shown(&document, &selection), "```rust\na\n```\n\n¦");
}

#[test]
fn a_code_block_is_left_for_a_paragraph_beside_it() {
    for (before, after) in [
        ("```\na¦\n```\n\nb", "```\na\n```\n\n¦\n\nb"),
        ("- a\n  ```\n  b¦\n  ```", "- a\n  ```\n  b\n  ```\n  ¦"),
        ("> ```\n> a¦\n> ```", "> ```\n> a\n> ```\n>\n> ¦"),
    ] {
        let (mut document, selection) = open(before);
        let left = leave_code(&mut document, &selection).unwrap();
        assert_eq!(shown(&document, &left), after);
    }
    let (mut document, selection) = open("a¦");
    assert_eq!(leave_code(&mut document, &selection), None);
}

#[test]
fn a_paragraph_left_empty_after_a_code_block_is_not_written() {
    let (mut document, selection) = open("```\na¦\n```");
    leave_code(&mut document, &selection);

    assert_eq!(write(&document), "```\na\n```");
}

// Items

#[test]
fn an_item_lifted_at_the_top_leaves_the_list_cut_in_two() {
    each(
        lift_item,
        &[
            ("- a\n- b¦b\n- c", "- a\n\nb¦b\n\n- c"),
            ("- ¦a\n- b", "¦a\n\n- b"),
            ("- a\n- ¦b", "- a\n\n¦b"),
            ("- ¦a", "¦a"),
            ("1. a\n2. ¦b\n   - c", "1. a\n\n¦b\n\n- c"),
            ("> - ¦a", "> ¦a"),
            ("- a\n\n  b¦\n- c", "a\n\nb¦\n\n- c"),
            ("- a\n  > b¦", "a\n\n> b¦"),
            ("a¦", "a¦"),
        ],
    );
}

#[test]
fn a_nested_item_lifted_is_one_of_the_list_above_and_takes_the_ones_after_it() {
    each(
        lift_item,
        &[
            ("- a\n  - b¦b\n- c", "- a\n- b¦b\n- c"),
            ("- a\n  - b\n\n    c¦", "- a\n- b\n\n  c¦"),
            ("- a\n  - ¦b\n  - c\n- d", "- a\n- ¦b\n  - c\n- d"),
            ("- a\n  - b\n  - ¦c", "- a\n  - b\n- ¦c"),
        ],
    );
}

#[test]
fn an_item_sunk_goes_under_the_one_above() {
    each(
        sink_item,
        &[
            ("- a\n- b¦\n- c", "- a\n  - b¦\n- c"),
            ("- a\n  - b\n- c¦", "- a\n  - b\n  - c¦"),
            ("- a\n  1. b\n- c¦", "- a\n  1. b\n  - c¦"),
            ("- a\n- b\n  - c¦\n- d", "- a\n- b\n  - c¦\n- d"),
            ("- a\n- b\n\n  c¦", "- a\n  - b\n\n    c¦"),
        ],
    );
}

#[test]
fn a_first_item_and_what_is_no_item_are_not_sunk() {
    each(sink_item, &[("- a¦\n- b", "- a¦\n- b"), ("a¦", "a¦")]);
}

// Backspace

#[test]
fn backspace_takes_the_glyph_before_or_what_is_selected() {
    each(
        delete_backward,
        &[
            ("aé¦b", "a¦b"),
            ("a‹bc›d", "a¦d"),
            ("```\na\n¦b\n```", "```\na¦b\n```"),
            ("- a¦b", "- ¦b"),
        ],
    );
}

#[test]
fn backspace_at_a_block_s_start_joins_it_to_the_one_before() {
    each(
        delete_backward,
        &[
            ("a\n\n¦b", "a¦b"),
            ("# a\n\n¦b", "# a¦b"),
            ("- a\n- b\n\n¦c", "- a\n- b¦c"),
            ("> a\n\n¦b", "> a¦b"),
            ("- a\n\n  ¦b", "- a¦b"),
            ("¦a", "¦a"),
        ],
    );
}

#[test]
fn backspace_at_an_item_s_start_lifts_it() {
    each(
        delete_backward,
        &[("- a\n- ¦b", "- a\n\n¦b"), ("- a\n  - ¦b", "- a\n- ¦b")],
    );
}

#[test]
fn backspace_at_a_heading_s_start_makes_it_a_paragraph() {
    each(delete_backward, &[("a\n\n## ¦b", "a\n\n¦b")]);
}

#[test]
fn backspace_after_an_image_or_a_rule_takes_it_out() {
    each(
        delete_backward,
        &[
            ("a\n\n---\n\n¦b", "a\n\n¦b"),
            ("![x](y)\n\n¦b", "¦b"),
            ("> ![x](y)\n\n¦b", "¦b"),
            ("- a\n\n  ---\n\n¦b", "- a\n\n¦b"),
            ("a\n\n> ![x](y)\n\n¦b", "a\n\n¦b"),
        ],
    );
}

#[test]
fn backspace_at_the_start_of_a_cell_or_of_code_or_after_one_does_nothing() {
    for before in [
        "a\n\n| ¦b |\n| --- |",
        "a\n\n```\n¦b\n```",
        "| a |\n| --- |\n\n¦b",
        "```\na\n```\n\n¦b",
    ] {
        let (mut document, selection) = open(before);
        let after = delete_backward(&mut document, &selection);
        assert_eq!((document, after), open(before), "{before}");
    }
}

// Delete

#[test]
fn delete_takes_the_glyph_after_or_what_is_selected() {
    each(
        delete_forward,
        &[
            ("a¦éb", "a¦b"),
            ("a‹bc›d", "a¦d"),
            ("```\na¦\nb\n```", "```\na¦b\n```"),
        ],
    );
}

#[test]
fn delete_at_a_block_s_end_joins_the_next_onto_it() {
    each(
        delete_forward,
        &[
            ("a¦\n\nb", "a¦b"),
            ("a¦\n\n- b\n- c", "a¦b\n\n- c"),
            ("a¦\n\n---\n\nb", "a¦\n\nb"),
            ("```\na¦\n```\n\nb", "```\na¦\n```\n\nb"),
            ("a¦\n\n![x](y)", "a¦\n\n![x](y)"),
            ("a¦", "a¦"),
        ],
    );
}

#[test]
fn delete_never_joins_a_cell() {
    for before in [
        "a¦\n\n| b |\n| --- |",
        "| a¦ | b |\n| --- | --- |",
        "| a¦ |\n| --- |\n\nb",
    ] {
        let (mut document, selection) = open(before);
        let after = delete_forward(&mut document, &selection);
        assert_eq!((document, after), open(before), "{before}");
    }
}

// Marks

#[test]
fn a_mark_is_put_over_a_selection_and_taken_off_it() {
    let bold = |marked_text: &str| {
        marked(marked_text, |document, selection| {
            toggle_mark(document, selection, &Mark::Bold);
        })
    };

    assert_eq!(bold("a‹b\n\nc›d"), "a**b**\n\n**c**d");
    assert_eq!(bold("a‹**b**\n\n**c**›d"), "ab\n\ncd");
    assert_eq!(bold("a‹**b**c›"), "a**bc**");
    assert_eq!(bold("‹**a**  \n**b**›"), "a  \nb");
    assert_eq!(
        bold("‹**a**\n\n```\nb\n```\n\n**c**›"),
        "a\n\n```\nb\n```\n\nc"
    );
}

#[test]
fn a_link_is_put_over_a_selection_and_taken_off_it() {
    let link = |marked_text: &str, href: Option<&str>| {
        marked(marked_text, |document, selection| {
            set_mark(
                document,
                selection,
                &Mark::Link(href.map(str::to_owned)),
                true,
            );
        })
    };

    assert_eq!(
        link("a ‹b› c", Some("https://a.fr")),
        "a [b](https://a.fr) c"
    );
    assert_eq!(link("a [‹b›](https://a.fr) c", None), "a b c");
}

// Blocks

#[test]
fn each_paragraph_and_heading_selected_becomes_a_heading_or_a_paragraph() {
    let heading = |marked_text: &str, level| {
        marked(marked_text, |document, selection| {
            set_heading(document, selection, level);
        })
    };

    assert_eq!(heading("a¦", Some(2)), "## a");
    assert_eq!(heading("## a¦", None), "a");
    assert_eq!(heading("‹a\n\n# b›\n\nc", Some(3)), "### a\n\n### b\n\nc");
    assert_eq!(heading("```\na¦\n```", Some(1)), "```\na\n```");
    assert_eq!(heading("| a¦ |\n| --- |", Some(1)), "| a   |\n| --- |");
}

#[test]
fn a_paragraph_or_a_heading_becomes_a_list_of_one() {
    each(
        to_bullets,
        &[("a¦b", "- a¦b"), ("# a¦", "- # a¦"), ("> a¦", "> - a¦")],
    );
}

#[test]
fn a_list_of_another_kind_changes_kind_whole() {
    each(
        to_bullets,
        &[("1. a\n2. b¦", "- a\n- b¦"), ("- [x] a¦", "- a¦")],
    );
    each(
        |document, selection| toggle_list(document, selection, ListKind::Task),
        &[("- a¦\n- b", "- [ ] a¦\n- [ ] b")],
    );
}

/// A numbered list is one from whatever number.
#[test]
fn a_list_of_the_kind_asked_is_undone_whole() {
    each(
        to_bullets,
        &[
            ("- a\n- b¦\n- c", "a\n\nb¦\n\nc"),
            ("- a\n\n  b\n- c\n\n  d¦", "a\n\nb\n\nc\n\nd¦"),
            ("- a\n  - b¦", "- a\n\n  b¦"),
            ("- a\n  - b\n- c¦", "a\n\n- b\n\nc¦"),
        ],
    );
    each(
        |document, selection| toggle_list(document, selection, ListKind::Ordered { start: 1 }),
        &[("3. a¦", "a¦")],
    );
}

#[test]
fn code_and_cells_become_no_list() {
    for before in ["```\na¦\n```", "| a¦ |\n| --- |"] {
        let (mut document, selection) = open(before);
        let after = to_bullets(&mut document, &selection);
        assert_eq!((document, after), open(before), "{before}");
    }
}

fn to_bullets(document: &mut Document, selection: &Selection) -> Selection {
    toggle_list(document, selection, ListKind::Bullet)
}

#[test]
fn a_block_goes_into_a_quote_and_a_quote_is_undone() {
    each(
        toggle_quote,
        &[
            ("a¦\n\nb", "> a¦\n\nb"),
            ("- a\n- b¦", "> - a\n> - b¦"),
            ("x\n\n> a\n>\n> - b¦", "x\n\na\n\n- b¦"),
        ],
    );
}

#[test]
fn a_task_is_ticked_and_unticked() {
    let tick = |list: &[usize], item: usize| {
        let mut document = read("a\n\n- [ ] b\n- [x] c");
        toggle_task(&mut document, list, item);
        write(&document)
    };

    assert_eq!(tick(&[1], 0), "a\n\n- [x] b\n- [x] c");
    assert_eq!(tick(&[1], 1), "a\n\n- [ ] b\n- [ ] c");
    for (list, item) in [(&[0][..], 0), (&[1], 2), (&[2], 0), (&[], 0)] {
        assert_eq!(tick(list, item), "a\n\n- [ ] b\n- [x] c");
    }
}

#[test]
fn a_paragraph_becomes_code_and_code_a_paragraph_its_lines_kept() {
    each(
        toggle_code_block,
        &[
            ("a  \nb¦", "```\na\nb¦\n```"),
            ("```\n¦\n```", "¦"),
            ("```js\na\n\nb¦\n```", "a  \n  \nb¦"),
            ("# a¦", "# a¦"),
        ],
    );
    each(
        |document, selection| set_code_block(document, selection, "js".to_owned()),
        &[("**a**¦", "```js\na¦\n```"), ("# a¦", "# a¦")],
    );
}

#[test]
fn a_fence_takes_a_language() {
    let in_rust = |marked_text: &str| {
        marked(marked_text, |document, selection| {
            set_language(document, selection, "rust".to_owned());
        })
    };

    assert_eq!(in_rust("```js\na¦\n```"), "```rust\na\n```");
    assert_eq!(in_rust("a¦"), "a");
}

#[test]
fn shift_tab_in_code_takes_a_level_off_the_caret_s_line() {
    let outdent: Edit = |document, selection| outdent_code(document, selection, "    ");
    each(
        outdent,
        &[
            ("```\n    a¦\n```", "```\na¦\n```"),
            ("```\n      a¦\n```", "```\n  a¦\n```"),
            ("```\n  a¦\n```", "```\na¦\n```"),
            ("```\n  ¦  a\n```", "```\n¦a\n```"),
            (
                "```\n    a\n    b¦\n    c\n```",
                "```\n    a\nb¦\n    c\n```",
            ),
            ("```\n    a\n¦    b\n```", "```\n    a\n¦b\n```"),
            ("```\na¦\n    b\n```", "```\na¦\n    b\n```"),
            ("a¦", "a¦"),
        ],
    );
    each(
        |document, selection| outdent_code(document, selection, "\t"),
        &[
            ("```\n\t\ta¦\n```", "```\n\ta¦\n```"),
            ("```\n  a¦\n```", "```\n a¦\n```"),
        ],
    );
}

#[test]
fn a_rule_takes_the_paragraph_s_place_what_follows_under_it() {
    each(
        replace_with_rule,
        &[
            ("a\n\n¦b\n\nc", "a\n\n---\n\n¦b\n\nc"),
            ("a¦", "---\n\n¦"),
            ("- ¦a", "- \n  ---\n  ¦a"),
        ],
    );
}

#[test]
fn a_rule_goes_after_the_top_block() {
    each(
        insert_rule,
        &[
            ("a¦\n\nb", "a\n\n---\n\n¦\n\nb"),
            ("- a¦\n- b\n\nc", "- a\n- b\n\n---\n\n¦\n\nc"),
        ],
    );
}
