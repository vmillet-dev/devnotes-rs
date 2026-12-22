//! The document written back as the reference's editor wrote it, byte for byte: blocks a blank
//! line apart, tight lists, a table padded to its widest cell and set apart by one more blank
//! line on each side, a hard break as two spaces, and typed text escaped by `escape`.

use std::cmp::Reverse;
use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

use crate::escape::escape;
use crate::inlines::{Mark, normalize, put, set, wears};
use crate::model::{Block, Cell, Document, Inline, Item, ListKind, Marks};

/// The narrowest column a table writes, as its separator's `---`.
const MIN_COLUMN: usize = 3;

pub fn write(document: &Document) -> String {
    blocks(&document.blocks, "\n\n").trim_matches('\n').to_owned()
}

fn blocks(blocks: &[Block], between: &str) -> String {
    blocks.iter().map(block).collect::<Vec<_>>().join(between)
}

fn block(block: &Block) -> String {
    match block {
        Block::Paragraph(content) => inlines(content),
        Block::Heading { level, content } => {
            format!("{} {}", "#".repeat(usize::from(*level)), one_line(content))
        }
        Block::List { kind, items } => list(*kind, items),
        Block::Quote(inner) => blocks(inner, "\n\n")
            .split('\n')
            .map(|line| if line.is_empty() { ">".to_owned() } else { format!("> {line}") })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::CodeBlock { language, text } => {
            let newline = if text.is_empty() { "" } else { "\n" };
            let fence = "`".repeat(longest_backticks(text).max(2) + 1);
            format!("{fence}{language}\n{text}{newline}{fence}")
        }
        Block::Table(rows) => format!("\n{}\n", table(rows)),
        Block::Image { alt, src, width } => {
            let alt = escape(alt, false).replace(']', "\\]");
            let src = crate::picture::written(src, *width);
            format!("![{alt}]({})", address(&src))
        }
        Block::Rule => "---".to_owned(),
    }
}

fn list(kind: ListKind, items: &[Item]) -> String {
    items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let marker = match kind {
                ListKind::Bullet => "- ".to_owned(),
                ListKind::Ordered { start } => {
                    format!("{}. ", start + u64::try_from(at).unwrap_or(0))
                }
                ListKind::Task if item.checked => "- [x] ".to_owned(),
                ListKind::Task => "- [ ] ".to_owned(),
            };
            let indent = match kind {
                ListKind::Ordered { .. } => " ".repeat(marker.len()),
                ListKind::Bullet | ListKind::Task => "  ".to_owned(),
            };
            let body = item_blocks(kind, &item.blocks);
            let mut lines = body.split('\n');
            let first = lines.next().unwrap_or_default();
            let rest: Vec<String> = lines
                .map(|line| if line.is_empty() { String::new() } else { format!("{indent}{line}") })
                .collect();
            std::iter::once(format!("{marker}{first}"))
                .chain(rest)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An item's blocks a line apart, one more where the next would be read into the one before.
fn item_blocks(kind: ListKind, blocks: &[Block]) -> String {
    let mut out = String::new();
    // A box is followed by text alone, and `- ---` is one rule.
    let text = matches!(blocks.first(), Some(Block::Paragraph(_) | Block::Image { .. }));
    if kind == ListKind::Task && !text || blocks.first() == Some(&Block::Rule) {
        out.push('\n');
    }
    for (at, each) in blocks.iter().enumerate() {
        if at > 0 {
            let between = if joins(&blocks[at - 1], each) { "\n\n" } else { "\n" };
            out.push_str(between);
        }
        out.push_str(&block(each));
    }
    out
}

fn joins(before: &Block, after: &Block) -> bool {
    let paragraph = match before {
        Block::Paragraph(content) => !content.is_empty(),
        Block::Image { .. } => true,
        _ => false,
    };
    // Lists and quotes end on a paragraph, which the next line continues.
    let continued = paragraph || matches!(before, Block::List { .. } | Block::Quote(_));
    match after {
        Block::Paragraph(content) => continued && !content.is_empty(),
        Block::Image { .. } => continued,
        Block::Quote(_) => matches!(before, Block::Quote(_)),
        Block::Rule => paragraph,
        // Only a list starting at 1, on an item with something in it, interrupts a paragraph.
        Block::List { kind, items } => {
            let blank = items.first().is_some_and(|item| match item.blocks.first() {
                Some(Block::Paragraph(content)) => content.is_empty(),
                first => first == Some(&Block::Rule),
            });
            paragraph && (blank || matches!(kind, ListKind::Ordered { start: 0 | 2.. }))
        }
        _ => false,
    }
}

fn table(rows: &[Vec<Cell>]) -> String {
    let written: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(|content| cell(content)).collect())
        .collect();
    let columns = written.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            written
                .iter()
                .filter_map(|row| row.get(column))
                .map(|cell| cell.chars().count())
                .max()
                .unwrap_or(0)
                .max(MIN_COLUMN)
        })
        .collect();
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let row = |cells: &Vec<String>| {
        line(
            widths
                .iter()
                .enumerate()
                .map(|(column, width)| {
                    let cell = cells.get(column).map_or("", String::as_str);
                    let pad = width.saturating_sub(cell.chars().count());
                    format!("{cell}{}", " ".repeat(pad))
                })
                .collect(),
        )
    };
    let separator = line(widths.iter().map(|width| "-".repeat(*width)).collect());
    let mut out = Vec::new();
    for (at, cells) in written.iter().enumerate() {
        out.push(row(cells));
        if at == 0 {
            out.push(separator.clone());
        }
    }
    out.join("\n")
}

fn cell(content: &[Inline]) -> String {
    one_line(content).replace('|', "\\|")
}

/// What a cell and a heading hold: their breaks are `<br>`.
fn one_line(content: &[Inline]) -> String {
    inlines(content).replace("  \n", "<br>").replace('\n', " ")
}

/// Marked runs: a mark is opened before the first run that wears it and closed after the last.
/// ⚠️ Stars are a mark against a word alone: written so, the bold of `**HOST=**localhost` is read
/// back as four stars. The char that keeps a delimiter from being one leaves the mark.
fn inlines(content: &[Inline]) -> String {
    let mut runs = unmarked_edges(content);
    loop {
        let written = Written::of(&runs);
        let Some(misread) = written.signs.iter().find(|sign| !sign.is_read(&written.text)) else {
            return written.text;
        };
        set(&mut runs, misread.against.clone(), &misread.mark, false);
    }
}

/// The delimiter of a mark, where it is written, and the chars of the content it holds on to.
struct Sign {
    mark: Mark,
    at: usize,
    opens: bool,
    against: Range<usize>,
}

impl Sign {
    /// Whether the reader takes it for one: against what is no space, and where that is a sign,
    /// only if what stands on the other side is no word.
    fn is_read(&self, text: &str) -> bool {
        let own = delimiter(&self.mark);
        let glyph = if self.mark == Mark::Strike { '~' } else { '*' };
        let before = text[..self.at].trim_end_matches(glyph).chars().next_back();
        let after = text[self.at + own.len()..].trim_start_matches(glyph).chars().next();
        let (inside, outside) = if self.opens { (after, before) } else { (before, after) };
        inside.is_some_and(|inside| {
            !inside.is_whitespace()
                && (self.opens && self.mark == Mark::Strike
                    || outside.is_none_or(|outside| outside.is_whitespace() || is_sign(outside))
                    || !is_sign(inside))
        })
    }
}

/// Punctuation or a symbol, as the reader has it: its table is its own, so it is asked.
fn is_sign(glyph: char) -> bool {
    let bold = |text: &str| Parser::new(text).any(|event| event == Event::Start(Tag::Strong));
    if glyph.is_ascii() { glyph.is_ascii_punctuation() } else { !bold(&format!("a**{glyph}b**")) }
}

/// Runs being written: the marks open, and each delimiter given to them.
#[derive(Default)]
struct Written {
    text: String,
    open: Vec<Mark>,
    signs: Vec<Sign>,
    /// The chars the last run ends on, which what closes after it holds on to.
    edge: Range<usize>,
}

impl Written {
    fn of(runs: &[Inline]) -> Self {
        let mut written = Self::default();
        let mut chars = 0;
        for (at, inline) in runs.iter().enumerate() {
            let run = chars..chars + inline.len();
            chars = run.end;
            let Inline::Text { text, marks } = inline else {
                written.close(0);
                written.text.push_str("  \n");
                continue;
            };
            let still = written.open.iter().take_while(|mark| wears(marks, mark)).count();
            written.close(still);
            let starts_line = written.text.is_empty() || written.text.ends_with('\n');
            let mut opening = worn(marks);
            opening.retain(|mark| !written.open.contains(mark));
            opening.sort_by_key(|mark| Reverse(lasts(&runs[at..], mark)));
            // A code span is held on to whole: its backticks stand at its ends.
            let (first, last) = if marks.code {
                (run.clone(), run)
            } else {
                (run.start..run.start + 1, run.end - 1..run.end)
            };
            for mark in opening {
                written.sign(&mark, true, first.clone());
                written.open.push(mark);
            }
            written.edge = last;
            if marks.code {
                written.text.push_str(&code_span(text));
                continue;
            }
            let text = escape(text, starts_line);
            if marks.link.is_some() {
                written.text.push_str(&text.replace(']', "\\]"));
            } else {
                written.text.push_str(&text);
            }
        }
        written.close(0);
        written
    }

    fn sign(&mut self, mark: &Mark, opens: bool, against: Range<usize>) {
        if !matches!(mark, Mark::Link(_)) {
            self.signs
                .push(Sign { mark: mark.clone(), at: self.text.len(), opens, against });
        }
        self.text.push_str(delimiter(mark));
    }

    fn close(&mut self, still: usize) {
        for mark in self.open.split_off(still).into_iter().rev() {
            if let Mark::Link(Some(href)) = &mark {
                self.text.push_str("](");
                self.text.push_str(&address(href));
                self.text.push(')');
            } else {
                self.sign(&mark, false, self.edge.clone());
            }
        }
    }
}

fn delimiter(mark: &Mark) -> &'static str {
    match mark {
        Mark::Link(_) => "[",
        Mark::Bold => "**",
        Mark::Italic => "*",
        Mark::Strike => "~~",
        Mark::Code => "`",
    }
}

/// The marks of a run but its code, the outermost first where all last as long.
fn worn(marks: &Marks) -> Vec<Mark> {
    let mut worn = Vec::new();
    if marks.link.is_some() {
        worn.push(Mark::Link(marks.link.clone()));
    }
    for mark in [Mark::Bold, Mark::Italic, Mark::Strike] {
        if wears(marks, &mark) {
            worn.push(mark);
        }
    }
    worn
}

/// How many runs wear the mark, from the first on.
fn lasts(runs: &[Inline], mark: &Mark) -> usize {
    runs.iter()
        .take_while(|run| matches!(run, Inline::Text { marks, .. } if wears(marks, mark)))
        .count()
}

/// Emphasis is read as such only against a word: the spaces at its ends go outside it.
fn unmarked_edges(content: &[Inline]) -> Vec<Inline> {
    let mut pieces: Vec<Inline> = content.iter().flat_map(around_spaces).collect();
    for mark in [Mark::Bold, Mark::Italic, Mark::Strike] {
        unmark_spaces(pieces.iter_mut(), &mark);
        unmark_spaces(pieces.iter_mut().rev(), &mark);
    }
    normalize(&mut pieces);
    pieces
}

/// The spaces a run starts with, what is between, and those it ends with.
fn around_spaces(inline: &Inline) -> Vec<Inline> {
    let Inline::Text { text, marks } = inline else {
        return vec![inline.clone()];
    };
    if marks.code {
        return vec![inline.clone()];
    }
    let ended = text.trim_end();
    let word = ended.trim_start();
    [&ended[..ended.len() - word.len()], word, &text[ended.len()..]]
        .into_iter()
        .map(|text| Inline::Text { text: text.to_owned(), marks: marks.clone() })
        .collect()
}

/// The spaces met before the first word of each run wearing `mark`.
fn unmark_spaces<'a>(pieces: impl Iterator<Item = &'a mut Inline>, mark: &Mark) {
    let mut inside = false;
    for piece in pieces {
        let Inline::Text { text, marks } = piece else {
            inside = false;
            continue;
        };
        if !inside && !marks.code && text.trim().is_empty() {
            put(marks, mark, false);
        } else {
            inside = wears(marks, mark);
        }
    }
}

/// Fenced by one backtick more than it holds, set off by a space its own edge would lose.
fn code_span(text: &str) -> String {
    let fence = "`".repeat(longest_backticks(text) + 1);
    let spaced = text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty();
    let set_off = spaced || text.starts_with('`') || text.ends_with('`');
    let pad = if set_off { " " } else { "" };
    format!("{fence}{pad}{text}{pad}{fence}")
}

fn longest_backticks(text: &str) -> usize {
    text.split(|glyph| glyph != '`').map(str::len).max().unwrap_or(0)
}

/// Between angle brackets where a space or a lone parenthesis would end it.
fn address(href: &str) -> String {
    let mut depth = 0;
    let mut balanced = true;
    for glyph in href.chars() {
        match glyph {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        balanced &= depth >= 0;
    }
    if balanced && depth == 0 && !href.starts_with('<') && !href.contains(char::is_whitespace) {
        return href.to_owned();
    }
    format!("<{}>", href.replace('<', "\\<").replace('>', "\\>"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read;

    fn round(markdown: &str) -> String {
        write(&read(markdown))
    }

    #[test]
    fn nested_numbered_lists_indent_under_their_marker() {
        assert_eq!(round("1. un\n   1. un bis\n2. deux"), "1. un\n   1. un bis\n2. deux");
    }

    #[test]
    fn an_image_in_a_paragraph_stands_on_its_own() {
        let written = round("avant ![x](app:drawing/1)");
        assert!(written.ends_with("\n\n![x](app:drawing/1)"), "{written}");
    }

    #[test]
    fn a_code_block_keeps_its_text_and_a_bold_link_its_marks() {
        assert_eq!(round("```\na * b\n```"), "```\na * b\n```");
        assert_eq!(round("**[gras](https://a.fr)**"), "[**gras**](https://a.fr)");
    }

    /// A run wearing the marks named by `worn`: `b`, `i`, `s`, `c`, and `l` a link.
    fn run(worn: &str, text: &str) -> Inline {
        let link = worn.contains('l').then(|| "https://a.fr".to_owned());
        Inline::Text {
            text: text.to_owned(),
            marks: Marks {
                bold: worn.contains('b'),
                italic: worn.contains('i'),
                strike: worn.contains('s'),
                code: worn.contains('c'),
                link,
            },
        }
    }

    fn paragraph(content: Vec<Inline>) -> Document {
        Document { blocks: vec![Block::Paragraph(content)] }
    }

    #[track_caller]
    fn written(document: &Document, expected: &str) {
        let markdown = write(document);
        assert_eq!(markdown, expected);
        assert_eq!(read(&markdown), *document, "read back");
    }

    #[test]
    fn a_mark_is_written_once_around_the_runs_that_wear_it() {
        for (content, expected) in [
            (vec![run("b", "a "), run("bi", "b")], "**a *b***"),
            (vec![run("bi", "a"), run("b", " b")], "***a* b**"),
            (vec![run("bi", "a"), run("i", " b")], "***a** b*"),
            (vec![run("i", "a "), run("bi", "b"), run("i", " c")], "*a **b** c*"),
            (vec![run("b", "a"), run("i", "b")], "**a***b*"),
            (vec![run("b", "x "), run("bl", "a"), run("b", " y")], "**x [a](https://a.fr) y**"),
            (vec![run("l", "a"), run("lb", "b")], "[a**b**](https://a.fr)"),
            (vec![run("bisl", "a")], "[***~~a~~***](https://a.fr)"),
            (vec![run("bc", "a"), run("b", "b")], "**`a`b**"),
        ] {
            written(&paragraph(content), expected);
        }
    }

    #[test]
    fn a_mark_is_closed_before_a_break_and_opened_after_it() {
        written(&paragraph(vec![run("b", "a"), Inline::HardBreak, run("b", "b")]), "**a**  \n**b**");
        let spaced = paragraph(vec![run("b", "a"), Inline::HardBreak, run("b", " b")]);
        assert_eq!(write(&spaced), "**a**  \n **b**");
        let tabbed = paragraph(vec![run("", "a"), Inline::HardBreak, run("", "\tb")]);
        assert_eq!(write(&tabbed), "a  \n&#9;b");
        written(&paragraph(vec![run("bc", " "), run("b", "a")]), "**` `a**");
    }

    /// `**a **b` is stars and letters, for Markdown.
    #[test]
    fn the_spaces_at_the_ends_of_a_mark_are_written_outside_it() {
        for (content, expected) in [
            (vec![run("b", "a "), run("", "b")], "**a** b"),
            (vec![run("", "a"), run("i", " b")], "a *b*"),
            (vec![run("s", " \u{a0}a "), run("", "b")], " \u{a0}~~a~~ b"),
            (vec![run("b", "a "), run("bi", " "), run("", "b")], "**a**  b"),
            (vec![run("", "a"), run("b", " "), run("", "b")], "a b"),
        ] {
            assert_eq!(write(&paragraph(content)), expected);
        }
    }

    /// Stars against a sign, a letter on the other side, are read as stars.
    #[test]
    fn a_sign_between_a_mark_and_a_word_is_written_outside_the_mark() {
        for (content, expected) in [
            (vec![run("b", "HOST="), run("", "localhost")], "**HOST**=localhost"),
            (vec![run("", "f"), run("i", "(x)"), run("", " y")], "f(*x)* y"),
            (vec![run("b", "Prix :"), run("", " 3")], "**Prix :** 3"),
            (vec![run("b", "a:"), run("i", "b")], "**a**:*b*"),
            (vec![run("b", "x "), run("bc", "a"), run("", "b")], "**x** `a`b"),
            (vec![run("bs", "ab"), run("", "c")], "~~**a**b~~c"),
            (vec![run("", "a"), run("b", "="), run("", "b")], "a=b"),
            (vec![run("b", "un →"), run("", "deux")], "**un** →deux"),
            (vec![run("", "a"), run("s", "(b)"), run("", " c")], "a~~(b)~~ c"),
        ] {
            let markdown = write(&paragraph(content));
            assert_eq!(markdown, expected);
            assert_eq!(round(&markdown), markdown, "read back");
        }
    }

    #[test]
    fn a_code_span_is_fenced_by_more_backticks_than_it_holds() {
        for (text, expected) in [
            ("a`b", "``a`b``"),
            ("`a", "`` `a ``"),
            ("a``", "``` a`` ```"),
            (" a ", "`  a  `"),
            (" a", "` a`"),
            ("  ", "`  `"),
        ] {
            written(&paragraph(vec![run("c", text)]), expected);
        }
    }

    #[test]
    fn a_code_block_is_fenced_by_more_backticks_than_it_holds() {
        for (text, fence) in [("a ` b", "```"), ("```\na\n```", "````"), ("`````", "``````")] {
            let block = Block::CodeBlock { language: "md".to_owned(), text: text.to_owned() };
            written(&Document { blocks: vec![block] }, &format!("{fence}md\n{text}\n{fence}"));
        }
    }

    #[test]
    fn a_cell_holds_one_line_and_its_bars() {
        for (content, expected) in [
            (vec![run("", "a"), Inline::HardBreak, run("", "b")], "a<br>b"),
            (vec![run("", "a|b")], r"a\|b"),
            (vec![run("", r"a\|b")], r"a\\\|b"),
            (vec![run("c", "a|b")], r"`a\|b`"),
        ] {
            let table = Block::Table(vec![vec![content, vec![run("", "c")]]]);
            let dashes = "-".repeat(expected.len());
            written(&Document { blocks: vec![table] }, &format!("| {expected} | c   |\n| {dashes} | --- |"));
        }
    }

    #[test]
    fn a_heading_holds_one_line() {
        let heading = |content| Document { blocks: vec![Block::Heading { level: 2, content }] };
        written(&heading(vec![run("", "a"), Inline::HardBreak, run("b", "b")]), "## a<br>**b**");
        assert_eq!(write(&heading(vec![run("", "a\nb")])), "## a b");
    }

    #[test]
    fn a_bracket_stays_in_its_link_or_in_its_image() {
        for (text, expected) in [("a]b", r"[a\]b](https://a.fr)"), ("[a]", r"[\[a\]](https://a.fr)")] {
            written(&paragraph(vec![run("l", text)]), expected);
        }
        let image = Block::Image { alt: "a]b*c*".to_owned(), src: "x.png".to_owned(), width: None };
        written(&Document { blocks: vec![image] }, r"![a\]b\*c\*](x.png)");
    }

    #[test]
    fn an_address_ends_where_it_ended() {
        for (href, expected) in [
            ("https://a.fr/b_(c)", "https://a.fr/b_(c)"),
            ("", ""),
            ("a b", "<a b>"),
            ("a)", "<a)>"),
            ("(a", "<(a>"),
            (")a(", "<)a(>"),
            ("<a>", r"<\<a\>>"),
        ] {
            let mut link = run("", "x");
            if let Inline::Text { marks, .. } = &mut link {
                marks.link = Some(href.to_owned());
            }
            written(&paragraph(vec![link]), &format!("[x]({expected})"));
        }
    }

    /// Tight, as an item is, where what follows would not be read into it.
    #[test]
    fn an_item_s_blocks_are_parted_where_the_next_would_continue_the_one_before() {
        for (markdown, tight) in [
            ("- a\n\n  b", false),
            ("- a\n\n  ---", false),
            ("- a\n\n  3. b", false),
            ("- a\n\n  0. b", false),
            ("- a\n\n  1. ", false),
            ("- a\n\n  - ", false),
            ("- a\n\n  - \n    ---", false),
            ("- \n  ---\n  - b", true),
            ("- > a\n\n  b", false),
            ("- > a\n\n  > b", false),
            ("- - a\n\n  b", false),
            ("- a\n\n  ![b](c)", false),
            ("- a\n  1. b", true),
            ("- a\n  - b", true),
            ("- a\n  > b", true),
            ("- a\n  # b", true),
            ("- # a\n  b", true),
            ("- ```\n  a\n  ```\n  b", true),
        ] {
            let document = read(markdown);
            assert_eq!(write(&document), markdown);
            assert_eq!(document.blocks.len(), 1, "{markdown}");
            assert_eq!(!markdown.contains("\n\n"), tight);
        }
    }

    #[test]
    fn what_starts_an_item_is_read_in_it() {
        for markdown in [
            "- \n  ---",
            "1. \n   ---\n   a",
            "- [ ] \n  # a",
            "- [x] \n  ```\n  a\n  ```",
            "- [ ] \n  > a",
            "- [ ] \n  - a",
            "- [ ] ![a](b)",
            "- # a",
            "- > a",
        ] {
            let document = read(markdown);
            assert_eq!(write(&document), markdown);
            assert_eq!(document.blocks.len(), 1, "{markdown}");
        }
        let rule = Block::List {
            kind: ListKind::Task,
            items: vec![Item {
                checked: true,
                blocks: vec![Block::Rule, Block::Paragraph(vec![run("", "a")])],
            }],
        };
        let document = Document { blocks: vec![rule] };
        assert_eq!(read(&write(&document)), document);
    }

    #[test]
    fn a_star_against_a_field_is_a_star() {
        for (text, expected) in
            [("*{{a}}*", r"\*{{a}}\*"), ("{{a}}_{{b}}", "{{a}}\\_{{b}}"), ("{{a}} * {{b}}", "{{a}} * {{b}}")]
        {
            written(&paragraph(vec![run("", text)]), expected);
        }
    }

    #[test]
    fn four_spaces_that_start_a_paragraph_are_no_code() {
        for (text, expected) in
            [("    a", "&#32;   a"), ("     a", "&#32;    a"), ("\ta", "&#9;a"), (" \ta", " &#9;a")]
        {
            let markdown = write(&paragraph(vec![run("", text)]));
            assert_eq!(markdown, expected);
            assert!(matches!(read(&markdown).blocks[0], Block::Paragraph(_)));
        }
    }
}
