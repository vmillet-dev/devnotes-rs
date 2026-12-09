//! A Note's outline: its headings at the top of the document, each the head of a section that
//! runs to the next heading of its level or a higher one. A section moves past its neighbours of
//! the same level with all it holds, never out of the section above it.

use crate::inlines;
use crate::model::{Block, Document};

/// A heading of the outline: the block it is, its level and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub block: usize,
    pub level: u8,
    pub text: String,
}

/// The headings at the top of the document, in its order: one in a quote or a list heads no
/// section.
pub fn headings(document: &Document) -> Vec<Heading> {
    let blocks = document.blocks.iter().enumerate();
    blocks
        .filter_map(|(block, it)| match it {
            Block::Heading { level, content } => {
                Some(Heading { block, level: *level, text: inlines::plain(content) })
            }
            _ => None,
        })
        .collect()
}

fn level_of(document: &Document, block: usize) -> Option<u8> {
    match document.blocks.get(block)? {
        Block::Heading { level, .. } => Some(*level),
        _ => None,
    }
}

/// Where the section headed at `block` ends: the next heading of its level or above.
fn end_of(document: &Document, block: usize, level: u8) -> usize {
    let after = block + 1..document.blocks.len();
    after
        .into_iter()
        .find(|at| level_of(document, *at).is_some_and(|other| other <= level))
        .unwrap_or(document.blocks.len())
}

/// The section headed at `block` past its neighbour of the same level, up or down: where its
/// heading is now. `None` when no such neighbour is there under the same heading.
pub fn move_section(document: &mut Document, block: usize, up: bool) -> Option<usize> {
    let level = level_of(document, block)?;
    let end = end_of(document, block, level);
    if up {
        let above = (0..block)
            .rev()
            .find(|at| level_of(document, *at).is_some_and(|other| other <= level))?;
        (level_of(document, above) == Some(level)).then_some(())?;
        document.blocks[above..end].rotate_left(block - above);
        Some(above)
    } else {
        (level_of(document, end) == Some(level)).then_some(())?;
        let past = end_of(document, end, level);
        document.blocks[block..past].rotate_left(end - block);
        Some(block + past - end)
    }
}

/// How many neighbours the heading at `from` of the outline goes past to take the place of the
/// one at `to`, negative up: `to` is one of its level under the same heading, or nothing moves.
pub fn steps_to(headings: &[Heading], from: usize, to: usize) -> isize {
    let level = headings.get(from).map(|heading| heading.level);
    if to == from || level.is_none() || headings.get(to).map(|heading| heading.level) != level {
        return 0;
    }
    let level = level.unwrap_or_default();
    let between = &headings[from.min(to) + 1..from.max(to)];
    if between.iter().any(|heading| heading.level < level) {
        return 0;
    }
    let passed = between.iter().filter(|heading| heading.level == level).count() + 1;
    let passed = isize::try_from(passed).unwrap_or(0);
    if to < from { -passed } else { passed }
}

/// The last heading of the section headed at `at` of the outline: what a section moved down
/// past it lands under.
pub fn last_of_section(headings: &[Heading], at: usize) -> usize {
    let Some(level) = headings.get(at).map(|heading| heading.level) else {
        return at;
    };
    let mut after = headings.iter().enumerate().skip(at + 1);
    after
        .find(|(_, heading)| heading.level <= level)
        .map_or(headings.len(), |(next, _)| next)
        - 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{History, Position, Selection, read, write};

    const NOTE: &str = "Intro\n\n## Build\n\ncargo build\n\n### Cache\n\nsccache\n\n## Tests\n\ncargo test\n\n## Release\n\ntag it";

    fn titles(document: &Document) -> Vec<String> {
        headings(document).into_iter().map(|heading| heading.text).collect()
    }

    #[test]
    fn the_headings_are_those_at_the_top_with_their_level_and_block() {
        let document = read("# Plan\n\n> # cited\n\n- ## listed\n\n## Build");

        assert_eq!(
            headings(&document),
            [
                Heading { block: 0, level: 1, text: "Plan".to_owned() },
                Heading { block: 3, level: 2, text: "Build".to_owned() },
            ]
        );
    }

    #[test]
    fn a_section_moves_up_with_what_it_holds_and_is_undone_in_one_step() {
        let mut document = read(NOTE);
        let mut history = History::default();
        let caret = Selection::caret(Position { path: vec![5], offset: 0 });
        history.record(&document, &caret);

        assert_eq!(move_section(&mut document, 5, true), Some(1));
        assert_eq!(
            write(&document),
            "Intro\n\n## Tests\n\ncargo test\n\n## Build\n\ncargo build\n\n### Cache\n\nsccache\n\n## Release\n\ntag it"
        );
        let (undone, _) = history.undo((&document, &caret)).unwrap();
        assert_eq!(write(&undone), NOTE);
    }

    #[test]
    fn a_section_moves_down_past_its_neighbour_and_its_sub_sections_go_with_it() {
        let mut document = read(NOTE);

        assert_eq!(move_section(&mut document, 1, false), Some(3));
        assert_eq!(titles(&document), ["Tests", "Build", "Cache", "Release"]);
        assert_eq!(write(&read(&write(&document))), write(&document));
    }

    #[test]
    fn the_first_and_the_last_stay_and_a_nested_one_never_leaves_its_section() {
        let mut document = read(NOTE);

        assert_eq!(move_section(&mut document, 1, true), None, "the first, under the intro");
        assert_eq!(move_section(&mut document, 7, false), None, "the last");
        assert_eq!(move_section(&mut document, 3, true), None, "Cache stays under Build");
        assert_eq!(move_section(&mut document, 3, false), None);
        assert_eq!(move_section(&mut document, 0, true), None, "no heading");
        assert_eq!(write(&document), NOTE);
    }

    #[test]
    fn a_drop_on_a_heading_of_its_level_counts_the_neighbours_up_to_it() {
        let outline = headings(&read(NOTE));

        assert_eq!(steps_to(&outline, 0, 3), 2, "Build onto Release");
        assert_eq!(steps_to(&outline, 3, 0), -2, "Release onto Build");
        assert_eq!(steps_to(&outline, 2, 3), 1);
        assert_eq!(steps_to(&outline, 0, 1), 0, "onto its own sub-section");
        assert_eq!(steps_to(&outline, 3, 1), 0, "onto a heading of another level");
        assert_eq!(steps_to(&outline, 1, 3), 0, "Cache never leaves Build");
        assert_eq!(steps_to(&outline, 9, 0), 0);
        let across = headings(&read("# A\n\n## a1\n\n# B\n\n## b1"));
        assert_eq!(steps_to(&across, 1, 3), 0, "never out of the heading above");
    }

    #[test]
    fn a_section_ends_on_its_last_sub_section() {
        let outline = headings(&read(NOTE));

        assert_eq!(last_of_section(&outline, 0), 1, "Build holds Cache");
        assert_eq!(last_of_section(&outline, 2), 2);
        assert_eq!(last_of_section(&outline, 3), 3, "the last");
    }
}
