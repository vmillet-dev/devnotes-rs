//! A page's HTML pasted into a Note, read as the reference's editor read it (`golden/html-paste`):
//! headings, paragraphs, lists, quotes, tables, emphasis, links and line breaks; a `pre` as a code
//! block whose marks are dropped; a span's weight and slant as bold and italic. Everything else is
//! its text. `html5ever` tokenizes; the tree is built here, as `read` builds Markdown's.

use std::cell::RefCell;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

use crate::inlines;
use crate::model::{Block, Cell, Document, Inline, Item, ListKind, Marks};

/// What the clipboard's page wrote that a Note keeps formatted (the reference's `formatted()`):
/// emphasis, a link, a heading, a list, a quote or a table — and no code, which pastes as text.
pub fn formatted(html: &str) -> bool {
    let names: Vec<String> = pieces(html)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Open { name, href, .. } if name != "a" || href.is_some() => Some(name),
            _ => None,
        })
        .collect();
    let has = |wanted: &[&str]| names.iter().any(|name| wanted.contains(&name.as_str()));
    !has(&["pre", "code"])
        && has(&[
            "b",
            "strong",
            "i",
            "em",
            "a",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "ul",
            "ol",
            "blockquote",
            "table",
        ])
}

/// The HTML as a document; a Windows `CF_HTML` header before the markup is dropped.
pub fn from_html(html: &str) -> Document {
    let mut builder = Builder::default();
    for piece in pieces(html) {
        builder.piece(piece);
    }
    builder.finish()
}

#[derive(Debug)]
enum Piece {
    Open {
        name: String,
        href: Option<String>,
        style: String,
    },
    Close(String),
    Text(String),
}

#[derive(Default)]
struct Sink {
    pieces: RefCell<Vec<Piece>>,
}

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let piece = match token {
            Token::TagToken(Tag {
                kind, name, attrs, ..
            }) => {
                let name = name.to_string();
                let attribute = |wanted: &str| {
                    attrs
                        .iter()
                        .find(|attr| &*attr.name.local == wanted)
                        .map(|attr| attr.value.to_string())
                };
                match kind {
                    TagKind::StartTag => Piece::Open {
                        href: attribute("href"),
                        style: attribute("style").unwrap_or_default(),
                        name,
                    },
                    TagKind::EndTag => Piece::Close(name),
                }
            }
            Token::CharacterTokens(text) => Piece::Text(text.to_string()),
            _ => return TokenSinkResult::Continue,
        };
        self.pieces.borrow_mut().push(piece);
        TokenSinkResult::Continue
    }
}

fn pieces(html: &str) -> Vec<Piece> {
    let markup = if html.starts_with("Version:") {
        html.find('<').map_or("", |at| &html[at..])
    } else {
        html
    };
    let tokenizer = Tokenizer::new(Sink::default(), TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(markup));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.pieces.take()
}

/// What is being read, innermost last.
enum Open {
    Blocks(Vec<Block>),
    Quote(Vec<Block>),
    List { kind: ListKind, items: Vec<Item> },
    Item(Vec<Block>),
    Text { level: u8, content: Vec<Inline> },
    Code(String),
    Table(Vec<Vec<Cell>>),
    Row(Vec<Cell>),
    Cell(Cell),
}

struct Builder {
    open: Vec<Open>,
    marks: Marks,
    /// Each open inline tag and what it turned on.
    worn: Vec<(String, Marks)>,
    /// Inside `head`, `style` or `script`: nothing shown.
    hidden: u32,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            open: vec![Open::Blocks(Vec::new())],
            marks: Marks::default(),
            worn: Vec::new(),
            hidden: 0,
        }
    }
}

impl Builder {
    fn piece(&mut self, piece: Piece) {
        match piece {
            Piece::Open { name, href, style } => self.open_tag(&name, href, &style),
            Piece::Close(name) => self.close_tag(&name),
            Piece::Text(text) if self.hidden == 0 => self.text(&text),
            Piece::Text(_) => {}
        }
    }

    fn open_tag(&mut self, name: &str, href: Option<String>, style: &str) {
        match name {
            "head" | "style" | "script" | "title" => self.hidden += 1,
            "p" | "div" => self.start(Open::Text {
                level: 0,
                content: Vec::new(),
            }),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name[1..].parse().unwrap_or(1);
                self.start(Open::Text {
                    level,
                    content: Vec::new(),
                });
            }
            "ul" | "ol" => {
                let kind = if name == "ol" {
                    ListKind::Ordered { start: 1 }
                } else {
                    ListKind::Bullet
                };
                self.start(Open::List {
                    kind,
                    items: Vec::new(),
                });
            }
            "li" => {
                self.close_to(|open| matches!(open, Open::List { .. }));
                self.start(Open::Item(Vec::new()));
            }
            "blockquote" => self.start(Open::Quote(Vec::new())),
            "pre" => self.start(Open::Code(String::new())),
            "table" => self.start(Open::Table(Vec::new())),
            "tr" => {
                self.close_to(|open| matches!(open, Open::Table(_)));
                self.start(Open::Row(Vec::new()));
            }
            "td" | "th" => {
                self.close_to(|open| matches!(open, Open::Row(_)));
                self.start(Open::Cell(Vec::new()));
            }
            "br" => self.line_break(),
            _ => self.wear(name, href, style),
        }
    }

    /// An inline tag's marks, kept until it closes.
    fn wear(&mut self, name: &str, href: Option<String>, style: &str) {
        let before = self.marks.clone();
        let style = style.to_ascii_lowercase().replace(' ', "");
        let weight = style
            .split(';')
            .find_map(|rule| rule.strip_prefix("font-weight:"))
            .unwrap_or_default();
        match name {
            // A page copied whole can be wrapped in a `b` whose weight is normal.
            "b" | "strong" => self.marks.bold |= weight != "normal",
            "i" | "em" => self.marks.italic = true,
            "s" | "del" | "strike" => self.marks.strike = true,
            "code" => self.marks.code = true,
            "a" => self.marks.link = href,
            "span" => {
                if weight == "bold" || weight.parse::<u32>().is_ok_and(|weight| weight >= 600) {
                    self.marks.bold = true;
                }
                if style.contains("font-style:italic") {
                    self.marks.italic = true;
                }
            }
            _ => return,
        }
        self.worn.push((name.to_owned(), before));
    }

    fn close_tag(&mut self, name: &str) {
        match name {
            "head" | "style" | "script" | "title" => self.hidden = self.hidden.saturating_sub(1),
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "li"
            | "blockquote" | "pre" | "table" | "tr" | "td" | "th" => self.close_until(name),
            _ => {
                if let Some(at) = self.worn.iter().rposition(|(worn, _)| worn == name) {
                    self.marks = self.worn[at].1.clone();
                    self.worn.truncate(at);
                }
            }
        }
    }

    /// A block opens: text read so far in a paragraph of its own is closed first.
    fn start(&mut self, open: Open) {
        if matches!(self.open.last(), Some(Open::Text { .. })) {
            self.close();
        }
        self.open.push(open);
    }

    /// What an end tag left out would have closed: up to the innermost `parent`, if there is one.
    fn close_to(&mut self, parent: impl Fn(&Open) -> bool) {
        if self.open.iter().any(&parent) {
            while self.open.last().is_some_and(|open| !parent(open)) {
                self.close();
            }
        }
    }

    /// Closes what is open down to the block `name` opened.
    fn close_until(&mut self, name: &str) {
        let matches = |open: &Open| match open {
            Open::Text { .. } => ["p", "div", "h1", "h2", "h3", "h4", "h5", "h6"].contains(&name),
            Open::List { .. } => name == "ul" || name == "ol",
            Open::Item(_) => name == "li",
            Open::Quote(_) => name == "blockquote",
            Open::Code(_) => name == "pre",
            Open::Table(_) => name == "table",
            Open::Row(_) => name == "tr",
            Open::Cell(_) => name == "td" || name == "th",
            Open::Blocks(_) => false,
        };
        if !self.open.iter().any(matches) {
            return;
        }
        while let Some(last) = self.open.last() {
            let done = matches(last);
            self.close();
            if done {
                return;
            }
        }
    }

    fn close(&mut self) {
        let Some(open) = self.open.pop() else {
            return;
        };
        match open {
            Open::Blocks(blocks) => self.open.push(Open::Blocks(blocks)),
            Open::Text { level, mut content } => {
                trim(&mut content);
                if !content.is_empty() {
                    let block = if level == 0 {
                        Block::Paragraph(content)
                    } else {
                        Block::Heading { level, content }
                    };
                    self.block(block);
                }
            }
            Open::Quote(blocks) => self.block(Block::Quote(blocks)),
            Open::List { kind, items } => self.block(Block::List { kind, items }),
            Open::Item(blocks) => {
                if let Some(Open::List { items, .. }) = self.open.last_mut() {
                    items.push(Item {
                        checked: false,
                        blocks,
                    });
                } else {
                    for block in blocks {
                        self.block(block);
                    }
                }
            }
            Open::Code(text) => self.block(Block::CodeBlock {
                language: String::new(),
                text: text.trim_end_matches('\n').to_owned(),
            }),
            Open::Table(rows) => self.block(Block::Table(rows)),
            Open::Row(cells) => {
                if let Some(Open::Table(rows)) = self.open.last_mut() {
                    rows.push(cells);
                }
            }
            Open::Cell(mut cell) => {
                trim(&mut cell);
                if let Some(Open::Row(cells)) = self.open.last_mut() {
                    cells.push(cell);
                }
            }
        }
    }

    fn block(&mut self, block: Block) {
        match self.open.last_mut() {
            Some(Open::Blocks(blocks) | Open::Quote(blocks) | Open::Item(blocks)) => {
                blocks.push(block);
            }
            // A list right in a list is of its last item.
            Some(Open::List { items, .. }) => match items.last_mut() {
                Some(item) => item.blocks.push(block),
                None => items.push(Item {
                    checked: false,
                    blocks: vec![block],
                }),
            },
            Some(Open::Cell(cell)) => add_text(&block, cell),
            _ => {}
        }
    }

    fn line_break(&mut self) {
        if let Some(Open::Code(text)) = self.open.last_mut() {
            text.push('\n');
            return;
        }
        if let Some(content) = self.content() {
            content.push(Inline::HardBreak);
        }
    }

    /// Text outside a `pre` has its spaces collapsed, as a page shows it.
    fn text(&mut self, text: &str) {
        if let Some(Open::Code(code)) = self.open.last_mut() {
            code.push_str(text);
            return;
        }
        let mut collapsed = String::with_capacity(text.len());
        for glyph in text.chars() {
            if glyph.is_whitespace() && glyph != '\u{a0}' {
                if !collapsed.ends_with(' ') {
                    collapsed.push(' ');
                }
            } else {
                collapsed.push(glyph);
            }
        }
        let marks = self.marks.clone();
        let Some(content) = self.content() else {
            return;
        };
        let at_start = content.is_empty() || matches!(content.last(), Some(Inline::HardBreak));
        let collapsed = if at_start {
            collapsed.trim_start().to_owned()
        } else {
            collapsed
        };
        if collapsed.is_empty() {
            return;
        }
        let at = inlines::len(content);
        inlines::insert(
            content,
            at,
            Inline::Text {
                text: collapsed,
                marks,
            },
        );
    }

    /// Where inline content goes: the open paragraph or cell, or one opened for loose text.
    fn content(&mut self) -> Option<&mut Vec<Inline>> {
        if matches!(
            self.open.last(),
            Some(Open::Blocks(_) | Open::Quote(_) | Open::Item(_))
        ) {
            self.open.push(Open::Text {
                level: 0,
                content: Vec::new(),
            });
        }
        match self.open.last_mut() {
            Some(Open::Text { content, .. } | Open::Cell(content)) => Some(content),
            _ => None,
        }
    }

    fn finish(mut self) -> Document {
        while self.open.len() > 1 {
            self.close();
        }
        match self.open.pop() {
            Some(Open::Blocks(blocks)) => Document { blocks },
            _ => Document::default(),
        }
    }
}

/// A cell holds text alone: that of the block, on a line of its own.
fn add_text(block: &Block, cell: &mut Cell) {
    match block {
        Block::Paragraph(content) | Block::Heading { content, .. } => {
            if !cell.is_empty() {
                cell.push(Inline::HardBreak);
            }
            cell.extend(content.iter().cloned());
        }
        Block::CodeBlock { text, .. } => {
            add_text(&Block::Paragraph(vec![Inline::text(text)]), cell);
        }
        Block::Quote(blocks) => blocks.iter().for_each(|each| add_text(each, cell)),
        Block::List { items, .. } => items
            .iter()
            .flat_map(|item| &item.blocks)
            .for_each(|each| add_text(each, cell)),
        Block::Table(rows) => rows
            .iter()
            .flatten()
            .for_each(|content| add_text(&Block::Paragraph(content.clone()), cell)),
        Block::Image { .. } | Block::Rule => {}
    }
}

/// A block's text without the spaces its markup left at its ends.
fn trim(content: &mut Vec<Inline>) {
    while matches!(content.last(), Some(Inline::HardBreak)) {
        content.pop();
    }
    if let Some(Inline::Text { text, .. }) = content.last_mut() {
        let kept = text.trim_end().len();
        text.truncate(kept);
    }
    inlines::normalize(content);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_s_html_becomes_markdown() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../golden/html-paste/cases.json")).unwrap();
        let differing: Vec<String> = cases
            .iter()
            .filter_map(|case| {
                let html = case["input"].as_str().unwrap();
                let written = crate::write(&from_html(html));
                let expected = case["output"].as_str().unwrap();
                (written != expected)
                    .then(|| format!("{html}\n  gave {written:?}\n  want {expected:?}"))
            })
            .collect();
        assert!(differing.is_empty(), "{}", differing.join("\n"));
    }

    #[test]
    fn only_a_page_s_formatting_is_kept_and_code_pastes_as_text() {
        assert!(formatted("<p>Du <b>gras</b></p>"));
        assert!(formatted("<a href=\"https://a.fr\">lien</a>"));
        assert!(!formatted("<a>sans adresse</a>"));
        assert!(!formatted("<pre><code><b>npm</b></code></pre>"));
        assert!(!formatted("<div>du texte</div>"));
        assert!(!formatted("   "));
    }

    /// Windows hands the fragment alone, which a browser may start with a word.
    #[test]
    fn the_words_before_the_first_tag_are_kept() {
        assert_eq!(crate::write(&from_html("du <b>gras</b>")), "du **gras**");
        assert_eq!(crate::write(&from_html("du texte")), "du texte");
        assert_eq!(from_html("Version:0.9\r\n").blocks, []);
    }

    #[test]
    fn a_cell_keeps_the_text_of_the_blocks_in_it() {
        for (cell, expected) in [
            ("<p>a</p>", "a"),
            ("<p>a</p><p><b>b</b></p>", "a\nb"),
            ("a<h2>b</h2>", "a\nb"),
            ("<ul><li>a</li><li>b</li></ul>", "a\nb"),
            ("<blockquote><p>a</p></blockquote>", "a"),
            ("<pre>a b</pre>", "a b"),
            ("<table><tr><td>a</td><td>b</td></tr></table>", "a\nb"),
        ] {
            let document = from_html(&format!("<table><tr><td>{cell}</td></tr></table>"));
            let [Block::Table(rows)] = document.blocks.as_slice() else {
                panic!("a table: {document:?}");
            };
            assert_eq!(inlines::plain(&rows[0][0]), expected, "{cell}");
            assert_eq!((rows.len(), rows[0].len()), (1, 1), "{cell}");
        }
        let bold = from_html("<table><tr><td><p><b>a</b></p></td></tr></table>");
        assert_eq!(crate::write(&bold), "| **a** |\n| ----- |");
    }

    #[test]
    fn a_list_right_in_a_list_is_of_its_last_item() {
        let markdown = |html: &str| crate::write(&from_html(html));

        assert_eq!(
            markdown("<ul><li>a</li><ul><li>b</li></ul></ul>"),
            "- a\n  - b"
        );
        assert_eq!(markdown("<ul><ul><li>a</li></ul></ul>"), "- - a");
        assert_eq!(markdown("<li>a</li>"), "a");
    }

    #[test]
    fn an_end_tag_left_out_is_read_where_html_puts_it() {
        let markdown = |html: &str| crate::write(&from_html(html));

        assert_eq!(markdown("<ul><li>a<li>b</ul>c"), "- a\n- b\n\nc");
        assert_eq!(
            markdown("<ul><li>a<ul><li>b</ul><li>c</ul>"),
            "- a\n  - b\n- c"
        );
        assert_eq!(
            markdown("<table><tr><td>a<td>b<tr><td>c<td>d</table>"),
            "| a   | b   |\n| --- | --- |\n| c   | d   |"
        );
    }

    #[test]
    fn a_bold_tag_of_normal_weight_is_not_bold() {
        let markdown = |html: &str| crate::write(&from_html(html));

        assert_eq!(
            markdown("<b style=\"font-weight: normal\">a <b>b</b></b>"),
            "a **b**"
        );
        assert_eq!(
            markdown("<b>a<b style=\"font-weight:normal\">b</b></b>"),
            "**ab**"
        );
    }

    #[test]
    fn a_windows_header_before_the_markup_is_dropped() {
        let html = "Version:0.9\r\nStartHTML:0000000105\r\n<html><body><!--StartFragment--><b>gras</b><!--EndFragment--></body></html>";
        assert_eq!(crate::write(&from_html(html)), "**gras**");
    }

    fn markdown(html: &str) -> String {
        crate::write(&from_html(html))
    }

    #[test]
    fn each_tag_that_is_formatting_is_kept_and_no_other() {
        for tag in [
            "b",
            "strong",
            "i",
            "em",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "ul",
            "ol",
            "blockquote",
            "table",
        ] {
            assert!(formatted(&format!("<{tag}>a</{tag}>")), "{tag}");
        }
        for tag in ["p", "span", "div", "s", "code", "pre", "li", "a"] {
            assert!(!formatted(&format!("<{tag}>a</{tag}>")), "{tag}");
        }
        assert!(!formatted("<code>a</code><b>c</b>"), "code pastes as text");
        assert!(!formatted("</b>"));
    }

    #[test]
    fn each_inline_tag_is_its_mark_until_it_closes() {
        for (html, expected) in [
            ("<b>a</b>b", "**a**b"),
            ("<strong>a</strong>b", "**a**b"),
            ("<i>a</i>b", "*a*b"),
            ("<em>a</em>b", "*a*b"),
            ("<s>a</s>b", "~~a~~b"),
            ("<del>a</del>b", "~~a~~b"),
            ("<strike>a</strike>b", "~~a~~b"),
            ("<code>a</code>b", "`a`b"),
            ("<a href=\"u\">a</a>b", "[a](u)b"),
            ("<a>a</a>b", "ab"),
            ("<u>a</u>b", "ab"),
            ("<b>a<i>b</i>c</b>d", "**a*b*c**d"),
            ("<b>a</i>b</b>c", "**ab**c"),
            ("<b>a<i>b</b>c", "**a*b***c"),
            ("a</b>b", "ab"),
            ("<b><b>a</b>b</b>c", "**ab**c"),
        ] {
            assert_eq!(markdown(html), expected, "{html}");
        }
    }

    #[test]
    fn a_span_is_bold_by_its_weight_and_italic_by_its_slant() {
        for (style, expected) in [
            ("font-weight:bold", "**a**"),
            ("font-weight: 600", "**a**"),
            ("font-weight:599", "a"),
            ("font-weight:normal", "a"),
            ("color:red; FONT-WEIGHT: 700;", "**a**"),
            ("font-style: italic", "*a*"),
            ("font-style:normal", "a"),
            ("font-weight:bold;font-style:italic", "***a***"),
            ("", "a"),
        ] {
            assert_eq!(
                markdown(&format!("<span style=\"{style}\">a</span>")),
                expected,
                "{style}"
            );
        }
        assert_eq!(markdown("<b style=\"font-style:italic\">a</b>"), "**a**");
    }

    #[test]
    fn each_block_tag_is_its_block() {
        for (html, expected) in [
            ("<h3>a</h3>", "### a"),
            ("<h6>a</h6>b", "###### a\n\nb"),
            ("<div>a</div><div>b</div>", "a\n\nb"),
            ("a<p>b</p>c", "a\n\nb\n\nc"),
            ("<ul><li>a</li></ul><p>b</p>", "- a\n\nb"),
            ("<ol><li>a</li><li>b</li></ol>c", "1. a\n2. b\n\nc"),
            ("<blockquote>a</blockquote>b", "> a\n\nb"),
            ("<pre>a\nb\n</pre>c", "```\na\nb\n```\n\nc"),
            ("<pre>a<br>b</pre>", "```\na\nb\n```"),
            ("<p></p><p> </p>a", "a"),
        ] {
            assert_eq!(markdown(html), expected, "{html}");
        }
    }

    #[test]
    fn spaces_collapse_as_a_page_shows_them_but_for_those_meant_to_stay() {
        for (html, expected) in [
            ("<p>a \n\t b</p>", "a b"),
            ("<p> a </p>", "a"),
            ("<p>a&nbsp;&nbsp;b</p>", "a\u{a0}\u{a0}b"),
            ("<p>a<br> b</p>", "a  \nb"),
            ("<p>a <br><br></p>b", "a\n\nb"),
            ("<pre>a  b</pre>", "```\na  b\n```"),
            ("<p>a <b> b</b></p>", "a  **b**"),
        ] {
            assert_eq!(markdown(html), expected, "{html}");
        }
    }

    #[test]
    fn what_follows_a_block_is_out_of_it() {
        for (html, expected) in [
            (
                "<table><tr><td>a</td></tr></table>b",
                "| a   |\n| --- |\n\n\nb",
            ),
            ("<ul><li>a</li></ul>b", "- a\n\nb"),
            ("<blockquote>a</blockquote>b", "> a\n\nb"),
            ("<p>a</p></ul></table></li>b", "a\n\nb"),
        ] {
            assert_eq!(markdown(html), expected, "{html}");
        }
    }

    #[test]
    fn what_is_never_shown_is_not_pasted() {
        assert_eq!(
            markdown("<head><title>t</title><style>s</style></head><script>x</script></script>a"),
            "a"
        );
    }
}
