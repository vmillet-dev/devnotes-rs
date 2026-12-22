//! Markdown read into the document by `pulldown-cmark`, with the core's options (`notes::markdown`,
//! held equal by a test there): what the schema does not hold is read as what it shows — raw HTML
//! as its text, a footnote as its brackets, a reference link as a link.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::model::{Block, Cell, Document, Inline, Item, ListKind, Marks};

pub const OPTIONS: Options = Options::ENABLE_TABLES
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_STRIKETHROUGH);

/// What is being read, innermost last.
enum Open {
    Blocks(Vec<Block>),
    Quote(Vec<Block>),
    List {
        kind: ListKind,
        items: Vec<Item>,
    },
    Item(Item),
    /// Text not in a paragraph of its own: a tight list's item, or an HTML block.
    Loose(Vec<Inline>),
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Code {
        language: String,
        text: String,
    },
    Table(Vec<Vec<Cell>>),
    Row(Vec<Cell>),
    Cell(Cell),
    Image {
        src: String,
        alt: String,
    },
}

struct Reader {
    open: Vec<Open>,
    marks: Marks,
    /// Emphasis can nest in itself: `*a *b* c*`.
    depth: [u32; 3],
    /// Quotes, lists and items opened past `MAX_DEPTH`, read as what is around them.
    flattened: usize,
}

/// How deep quotes and lists nest. Each level is a frame of every walk over the tree, of its
/// drawing and of its drop: a Note imported or pasted thousands deep would overflow the stack.
pub(crate) const MAX_DEPTH: usize = 64;

pub fn read(markdown: &str) -> Document {
    let mut reader =
        Reader { open: vec![Open::Blocks(Vec::new())], marks: Marks::default(), depth: [0; 3], flattened: 0 };
    for event in Parser::new_ext(markdown, OPTIONS) {
        reader.event(event);
    }
    while reader.open.len() > 1 {
        reader.close();
    }
    match reader.open.pop() {
        Some(Open::Blocks(blocks)) => Document { blocks },
        _ => Document::default(),
    }
}

impl Reader {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(TagEnd::Emphasis) => self.mark(0, false),
            Event::End(TagEnd::Strong) => self.mark(1, false),
            Event::End(TagEnd::Strikethrough) => self.mark(2, false),
            Event::End(TagEnd::Link) => self.marks.link = None,
            Event::End(TagEnd::HtmlBlock) => self.close(),
            Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item) if self.flattened > 0 => {
                self.end_loose();
                self.flattened -= 1;
            }
            Event::End(_) => {
                self.end_loose();
                self.close();
            }
            Event::Text(text) => self.text(&text),
            Event::Code(code) => {
                let marks = Marks { code: true, ..self.marks.clone() };
                self.inline(Inline::Text { text: code.into_string(), marks });
            }
            Event::InlineHtml(html) if is_break(&html) => self.inline(Inline::HardBreak),
            Event::Html(html) | Event::InlineHtml(html) => {
                let text = without_tags(&html);
                self.text(text.trim_end_matches('\n'));
            }
            Event::SoftBreak => self.text("\n"),
            Event::HardBreak => self.inline(Inline::HardBreak),
            Event::Rule => self.block(Block::Rule),
            Event::TaskListMarker(checked) if self.flattened == 0 => {
                if let Some(Open::Item(item)) = self.open.last_mut() {
                    item.checked = checked;
                }
                if let Some(Open::List { kind, .. }) = self.open.iter_mut().rev().nth(1) {
                    *kind = ListKind::Task;
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        if is_block(&tag) {
            self.end_loose();
        }
        let open = match tag {
            Tag::Paragraph => Open::Paragraph(Vec::new()),
            Tag::Heading { level, .. } => Open::Heading { level: heading_level(level), content: Vec::new() },
            Tag::BlockQuote(_) | Tag::List(_) if self.depth() == MAX_DEPTH => {
                self.flattened += 1;
                return;
            }
            Tag::Item if self.flattened > 0 => {
                self.flattened += 1;
                return;
            }
            Tag::BlockQuote(_) => Open::Quote(Vec::new()),
            Tag::CodeBlock(kind) => Open::Code {
                language: match kind {
                    CodeBlockKind::Fenced(language) => language.into_string(),
                    CodeBlockKind::Indented => String::new(),
                },
                text: String::new(),
            },
            Tag::HtmlBlock => Open::Loose(Vec::new()),
            Tag::List(start) => Open::List {
                kind: start.map_or(ListKind::Bullet, |start| ListKind::Ordered { start }),
                items: Vec::new(),
            },
            Tag::Item => Open::Item(Item { checked: false, blocks: Vec::new() }),
            Tag::Table(_) => Open::Table(Vec::new()),
            Tag::TableHead | Tag::TableRow => Open::Row(Vec::new()),
            Tag::TableCell => Open::Cell(Vec::new()),
            Tag::Emphasis => return self.mark(0, true),
            Tag::Strong => return self.mark(1, true),
            Tag::Strikethrough => return self.mark(2, true),
            Tag::Link { dest_url, .. } => {
                self.marks.link = Some(dest_url.into_string());
                return;
            }
            Tag::Image { dest_url, .. } => Open::Image { src: dest_url.into_string(), alt: String::new() },
            _ => return,
        };
        self.open.push(open);
    }

    fn depth(&self) -> usize {
        let nests = |open: &&Open| matches!(open, Open::Quote(_) | Open::List { .. });
        self.open.iter().filter(nests).count()
    }

    fn mark(&mut self, which: usize, on: bool) {
        let depth = &mut self.depth[which];
        *depth = if on { *depth + 1 } else { depth.saturating_sub(1) };
        let worn = *depth > 0;
        match which {
            0 => self.marks.italic = worn,
            1 => self.marks.bold = worn,
            _ => self.marks.strike = worn,
        }
    }

    fn close(&mut self) {
        let Some(open) = self.open.pop() else {
            return;
        };
        match open {
            Open::Blocks(blocks) => self.open.push(Open::Blocks(blocks)),
            Open::Quote(blocks) => self.block(Block::Quote(typed_in(blocks))),
            Open::List { kind, items } => self.block(Block::List { kind, items }),
            Open::Item(mut item) => {
                item.blocks = typed_in(item.blocks);
                if let Some(Open::List { items, .. }) = self.open.last_mut() {
                    items.push(item);
                }
            }
            Open::Loose(content) | Open::Paragraph(content) => {
                if !content.is_empty() {
                    self.block(Block::Paragraph(content));
                }
            }
            Open::Heading { level, content } => self.block(Block::Heading { level, content }),
            Open::Code { language, mut text } => {
                // The fence's own line end: the editor's code ends on its last character.
                if text.ends_with('\n') {
                    text.pop();
                }
                self.block(Block::CodeBlock { language, text });
            }
            Open::Table(rows) => self.block(Block::Table(rows)),
            Open::Row(cells) => {
                if let Some(Open::Table(rows)) = self.open.last_mut() {
                    rows.push(cells);
                }
            }
            Open::Cell(cell) => {
                if let Some(Open::Row(cells)) = self.open.last_mut() {
                    cells.push(cell);
                }
            }
            Open::Image { src, alt } => {
                let (src, width) = crate::picture::read(src);
                self.block(Block::Image { alt, src, width });
            }
        }
    }

    /// A block where it belongs; a paragraph read so far is closed first, so it comes before.
    fn block(&mut self, block: Block) {
        if let Some(Open::Paragraph(content)) = self.open.last_mut() {
            let content = std::mem::take(content);
            self.open.pop();
            if !content.is_empty() {
                self.block(Block::Paragraph(content));
            }
            self.block(block);
            self.open.push(Open::Paragraph(Vec::new()));
            return;
        }
        self.end_loose();
        match self.open.last_mut() {
            Some(Open::Blocks(blocks) | Open::Quote(blocks)) => blocks.push(block),
            Some(Open::Item(item)) => item.blocks.push(block),
            _ => {}
        }
    }

    /// A tight item's text becomes its first paragraph once a block follows it.
    fn end_loose(&mut self) {
        if matches!(self.open.last(), Some(Open::Loose(_))) {
            self.close();
        }
    }

    fn text(&mut self, text: &str) {
        if let Some(Open::Code { text: code, .. }) = self.open.last_mut() {
            code.push_str(text);
            return;
        }
        if let Some(Open::Image { alt, .. }) = self.open.last_mut() {
            alt.push_str(text);
            return;
        }
        if self.marks.link.is_some() {
            let marks = self.marks.clone();
            self.inline(Inline::Text { text: text.to_owned(), marks });
            return;
        }
        for (piece, link) in autolinks(text) {
            let marks = Marks { link, ..self.marks.clone() };
            self.inline(Inline::Text { text: piece.to_owned(), marks });
        }
    }

    /// Into the paragraph, heading or cell being read; a list's tight item opens one of its own.
    fn inline(&mut self, inline: Inline) {
        if matches!(self.open.last(), Some(Open::Item(_) | Open::Blocks(_) | Open::Quote(_))) {
            self.open.push(Open::Loose(Vec::new()));
        }
        let Some(
            Open::Paragraph(content)
            | Open::Loose(content)
            | Open::Heading { content, .. }
            | Open::Cell(content),
        ) = self.open.last_mut()
        else {
            return;
        };
        if let (Some(Inline::Text { text, marks }), Inline::Text { text: more, marks: worn }) =
            (content.last_mut(), &inline)
            && marks == worn
        {
            text.push_str(more);
            return;
        }
        content.push(inline);
    }
}

/// An item or a quote with nothing in it holds a paragraph to type in.
fn typed_in(blocks: Vec<Block>) -> Vec<Block> {
    if blocks.is_empty() {
        return vec![Block::Paragraph(Vec::new())];
    }
    blocks
}

fn is_block(tag: &Tag<'_>) -> bool {
    matches!(
        tag,
        Tag::Paragraph
            | Tag::Heading { .. }
            | Tag::BlockQuote(_)
            | Tag::CodeBlock(_)
            | Tag::HtmlBlock
            | Tag::List(_)
            | Tag::Item
            | Tag::Table(_)
    )
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// `<br>`, how a cell or a heading writes a break.
fn is_break(html: &str) -> bool {
    html.trim_matches(['<', '>', '/', ' ']).eq_ignore_ascii_case("br")
}

/// HTML read as the text it shows.
fn without_tags(html: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for glyph in html.chars() {
        match glyph {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => text.push(glyph),
            _ => {}
        }
    }
    text
}

/// A bare `http://` or `https://` address is a link to itself, as the reference's editor read it.
fn autolinks(text: &str) -> Vec<(&str, Option<String>)> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(at) = ["https://", "http://"].iter().filter_map(|scheme| rest.find(scheme)).min() {
        let end = rest[at..].find(char::is_whitespace).map_or(rest.len(), |end| at + end);
        let url = rest[at..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        let end = at + url.len();
        if !rest[..at].is_empty() {
            pieces.push((&rest[..at], None));
        }
        pieces.push((&rest[at..end], Some(url.to_owned())));
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        pieces.push((rest, None));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_item_or_quote_has_a_paragraph_to_type_in() {
        let empty = Block::Paragraph(Vec::new());
        let item = |checked| Item { checked, blocks: vec![empty.clone()] };
        for (markdown, kind, checked) in [
            ("-", ListKind::Bullet, false),
            ("2.", ListKind::Ordered { start: 2 }, false),
            ("- [x] \n", ListKind::Task, true),
        ] {
            let items = vec![item(checked)];
            assert_eq!(read(markdown).blocks, [Block::List { kind, items }], "{markdown}");
        }
        assert_eq!(read(">").blocks, [Block::Quote(vec![empty])]);
    }

    #[test]
    fn a_break_written_in_html_is_a_break() {
        for html in ["<br>", "<br/>", "<br />", "<BR>"] {
            let document = read(&format!("a{html}b"));
            let expected = vec![Inline::text("a"), Inline::HardBreak, Inline::text("b")];
            assert_eq!(document.blocks, [Block::Paragraph(expected)], "{html}");
        }
        let document = read("a<b>b</b>");
        assert_eq!(document.blocks, [Block::Paragraph(vec![Inline::text("ab")])]);
    }

    fn only(markdown: &str) -> Block {
        let mut blocks = read(markdown).blocks;
        assert_eq!(blocks.len(), 1, "{markdown}");
        blocks.remove(0)
    }

    fn run(text: &str, marks: Marks) -> Inline {
        let text = text.to_owned();
        Inline::Text { text, marks }
    }

    #[test]
    fn marks_nest_and_end_where_they_end() {
        let italic = Marks { italic: true, ..Marks::default() };
        let both = Marks { bold: true, ..italic.clone() };
        assert_eq!(
            only("*a **b** c* d"),
            Block::Paragraph(vec![
                run("a ", italic.clone()),
                run("b", both),
                run(" c", italic.clone()),
                Inline::text(" d")
            ])
        );
        assert_eq!(only("*a *b* c* d"), Block::Paragraph(vec![run("a b c", italic), Inline::text(" d")]));
    }

    #[test]
    fn a_bare_address_is_a_link_to_itself_without_the_mark_that_ends_its_sentence() {
        let links = |text: &str| -> Vec<String> {
            autolinks(text).into_iter().filter_map(|(_, link)| link).collect()
        };

        assert_eq!(links("voir https://a.fr."), ["https://a.fr"]);
        assert_eq!(links("(http://a.fr/b?c=d), puis https://e.fr!"), ["http://a.fr/b?c=d", "https://e.fr"]);
        assert_eq!(links("https://a.fr\nb"), ["https://a.fr"]);
        assert!(links("a.fr, ftp://b.fr").is_empty());
        assert_eq!(
            autolinks("a https://b c"),
            [("a ", None), ("https://b", Some("https://b".to_owned())), (" c", None)]
        );
    }

    #[test]
    fn an_address_inside_a_link_is_that_link_s() {
        let link = Marks { link: Some("https://b".to_owned()), ..Marks::default() };
        assert_eq!(only("[https://a](https://b)"), Block::Paragraph(vec![run("https://a", link)]));
    }

    #[test]
    fn html_is_the_text_it_shows() {
        for (html, text) in
            [("a <u>b</u> > c", "a b > c"), ("<div>\na\n</div>", "a"), ("a <!-- b --> c", "a  c")]
        {
            let shown = match only(html) {
                Block::Paragraph(content) => crate::inlines::plain(&content),
                other => panic!("{other:?}"),
            };
            assert_eq!(shown, text, "{html}");
        }
    }

    #[test]
    fn an_image_among_words_stands_between_two_paragraphs() {
        let blocks = read("a ![b *c*](d) e").blocks;

        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[1], Block::Image { alt, src, .. } if alt == "b c" && src == "d"));
        assert_eq!(read("![b](d)").blocks.len(), 1);
    }

    #[test]
    fn an_image_in_a_heading_or_a_cell_is_left_out() {
        for markdown in ["# a ![b](c)", "| a ![b](c) |\n| --- |"] {
            assert_eq!(read(markdown).blocks.len(), 1, "{markdown}");
        }
    }

    #[test]
    fn a_tight_item_s_text_comes_before_the_blocks_under_it() {
        let Block::List { items, .. } = only("- a\n  > b\n- c\n  - d\n\n    e") else {
            panic!("a list");
        };

        let kinds = |item: &Item| item.blocks.iter().map(std::mem::discriminant).collect::<Vec<_>>();
        let paragraph = std::mem::discriminant(&Block::Paragraph(Vec::new()));
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| item.blocks.len() == 2 && kinds(item)[0] == paragraph));
    }

    #[test]
    fn a_box_makes_its_list_a_task_list() {
        let Block::List { kind, items } = only("1. [x] a\n2. [ ] b") else {
            panic!("a list");
        };

        assert_eq!(kind, ListKind::Task);
        assert_eq!(items.iter().map(|item| item.checked).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn a_fence_gives_its_language_and_an_indented_block_none() {
        let code = |markdown: &str| match only(markdown) {
            Block::CodeBlock { language, text } => (language, text),
            other => panic!("{other:?}"),
        };

        assert_eq!(code("```rust\na\n\n```"), ("rust".into(), "a\n".into()));
        assert_eq!(code("    a\n    b"), (String::new(), "a\nb".into()));
        assert_eq!(code("```\n```"), (String::new(), String::new()));
    }

    /// The quotes past the depth kept are read as the one around them.
    #[test]
    fn quotes_nested_too_deep_are_flattened_and_their_text_kept_in_order() {
        let deep = "> ".repeat(MAX_DEPTH + 5);
        let mut block = only(&format!("{deep}a\n>\n> b"));

        let mut depth = 0;
        let mut texts = Vec::new();
        while let Block::Quote(inner) = block {
            depth += 1;
            for other in &inner[1..] {
                if let Block::Paragraph(content) = other {
                    texts.push(crate::inlines::plain(content));
                }
            }
            block = inner.into_iter().next().unwrap();
        }
        assert_eq!(depth, MAX_DEPTH);
        assert_eq!(block, Block::Paragraph(vec![Inline::text("a")]));
        assert_eq!(texts, ["b"]);
    }

    /// The items past it are paragraphs of the last item kept, whose box is its own.
    #[test]
    fn lists_nested_too_deep_are_flattened_and_their_text_kept_in_order() {
        let mut markdown = String::new();
        for level in 0..MAX_DEPTH + 2 {
            let indent = "  ".repeat(level);
            markdown.push_str(&format!("{indent}- [ ] {level}\n"));
        }
        let last = "  ".repeat(MAX_DEPTH + 1);
        let mut block = only(&format!("{markdown}{last}- [x] after"));

        let mut texts = Vec::new();
        let mut depth = 0;
        while let Block::List { kind, mut items } = block {
            assert_eq!((kind, items.len(), items[0].checked), (ListKind::Task, 1, false));
            depth += 1;
            texts = items[0].blocks.clone();
            block = items.remove(0).blocks.pop().unwrap();
        }
        assert_eq!(depth, MAX_DEPTH);
        let said: Vec<String> = texts
            .iter()
            .map(|block| match block {
                Block::Paragraph(content) => crate::inlines::plain(content),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(said, ["63", "64", "65", "after"]);
    }
}
