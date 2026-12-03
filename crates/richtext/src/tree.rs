//! Where text lives in the document: a leaf is a block holding text — a paragraph, a heading, a
//! table's cell, a code block — reached by a path through lists' items, quotes and tables. A
//! caret is always in a leaf, and moves from one to the next in reading order.

use crate::model::{Block, Document, Inline, Position};

/// The text a leaf holds.
pub enum Leaf<'a> {
    Inlines(&'a Vec<Inline>),
    Code(&'a String),
}

pub enum LeafMut<'a> {
    Inlines(&'a mut Vec<Inline>),
    Code(&'a mut String),
}

impl Leaf<'_> {
    pub fn len(&self) -> usize {
        match self {
            Leaf::Inlines(content) => content.iter().map(Inline::len).sum(),
            Leaf::Code(text) => text.chars().count(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The leaf at `path`, if the path ends on one.
pub fn leaf<'a>(document: &'a Document, path: &[usize]) -> Option<Leaf<'a>> {
    leaf_in(&document.blocks, path)
}

fn leaf_in<'a>(blocks: &'a [Block], path: &[usize]) -> Option<Leaf<'a>> {
    let (first, rest) = path.split_first()?;
    match (blocks.get(*first)?, rest) {
        (Block::Paragraph(content) | Block::Heading { content, .. }, []) => {
            Some(Leaf::Inlines(content))
        }
        (Block::CodeBlock { text, .. }, []) => Some(Leaf::Code(text)),
        (Block::List { items, .. }, [item, rest @ ..]) => leaf_in(&items.get(*item)?.blocks, rest),
        (Block::Quote(inner), rest) => leaf_in(inner, rest),
        (Block::Table(rows), [row, cell]) => Some(Leaf::Inlines(rows.get(*row)?.get(*cell)?)),
        _ => None,
    }
}

pub fn leaf_mut<'a>(document: &'a mut Document, path: &[usize]) -> Option<LeafMut<'a>> {
    leaf_mut_in(&mut document.blocks, path)
}

fn leaf_mut_in<'a>(blocks: &'a mut [Block], path: &[usize]) -> Option<LeafMut<'a>> {
    let (first, rest) = path.split_first()?;
    match (blocks.get_mut(*first)?, rest) {
        (Block::Paragraph(content) | Block::Heading { content, .. }, []) => {
            Some(LeafMut::Inlines(content))
        }
        (Block::CodeBlock { text, .. }, []) => Some(LeafMut::Code(text)),
        (Block::List { items, .. }, [item, rest @ ..]) => {
            leaf_mut_in(&mut items.get_mut(*item)?.blocks, rest)
        }
        (Block::Quote(inner), rest) => leaf_mut_in(inner, rest),
        (Block::Table(rows), [row, cell]) => {
            Some(LeafMut::Inlines(rows.get_mut(*row)?.get_mut(*cell)?))
        }
        _ => None,
    }
}

/// Every leaf's path, in reading order.
pub fn leaves(document: &Document) -> Vec<Vec<usize>> {
    let mut found = Vec::new();
    collect(&document.blocks, &mut Vec::new(), &mut found);
    found
}

fn collect(blocks: &[Block], prefix: &mut Vec<usize>, found: &mut Vec<Vec<usize>>) {
    for (at, block) in blocks.iter().enumerate() {
        prefix.push(at);
        match block {
            Block::Paragraph(_) | Block::Heading { .. } | Block::CodeBlock { .. } => {
                found.push(prefix.clone());
            }
            Block::List { items, .. } => {
                for (index, item) in items.iter().enumerate() {
                    prefix.push(index);
                    collect(&item.blocks, prefix, found);
                    prefix.pop();
                }
            }
            Block::Quote(inner) => collect(inner, prefix, found),
            Block::Table(rows) => {
                for (row, cells) in rows.iter().enumerate() {
                    for cell in 0..cells.len() {
                        found.push([prefix.as_slice(), &[row, cell]].concat());
                    }
                }
            }
            Block::Image { .. } | Block::Rule => {}
        }
        prefix.pop();
    }
}

/// The list of blocks a path's block sits in, and its index there: the document's, a quote's
/// or an item's. `None` for a table's cell.
pub fn siblings_mut<'a>(
    document: &'a mut Document,
    path: &[usize],
) -> Option<(&'a mut Vec<Block>, usize)> {
    let (last, parent) = path.split_last()?;
    let blocks = container_mut(&mut document.blocks, parent)?;
    (*last < blocks.len()).then_some((blocks, *last))
}

fn container_mut<'a>(blocks: &'a mut Vec<Block>, path: &[usize]) -> Option<&'a mut Vec<Block>> {
    let Some((first, rest)) = path.split_first() else {
        return Some(blocks);
    };
    match (blocks.get_mut(*first)?, rest) {
        (Block::List { items, .. }, [item, rest @ ..]) => {
            container_mut(&mut items.get_mut(*item)?.blocks, rest)
        }
        (Block::Quote(inner), rest) => container_mut(inner, rest),
        _ => None,
    }
}

pub fn block_mut<'a>(document: &'a mut Document, path: &[usize]) -> Option<&'a mut Block> {
    let (blocks, index) = siblings_mut(document, path)?;
    blocks.get_mut(index)
}

pub fn block<'a>(document: &'a Document, path: &[usize]) -> Option<&'a Block> {
    let (last, parent) = path.split_last()?;
    container(&document.blocks, parent)?.get(*last)
}

fn container<'a>(blocks: &'a [Block], path: &[usize]) -> Option<&'a [Block]> {
    let Some((first, rest)) = path.split_first() else {
        return Some(blocks);
    };
    match (blocks.get(*first)?, rest) {
        (Block::List { items, .. }, [item, rest @ ..]) => {
            container(&items.get(*item)?.blocks, rest)
        }
        (Block::Quote(inner), rest) => container(inner, rest),
        _ => None,
    }
}

/// Where a leaf's path enters a list: the list's path, the item's index, and what follows in
/// the item. `None` when the leaf is in no list.
pub fn innermost_item(
    document: &Document,
    path: &[usize],
) -> Option<(Vec<usize>, usize, Vec<usize>)> {
    let mut found = None;
    let mut blocks = document.blocks.as_slice();
    let mut at = 0;
    while at < path.len() {
        match blocks.get(path[at])? {
            Block::List { items, .. } if at + 1 < path.len() => {
                let item = path[at + 1];
                found = Some((path[..=at].to_vec(), item, path[at + 2..].to_vec()));
                blocks = &items.get(item)?.blocks;
                at += 2;
            }
            Block::Quote(inner) => {
                blocks = inner;
                at += 1;
            }
            _ => break,
        }
    }
    found
}

/// A position on a leaf: past a leaf's end, at its end; off every leaf, at the start of the
/// next one in reading order, or the end of the last.
pub fn clamp(document: &Document, position: &Position) -> Position {
    if let Some(found) = leaf(document, &position.path) {
        return Position {
            path: position.path.clone(),
            offset: position.offset.min(found.len()),
        };
    }
    let all = leaves(document);
    if let Some(next) = all.iter().find(|path| **path >= position.path) {
        return Position {
            path: next.clone(),
            offset: 0,
        };
    }
    all.last().map_or_else(Position::default, |path| Position {
        path: path.clone(),
        offset: leaf(document, path).map_or(0, |found| found.len()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read;

    /// A paragraph, a list with a nested one, a quote, a table and code, an image and a rule among
    /// them.
    const NOTE: &str = "ab\n\n- c\n  - d\n\n  e\n\n---\n\n> f\n>\n> - g\n\n![h](i)\n\n| j | k |\n| --- | --- |\n| l | m |\n\n```\nnop\n```";

    fn text(document: &Document, path: &[usize]) -> Option<String> {
        leaf(document, path).map(|found| match found {
            Leaf::Inlines(content) => crate::inlines::plain(content),
            Leaf::Code(text) => text.clone(),
        })
    }

    #[test]
    fn the_leaves_are_met_in_reading_order() {
        let document = read(NOTE);
        let met: Vec<String> = leaves(&document)
            .iter()
            .map(|path| text(&document, path).unwrap())
            .collect();

        assert_eq!(
            met,
            ["ab", "c", "d", "e", "f", "g", "j", "k", "l", "m", "nop"]
        );
    }

    #[test]
    fn a_path_that_ends_on_no_text_is_no_leaf() {
        let mut document = read(NOTE);
        for path in [
            &[][..],
            &[9],
            &[0, 0],
            &[1],
            &[1, 0],
            &[1, 0, 9],
            &[1, 9, 0],
            &[2],
            &[3],
            &[3, 9],
            &[4],
            &[5],
            &[5, 0],
            &[5, 9, 0],
            &[5, 0, 9],
            &[5, 0, 0, 0],
            &[6, 0],
        ] {
            assert!(leaf(&document, path).is_none(), "{path:?}");
            assert!(leaf_mut(&mut document, path).is_none(), "{path:?}");
        }
    }

    #[test]
    fn each_leaf_is_changed_by_its_path() {
        let mut document = read(NOTE);
        for path in leaves(&document) {
            match leaf_mut(&mut document, &path) {
                Some(LeafMut::Inlines(content)) => *content = vec![Inline::text("x")],
                Some(LeafMut::Code(code)) => "x".clone_into(code),
                None => panic!("{path:?}"),
            }
            assert_eq!(text(&document, &path).as_deref(), Some("x"), "{path:?}");
        }
    }

    #[test]
    fn a_leaf_s_length_counts_chars_and_breaks() {
        let document = read("é  \nb\n\n```\né\nb\n```");

        assert_eq!(
            [0, 1].map(|block| leaf(&document, &[block]).unwrap().len()),
            [3, 3]
        );
        assert!(!leaf(&document, &[0]).unwrap().is_empty());
        assert!(leaf(&read("-"), &[0, 0, 0]).unwrap().is_empty());
    }

    #[test]
    fn a_block_is_found_with_the_blocks_it_sits_among() {
        let mut document = read(NOTE);
        for (path, among) in [
            (&[2][..], 7),
            (&[1, 0, 2], 3),
            (&[1, 0, 1, 0, 0], 1),
            (&[3, 1], 2),
            (&[3, 1, 0, 0], 1),
        ] {
            let found = block(&document, path).cloned();
            let (blocks, index) = siblings_mut(&mut document, path).unwrap();
            assert_eq!(blocks.len(), among, "{path:?}");
            assert_eq!(blocks.get(index), found.as_ref(), "{path:?}");
        }
    }

    #[test]
    fn a_cell_and_what_is_past_the_end_are_no_block() {
        let mut document = read(NOTE);
        for path in [
            &[][..],
            &[7],
            &[0, 0],
            &[1, 0],
            &[1, 9, 0],
            &[1, 0, 3],
            &[3, 2],
            &[5, 0, 0],
            &[9, 0],
        ] {
            assert!(block(&document, path).is_none(), "{path:?}");
            assert!(siblings_mut(&mut document, path).is_none(), "{path:?}");
        }
    }

    #[test]
    fn a_leaf_s_item_is_that_of_the_innermost_list() {
        let document = read(NOTE);
        for (path, found) in [
            (&[1, 0, 0][..], Some((vec![1], 0, vec![0]))),
            (&[1, 0, 2], Some((vec![1], 0, vec![2]))),
            (&[1, 0, 1, 0, 0], Some((vec![1, 0, 1], 0, vec![0]))),
            (&[3, 1, 0, 0], Some((vec![3, 1], 0, vec![0]))),
            (&[3, 0], None),
            (&[0], None),
            (&[1], None),
            (&[1, 9, 0], None),
            (&[9], None),
            (&[], None),
        ] {
            assert_eq!(innermost_item(&document, path), found, "{path:?}");
        }
    }

    #[test]
    fn a_position_is_brought_back_on_a_text() {
        let document = read(NOTE);
        let clamped = |path: &[usize], offset| {
            let found = clamp(
                &document,
                &Position {
                    path: path.to_vec(),
                    offset,
                },
            );
            (found.path, found.offset)
        };

        assert_eq!(clamped(&[0], 1), (vec![0], 1));
        assert_eq!(clamped(&[0], 9), (vec![0], 2));
        assert_eq!(clamped(&[1], 9), (vec![1, 0, 0], 0));
        assert_eq!(clamped(&[2], 0), (vec![3, 0], 0));
        assert_eq!(clamped(&[3, 1, 0, 9], 0), (vec![5, 0, 0], 0));
        assert_eq!(clamped(&[], 4), (vec![0], 0));
        assert_eq!(clamped(&[9], 0), (vec![6], 3));
    }

    #[test]
    fn a_document_without_text_holds_no_position() {
        let alone = read("![a](b)");

        assert!(leaves(&alone).is_empty());
        assert_eq!(
            clamp(
                &alone,
                &Position {
                    path: vec![3],
                    offset: 1
                }
            ),
            Position::default()
        );
    }
}
