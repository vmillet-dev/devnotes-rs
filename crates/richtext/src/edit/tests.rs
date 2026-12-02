//! Each operation from Markdown to Markdown, the caret where the reference's editor leaves it.

use super::*;
use crate::{read, write};

fn caret_at(path: &[usize], offset: usize) -> Selection {
    caret(path.to_vec(), offset)
}

fn range(from: (&[usize], usize), to: (&[usize], usize)) -> Selection {
    Selection {
        anchor: at(from.0.to_vec(), from.1),
        head: at(to.0.to_vec(), to.1),
    }
}

#[test]
fn typing_writes_at_the_caret_with_its_marks_and_a_line_splits() {
    let mut document = read("ab");
    let bold = Marks {
        bold: true,
        ..Marks::default()
    };
    let after = insert_text(&mut document, &caret_at(&[0], 2), "c", &bold);
    assert_eq!(write(&document), "ab**c**");
    assert_eq!(after, caret_at(&[0], 3));
    let after = insert_text(&mut document, &after, "\nd", &Marks::default());
    assert_eq!(write(&document), "ab**c**\n\nd");
    assert_eq!(after, caret_at(&[1], 1));
}

#[test]
fn enter_splits_a_paragraph_and_a_heading_ends_into_a_paragraph() {
    let mut document = read("# Titre\n\nabcd");
    let after = split(&mut document, &caret_at(&[1], 2));
    assert_eq!(write(&document), "# Titre\n\nab\n\ncd");
    assert_eq!(after, caret_at(&[2], 0));
    let after = split(&mut document, &caret_at(&[0], 5));
    assert_eq!(after, caret_at(&[1], 0));
    assert_eq!(
        write(&document),
        "# Titre\n\n\n\nab\n\ncd",
        "an empty paragraph under it"
    );
}

#[test]
fn enter_in_an_item_adds_one_and_in_an_empty_one_leaves_the_list() {
    let mut document = read("- un\n- deux");
    let after = split(&mut document, &caret_at(&[0, 1, 0], 4));
    assert_eq!(after, caret_at(&[0, 2, 0], 0));
    let after = split(&mut document, &after);
    assert_eq!(after, caret_at(&[1], 0));
    assert!(matches!(&document.blocks[1], Block::Paragraph(content) if content.is_empty()));
    assert_eq!(write(&document), "- un\n- deux");
}

#[test]
fn backspace_lifts_an_item_and_joins_two_paragraphs() {
    let mut document = read("- un\n- deux\n- trois");
    let after = delete_backward(&mut document, &caret_at(&[0, 1, 0], 0));
    assert_eq!(write(&document), "- un\n\ndeux\n\n- trois");
    assert_eq!(after, caret_at(&[1], 0));
    let after = delete_backward(&mut document, &after);
    assert_eq!(write(&document), "- undeux\n\n- trois");
    assert_eq!(after, caret_at(&[0, 0, 0], 2));
}

#[test]
fn tab_nests_an_item_under_the_one_above_and_shift_tab_takes_it_back() {
    let mut document = read("- un\n- deux\n- trois");
    let after = sink_item(&mut document, &caret_at(&[0, 1, 0], 1));
    assert_eq!(write(&document), "- un\n  - deux\n- trois");
    assert_eq!(after, caret_at(&[0, 0, 1, 0, 0], 1));
    let after = lift_item(&mut document, &after);
    assert_eq!(write(&document), "- un\n- deux\n- trois");
    assert_eq!(after, caret_at(&[0, 1, 0], 1));
}

#[test]
fn a_selection_across_blocks_is_taken_out_and_its_ends_joined() {
    let mut document = read("abc\n\n- un\n- deux\n\n---\n\nfin");
    let after = delete_selection(&mut document, &range((&[0], 1), (&[3], 1)));
    assert_eq!(write(&document), "ain");
    assert_eq!(after, caret_at(&[0], 1));
}

#[test]
fn a_mark_toggles_over_a_selection_across_two_paragraphs() {
    let mut document = read("ab\n\ncd");
    let selection = range((&[0], 1), (&[1], 1));
    toggle_mark(&mut document, &selection, &Mark::Bold);
    assert_eq!(write(&document), "a**b**\n\n**c**d");
    toggle_mark(&mut document, &selection, &Mark::Bold);
    assert_eq!(write(&document), "ab\n\ncd");
}

#[test]
fn headings_lists_and_quotes_come_and_go() {
    let mut document = read("un");
    set_heading(&mut document, &caret_at(&[0], 0), Some(2));
    assert_eq!(write(&document), "## un");
    set_heading(&mut document, &caret_at(&[0], 0), None);
    let after = toggle_list(&mut document, &caret_at(&[0], 1), ListKind::Bullet);
    assert_eq!(write(&document), "- un");
    let after = toggle_list(&mut document, &after, ListKind::Ordered { start: 1 });
    assert_eq!(write(&document), "1. un");
    let after = toggle_list(&mut document, &after, ListKind::Ordered { start: 1 });
    assert_eq!(write(&document), "un");
    let after = toggle_quote(&mut document, &after);
    assert_eq!(write(&document), "> un");
    toggle_quote(&mut document, &after);
    assert_eq!(write(&document), "un");
}

#[test]
fn a_task_is_ticked_and_the_selection_read_as_text() {
    let mut document = read("- [ ] fait\n\nfin");
    toggle_task(&mut document, &[0], 0);
    assert_eq!(write(&document), "- [x] fait\n\nfin");
    let text = selected_text(&document, &range((&[0, 0, 0], 2), (&[1], 2)));
    assert_eq!(text, "it\nfi");
}

#[test]
fn delete_joins_the_next_block_and_backspace_takes_a_rule_out() {
    let mut document = read("ab\n\ncd");
    let after = delete_forward(&mut document, &caret_at(&[0], 2));
    assert_eq!(write(&document), "abcd");
    assert_eq!(after, caret_at(&[0], 2));
    let after = delete_forward(&mut document, &caret_at(&[0], 1));
    assert_eq!(write(&document), "acd");
    assert_eq!(after, caret_at(&[0], 1));

    let mut document = read("un\n\n---\n\ndeux");
    let after = delete_backward(&mut document, &caret_at(&[2], 0));
    assert_eq!(write(&document), "un\n\ndeux");
    assert_eq!(after, caret_at(&[1], 0));
}

#[test]
fn a_heading_at_its_start_becomes_a_paragraph_and_a_break_is_typed() {
    let mut document = read("## Titre");
    delete_backward(&mut document, &caret_at(&[0], 0));
    assert_eq!(write(&document), "Titre");
    let after = hard_break(&mut document, &caret_at(&[0], 2));
    assert_eq!(write(&document), "Ti  \ntre");
    assert_eq!(after, caret_at(&[0], 3));
}

#[test]
fn a_nested_item_lifted_takes_the_ones_after_it_along() {
    let mut document = read("- un\n  - a\n  - b\n- deux");
    let after = lift_item(&mut document, &caret_at(&[0, 0, 1, 0, 0], 0));
    assert_eq!(write(&document), "- un\n- a\n  - b\n- deux");
    assert_eq!(after, caret_at(&[0, 1, 0], 0));
}

#[test]
fn an_empty_line_at_a_quote_s_end_leaves_it_and_a_rule_is_inserted() {
    let mut document = read("> cité");
    let after = split(&mut document, &caret_at(&[0, 0], 4));
    let after = split(&mut document, &after);
    assert_eq!(after, caret_at(&[1], 0));
    assert_eq!(write(&document), "> cité");
    let after = insert_rule(&mut document, &after);
    assert_eq!(after, caret_at(&[3], 0));
    assert!(matches!(document.blocks[2], Block::Rule));
}

#[test]
fn a_selection_inside_one_block_and_text_typed_over_it() {
    let mut document = read("abcdef");
    let after = insert_text(
        &mut document,
        &range((&[0], 1), (&[0], 4)),
        "X",
        &Marks::default(),
    );
    assert_eq!(write(&document), "aXef");
    assert_eq!(after, caret_at(&[0], 2));
}

#[test]
fn a_page_pasted_keeps_its_marks_in_a_line_and_its_blocks_between_two_halves() {
    let mut document = read("ab");
    let after = insert_document(
        &mut document,
        &caret_at(&[0], 1),
        crate::from_html("<b>gras</b>"),
    );
    assert_eq!(write(&document), "a**gras**b");
    assert_eq!(after, caret_at(&[0], 5));

    let mut document = read("ab");
    let pasted = crate::from_html("<h2>Titre</h2><ul><li>un</li></ul>");
    insert_document(&mut document, &caret_at(&[0], 1), pasted);
    assert_eq!(write(&document), "a\n\n## Titre\n\n- un\n\nb");
}

#[test]
fn a_third_enter_at_the_end_of_a_code_block_leaves_it_for_a_paragraph() {
    let mut document = read("```rust\nlet x = 1;\n```");
    let mut selection = caret_at(&[0], 10);
    for _ in 0..2 {
        selection = split(&mut document, &selection);
        assert_eq!(selection.head.path, [0], "a blank line is code's");
    }
    selection = split(&mut document, &selection);
    assert_eq!(selection, caret_at(&[1], 0));

    insert_text(&mut document, &selection, "Après", &Marks::default());
    assert_eq!(write(&document), "```rust\nlet x = 1;\n```\n\nAprès");
}

#[test]
fn blank_lines_inside_a_code_block_stay_in_it() {
    let mut document = read("```\na\n\n\nb\n```");
    let after = split(&mut document, &caret_at(&[0], 4));
    assert_eq!(after.head.path, [0]);
    assert_eq!(write(&document), "```\na\n\n\n\nb\n```");
}

#[test]
fn a_code_block_left_opens_a_paragraph_beside_it_in_its_item_or_its_quote() {
    for (markdown, path, left) in [
        ("```\na\n```", vec![0], vec![1]),
        ("- un\n\n  ```\n  a\n  ```", vec![0, 0, 1], vec![0, 0, 2]),
        ("> ```\n> a\n> ```", vec![0, 0], vec![0, 1]),
    ] {
        let mut document = read(markdown);
        let after = leave_code(&mut document, &caret_at(&path, 1)).unwrap();
        assert_eq!(after, caret_at(&left, 0), "{markdown}");
    }
    assert_eq!(leave_code(&mut read("text"), &caret_at(&[0], 1)), None);
}

#[test]
fn a_paragraph_left_empty_after_a_code_block_is_not_written() {
    let mut document = read("```\na\n```");
    leave_code(&mut document, &caret_at(&[0], 1));
    assert_eq!(read(&write(&document)), read("```\na\n```"));
}

fn whole(document: &Document) -> Selection {
    let leaves = tree::leaves(document);
    let last = leaves.last().unwrap();
    let length = tree::leaf(document, last).unwrap().len();
    range((&leaves[0], 0), (last, length))
}

#[test]
fn a_copy_keeps_the_markers_of_its_blocks_and_none_of_the_marks() {
    let cases = [
        ("- one\n- two", "- one\n- two"),
        ("3. three\n4. four", "3. three\n4. four"),
        ("- [ ] open\n- [x] done", "- [ ] open\n- [x] done"),
        ("- one\n  - nested\n- two", "- one\n  - nested\n- two"),
        ("> quoted\n>\n> again", "> quoted\n> again"),
        ("# Title\n\n**bold** and `code`", "Title\nbold and code"),
    ];
    for (markdown, expected) in cases {
        let document = read(markdown);
        assert_eq!(copied(&document, &whole(&document)), expected, "{markdown}");
    }
}

#[test]
fn a_copy_cut_inside_items_keeps_their_numbers_and_within_one_item_its_text_alone() {
    let document = read("1. first\n2. second\n3. third");
    let from_second = range((&[0, 1, 0], 3), (&[0, 2, 0], 2));
    assert_eq!(copied(&document, &from_second), "2. ond\n3. th");
    let within = range((&[0, 1, 0], 0), (&[0, 1, 0], 6));
    assert_eq!(copied(&document, &within), "second");
}

#[test]
fn copied_as_markdown_reads_back_to_the_same_blocks() {
    for markdown in [
        "- one **bold**\n- two",
        "3. three\n4. four",
        "- [ ] open\n- [x] done",
        "- one\n  - nested\n- two",
        "> quoted",
        "# Title\n\n**bold** and `code`",
    ] {
        let document = read(markdown);
        let copied = copied_markdown(&document, &whole(&document));
        assert_eq!(read(&copied), document, "{markdown} gave {copied}");
    }
    let document = read("1. first\n2. second\n3. third");
    let from_second = range((&[0, 1, 0], 0), (&[0, 2, 0], 5));
    assert_eq!(
        copied_markdown(&document, &from_second),
        "2. second\n3. third"
    );
}

/// Shift+Tab from the middle of a line: the caret is still there.
#[test]
fn a_lifted_item_keeps_the_caret_where_it_was_in_it() {
    for (markdown, path, landed) in [
        ("- un\n- deux", vec![0, 1, 0], vec![1]),
        ("- un\n\n  deux\n- trois", vec![0, 0, 1], vec![1]),
        (
            "- un\n  - deux\n\n    trois",
            vec![0, 0, 1, 0, 1],
            vec![0, 1, 1],
        ),
        ("- un\n  > deux", vec![0, 0, 1, 0], vec![1, 0]),
    ] {
        let mut document = read(markdown);
        let after = lift_item(&mut document, &caret_at(&path, 3));
        assert_eq!(after, caret_at(&landed, 3), "{markdown}");
        assert!(tree::leaf(&document, &landed).is_some(), "{markdown}");
    }
    let mut document = read("un");
    let before = caret_at(&[0], 1);
    assert_eq!(lift_item(&mut document, &before), before);
}

#[test]
fn an_image_taken_out_with_its_quote_leaves_the_caret_at_its_line() {
    let mut document = read("un\n\n> ![x](y)\n\ndeux");
    let after = delete_backward(&mut document, &caret_at(&[2], 0));
    assert_eq!(write(&document), "un\n\ndeux");
    assert_eq!(after, caret_at(&[1], 0));
}

#[test]
fn delete_leaves_the_caret_where_it_is() {
    for (markdown, left) in [
        ("un\n\n---\n\ndeux", "un\n\ndeux"),
        ("un\n\ndeux", "undeux"),
    ] {
        let mut document = read(markdown);
        let after = delete_forward(&mut document, &caret_at(&[0], 2));
        assert_eq!(write(&document), left);
        assert_eq!(after, caret_at(&[0], 2));
    }
    let mut document = read("```\nun\n```\n\ndeux");
    let end = caret_at(&[0], 2);
    assert_eq!(delete_forward(&mut document, &end), end);
}
