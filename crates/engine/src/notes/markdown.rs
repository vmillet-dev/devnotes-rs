//! What a Note reads as once its Markdown is taken away: a card's preview, a search
//! excerpt. The rich editor writes the body; nobody reads `**` or `- [ ]` on a card.

use std::collections::BTreeMap;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::model::{MapNode, OutlineLine, Presentation};
use crate::count::saturating_u32;

/// How a Note names an image attached to it, `![alt](<slug>:attachment/<id>?w=50)`: the rich
/// editor's own, held equal by a test.
const ATTACHMENT_SOURCE: &str = concat!(brand::slug!(), ":attachment/");

/// The body with each attachment it names under an old id named by its new one: an import and a
/// copy give the attachments they carry ids of their own.
pub(crate) fn attachments_renamed(markdown: &str, renamed: &BTreeMap<String, String>) -> String {
    let mut written = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(at) = rest.find(ATTACHMENT_SOURCE) {
        let (before, after) = rest.split_at(at + ATTACHMENT_SOURCE.len());
        let end = after
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(after.len());
        let (id, after_id) = after.split_at(end);
        written.push_str(before);
        written.push_str(renamed.get(id).map_or(id, String::as_str));
        rest = after_id;
    }
    written.push_str(rest);
    written
}

/// One line per block, list items marked `•`, `1.` or `☐`/`☑`, table cells joined by ` · `.
pub(crate) fn plain(markdown: &str) -> String {
    outline(markdown).iter().map(OutlineLine::plain).collect::<Vec<_>>().join("\n")
}

/// The same lines, each saying what it is: what a card draws a Note from.
pub(crate) fn outline(markdown: &str) -> Vec<OutlineLine> {
    let mut out = Out::default();
    let mut lists: Vec<Option<u64>> = Vec::new();

    for event in Parser::new_ext(markdown, OPTIONS) {
        match event {
            Event::Start(Tag::List(first)) => lists.push(first),
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Heading { .. }) => out.open(Block::Heading),
            Event::Start(Tag::CodeBlock(_)) => out.open(Block::Code),
            Event::Start(Tag::Item) => {
                let depth = saturating_u32(lists.len().saturating_sub(1));
                let marker = match lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = format!("{number}.");
                        *number += 1;
                        marker
                    }
                    _ => "•".to_string(),
                };
                out.open(Block::Item { depth, marker });
            }
            Event::TaskListMarker(done) => {
                if let Block::Item { depth, .. } = out.block {
                    out.block = Block::Task { depth, done };
                }
            }
            Event::Text(text) | Event::Code(text) => out.line.push_str(&text),
            Event::SoftBreak => out.line.push(' '),
            // A break in a cell or a heading, which hold one line.
            Event::InlineHtml(tag) if &*tag == "<br>" => out.line.push(' '),
            Event::End(TagEnd::TableCell) => out.line.push_str(" · "),
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if out.line.ends_with(" · ") {
                    out.line.truncate(out.line.len() - " · ".len());
                }
                out.flush();
            }
            Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock) => {
                out.flush();
            }
            _ => {}
        }
    }
    out.flush();

    out.lines
}

/// A slide starts at each `#` or `##` heading and after each `---` rule, outside any list or
/// quote: a `##` in a code block is code. Each slide is a slice of the body, so the rich editor
/// draws it as it was written; a slide with nothing in it is dropped.
pub(crate) fn present(markdown: &str) -> Presentation {
    let mut slides = Vec::new();
    let mut headings: Vec<(HeadingLevel, String, u32)> = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut heading: Option<(HeadingLevel, String)> = None;

    let cut = |slides: &mut Vec<String>, from: usize, to: usize| {
        let slide = markdown[from..to].trim();
        if !slide.is_empty() {
            slides.push(slide.to_string());
        }
    };

    for (event, range) in Parser::new_ext(markdown, OPTIONS).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if let Tag::Heading { level, .. } = tag {
                    if depth == 0 && level <= HeadingLevel::H2 {
                        cut(&mut slides, start, range.start);
                        start = range.start;
                    }
                    heading = Some((level, String::new()));
                }
                depth += 1;
            }
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if matches!(tag, TagEnd::Heading(_))
                    && let Some((level, text)) = heading.take()
                    && !text.trim().is_empty()
                {
                    headings.push((level, text.trim().to_string(), saturating_u32(slides.len())));
                }
            }
            Event::Rule if depth == 0 => {
                cut(&mut slides, start, range.start);
                start = range.end;
            }
            Event::Text(words) | Event::Code(words) => {
                if let Some((_, text)) = heading.as_mut() {
                    text.push_str(&words);
                }
            }
            Event::InlineHtml(tag) if &*tag == "<br>" => {
                if let Some((_, text)) = heading.as_mut() {
                    text.push(' ');
                }
            }
            _ => {}
        }
    }
    cut(&mut slides, start, markdown.len());

    Presentation { slides, map: tree(&headings) }
}

const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_STRIKETHROUGH);

/// Each heading takes the ones after it that are deeper, up to the next of its level or above.
fn tree(headings: &[(HeadingLevel, String, u32)]) -> Vec<MapNode> {
    let mut nodes = Vec::new();
    let mut at = 0;
    while let Some((level, text, slide)) = headings.get(at) {
        let end = headings[at + 1..]
            .iter()
            .position(|(other, ..)| other <= level)
            .map_or(headings.len(), |offset| at + 1 + offset);
        nodes.push(MapNode { text: text.clone(), slide: *slide, children: tree(&headings[at + 1..end]) });
        at = end;
    }
    nodes
}

/// What the line being written will be, decided when its block opens.
#[derive(Default)]
enum Block {
    #[default]
    Text,
    Heading,
    Code,
    Item {
        depth: u32,
        marker: String,
    },
    Task {
        depth: u32,
        done: bool,
    },
}

#[derive(Default)]
struct Out {
    lines: Vec<OutlineLine>,
    line: String,
    block: Block,
}

impl Out {
    fn open(&mut self, block: Block) {
        self.flush();
        self.block = block;
    }

    /// A line with nothing readable is dropped; what follows it is text until a block says.
    fn flush(&mut self) {
        let text = self.line.trim_end();
        if !text.trim().is_empty() {
            let text = text.to_string();
            self.lines.push(match std::mem::take(&mut self.block) {
                Block::Text => OutlineLine::Text { text },
                Block::Heading => OutlineLine::Heading { text },
                Block::Code => OutlineLine::Code { text },
                Block::Item { depth, marker } => OutlineLine::Item { text, depth, marker },
                Block::Task { depth, done } => OutlineLine::Task { text, depth, done },
            });
        }
        self.line.clear();
        self.block = Block::Text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> OutlineLine {
        OutlineLine::Text { text: text.into() }
    }

    fn item(text: &str, depth: u32, marker: &str) -> OutlineLine {
        OutlineLine::Item { text: text.into(), depth, marker: marker.into() }
    }

    fn task(text: &str, depth: u32, done: bool) -> OutlineLine {
        OutlineLine::Task { text: text.into(), depth, done }
    }

    fn node(text: &str, slide: u32, children: Vec<MapNode>) -> MapNode {
        MapNode { text: text.into(), slide, children }
    }

    #[test]
    fn each_block_is_one_line_saying_what_it_is() {
        let lines = outline("# Title\n\nA paragraph.\n\n```sql\nSELECT 1;\n  -- *as is*\n```\n");

        assert_eq!(
            lines,
            [
                OutlineLine::Heading { text: "Title".into() },
                text("A paragraph."),
                OutlineLine::Code { text: "SELECT 1;\n  -- *as is*".into() },
            ]
        );
    }

    #[test]
    fn the_rich_editor_reads_markdown_with_the_same_options() {
        assert_eq!(OPTIONS, richtext::OPTIONS);
    }

    #[test]
    fn the_rich_editor_names_an_attached_image_with_the_same_address() {
        assert_eq!(ATTACHMENT_SOURCE, richtext::picture::ATTACHMENT_SOURCE);
    }

    #[test]
    fn an_attachment_renamed_is_named_anew_wherever_the_body_names_it() {
        let renamed: BTreeMap<String, String> = [("a-1", "n-1"), ("a", "n")]
            .map(|(old, new)| (old.to_owned(), new.to_owned()))
            .into();
        let body = format!(
            "![x]({ATTACHMENT_SOURCE}a-1?w=50)\n\n> ![y]({ATTACHMENT_SOURCE}a)\n\n\
             ![z]({ATTACHMENT_SOURCE}a-12) ![w]({ATTACHMENT_SOURCE}a-1) {ATTACHMENT_SOURCE}"
        );

        assert_eq!(
            attachments_renamed(&body, &renamed),
            format!(
                "![x]({ATTACHMENT_SOURCE}n-1?w=50)\n\n> ![y]({ATTACHMENT_SOURCE}n)\n\n\
                 ![z]({ATTACHMENT_SOURCE}a-12) ![w]({ATTACHMENT_SOURCE}n-1) {ATTACHMENT_SOURCE}"
            )
        );
    }

    #[test]
    fn an_attached_image_reads_as_its_words_alone() {
        let body =
            format!("Avant\n\n![le schéma]({ATTACHMENT_SOURCE}9b1c?w=50)\n\n![]({ATTACHMENT_SOURCE}0d2e)");

        assert_eq!(plain(&body), "Avant\nle schéma");
    }

    #[test]
    fn what_the_rich_editor_escapes_reads_as_typed() {
        assert_eq!(plain("2 \\* 3 and \\[x\\] for {{db_host}}"), "2 * 3 and [x] for {{db_host}}");
        assert_eq!(plain("&#9;indented"), "\tindented");
    }

    #[test]
    fn inline_markup_is_taken_away_and_its_words_kept() {
        let lines = outline("**bold** _it_ `code` ~~gone~~ [link](https://x.test) ![alt](a.png)");

        assert_eq!(lines, [text("bold it code gone link alt")]);
    }

    #[test]
    fn the_lines_of_a_paragraph_are_joined_by_a_space() {
        assert_eq!(outline("one\ntwo"), [text("one two")]);
    }

    #[test]
    fn a_hard_break_starts_a_new_line() {
        assert_eq!(outline("one  \ntwo"), [text("one"), text("two")]);
    }

    #[test]
    fn a_bulleted_item_is_marked_with_a_bullet_and_its_depth() {
        let lines = outline("- a\n  - b\n    - c\n- d");

        assert_eq!(lines, [item("a", 0, "•"), item("b", 1, "•"), item("c", 2, "•"), item("d", 0, "•"),]);
    }

    #[test]
    fn a_numbered_item_is_marked_with_its_number_from_the_list_s_first() {
        let lines = outline("3. c\n4. d\n\n---\n\n1. a\n   1. a.a\n2. b");

        assert_eq!(
            lines,
            [
                item("c", 0, "3."),
                item("d", 0, "4."),
                item("a", 0, "1."),
                item("a.a", 1, "1."),
                item("b", 0, "2."),
            ]
        );
    }

    #[test]
    fn a_task_says_whether_it_is_done() {
        let lines = outline("- [ ] open\n- [x] closed\n  - [X] nested");

        assert_eq!(lines, [task("open", 0, false), task("closed", 0, true), task("nested", 1, true)]);
    }

    #[test]
    fn the_items_of_a_loose_list_are_one_line_each() {
        assert_eq!(outline("- a\n\n- b"), [item("a", 0, "•"), item("b", 0, "•")]);
    }

    #[test]
    fn a_table_row_is_one_line_of_its_cells() {
        let lines = outline("| a | b |\n|---|---|\n| 1 | 2 |");

        assert_eq!(lines, [text("a · b"), text("1 · 2")]);
    }

    #[test]
    fn a_block_with_nothing_readable_gives_no_line() {
        for markdown in ["", "\n\n", "---", "<div></div>", "- ", "#"] {
            assert_eq!(outline(markdown), [], "{markdown:?}");
        }
    }

    #[test]
    fn a_quote_reads_as_its_text() {
        assert_eq!(outline("> said"), [text("said")]);
    }

    #[test]
    fn plain_spells_out_each_marker_indented_two_spaces_a_level() {
        let markdown = "# Plan\n\n- a\n  - b\n\n1. one\n\n- [ ] todo\n  - [x] done";

        assert_eq!(plain(markdown), "Plan\n• a\n  • b\n1. one\n☐ todo\n  ☑ done");
    }

    #[test]
    fn plain_of_an_empty_body_is_empty() {
        assert_eq!(plain(""), "");
    }

    #[test]
    fn a_body_without_heading_or_rule_is_one_slide() {
        let shown = present("\n  Just text.\n\n- and a list\n\n");

        assert_eq!(shown.slides, ["Just text.\n\n- and a list"]);
        assert!(shown.map.is_empty());
    }

    #[test]
    fn an_empty_body_has_no_slide() {
        assert_eq!(present("  \n"), Presentation { slides: vec![], map: vec![] });
    }

    #[test]
    fn a_first_or_second_level_heading_starts_a_slide_and_a_third_does_not() {
        let shown = present("intro\n# One\nbody\n## Two\n### Three\nmore");

        assert_eq!(shown.slides, ["intro", "# One\nbody", "## Two\n### Three\nmore"]);
    }

    #[test]
    fn an_underlined_heading_starts_a_slide_too() {
        let shown = present("intro\n\nTitle\n=====\nbody");

        assert_eq!(shown.slides, ["intro", "Title\n=====\nbody"]);
    }

    #[test]
    fn a_rule_ends_a_slide_and_is_not_part_of_either() {
        let shown = present("one **bold**\n\n---\n\ntwo");

        assert_eq!(shown.slides, ["one **bold**", "two"]);
    }

    #[test]
    fn a_heading_or_rule_inside_a_list_a_quote_or_code_cuts_nothing() {
        for markdown in [
            "- item\n\n  # not a cut",
            "> # quoted\n>\n> ---",
            "```\n# comment\n---\n```",
            "    # indented code",
        ] {
            assert_eq!(present(markdown).slides, [markdown.trim()], "{markdown:?}");
        }
    }

    #[test]
    fn a_slide_with_nothing_in_it_is_dropped() {
        let shown = present("---\n# One\n\n---\n\n---\n\n# Two\n---\n");

        assert_eq!(shown.slides, ["# One", "# Two"]);
    }

    #[test]
    fn the_map_holds_each_heading_under_the_one_above_with_its_slide() {
        let shown = present("# A\n## A.1\n### A.1.a\n## A.2\n# B\n### B.x");

        assert_eq!(
            shown.map,
            [
                node("A", 0, vec![node("A.1", 1, vec![node("A.1.a", 1, vec![])]), node("A.2", 2, vec![]),]),
                node("B", 3, vec![node("B.x", 3, vec![])]),
            ]
        );
    }

    #[test]
    fn a_deeper_heading_before_any_shallower_one_is_a_root_of_the_map() {
        let shown = present("### Aside\n# Main");

        assert_eq!(shown.map, [node("Aside", 0, vec![]), node("Main", 1, vec![])]);
    }

    #[test]
    fn a_heading_s_words_in_the_map_lose_their_markup() {
        let shown = present("# The `query_notes` **call**");

        assert_eq!(shown.map, [node("The query_notes call", 0, vec![])]);
    }

    #[test]
    fn an_empty_heading_cuts_a_slide_but_is_not_in_the_map() {
        let shown = present("intro\n\n#\n\nafter");

        assert_eq!(shown.slides, ["intro", "#\n\nafter"]);
        assert!(shown.map.is_empty());
    }

    #[test]
    fn a_break_in_a_cell_or_a_heading_is_a_space() {
        assert_eq!(plain("| a<br>b |\n| --- |"), "a b");
        assert_eq!(plain("# a<br>b"), "a b");
        assert_eq!(present("# a<br>b").map[0].text, "a b");
    }
}
