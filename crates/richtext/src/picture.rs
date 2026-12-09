//! The images a Note shows of the application's own, by id: a drawing, `<slug>:drawing/<id>`, or
//! an image attached to the note, `<slug>:attachment/<id>`; and the part of the text's width one
//! takes, `?w=50`. Without one it is at its own size.

use crate::edit;
use crate::model::{Block, Document, Position, Selection};
use crate::tree;

/// How a Note names a drawing.
pub const DRAWING_SOURCE: &str = concat!(brand::slug!(), ":drawing/");
/// How a Note names an image attached to it.
pub const ATTACHMENT_SOURCE: &str = concat!(brand::slug!(), ":attachment/");

/// What an image of the application's own is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Drawing,
    Attachment,
}

/// The narrowest and the widest a drawing is, in percent of the text's width.
pub const NARROWEST: u8 = 10;
pub const WIDEST: u8 = 100;

/// The widths a drag stops on, and how near it has to be.
pub const STOPS: [u8; 4] = [25, 50, 75, 100];
const NEAR: f32 = 3.0;

/// The application's own image a source names, and its id, whatever its query says.
pub fn source(src: &str) -> Option<(Source, &str)> {
    let (source, id) = match src.strip_prefix(DRAWING_SOURCE) {
        Some(id) => (Source::Drawing, id),
        None => (Source::Attachment, src.strip_prefix(ATTACHMENT_SOURCE)?),
    };
    Some((source, id.split_once('?').map_or(id, |(id, _)| id)))
}

/// An image attached to the note, at its own size and with no words yet.
pub fn attached(id: &str) -> Block {
    Block::Image { alt: String::new(), src: format!("{ATTACHMENT_SOURCE}{id}"), width: None }
}

/// Where the image of `src` is, written as it was.
pub fn find(document: &Document, src: &str) -> Option<Vec<usize>> {
    let units = edit::units(document).into_iter().filter(|(_, leaf)| !leaf);
    units
        .map(|(unit, _)| unit)
        .find(|unit| matches!(tree::block(document, unit), Some(Block::Image { src: written, .. }) if written == src))
}

/// What an image says in words: what a card, a search and a screen reader read of it.
pub fn alt<'a>(document: &'a Document, path: &[usize]) -> Option<&'a str> {
    match tree::block(document, path)? {
        Block::Image { alt, .. } => Some(alt),
        _ => None,
    }
}

/// Whether the image says something else now.
pub fn set_alt(document: &mut Document, path: &[usize], to: &str) -> bool {
    let Some((blocks, index)) = tree::siblings_mut(document, path) else {
        return false;
    };
    match &mut blocks[index] {
        Block::Image { alt, .. } if alt != to => {
            to.clone_into(alt);
            true
        }
        _ => false,
    }
}

/// The attachments the Note's images show, in the text's order.
pub fn attachments(document: &Document) -> Vec<String> {
    let images = edit::units(document).into_iter().filter(|(_, leaf)| !leaf);
    let sources = images.filter_map(|(unit, _)| match tree::block(document, &unit)? {
        Block::Image { src, .. } => Some(src.as_str()),
        _ => None,
    });
    sources
        .filter_map(|src| match source(src)? {
            (Source::Attachment, id) => Some(id.to_owned()),
            (Source::Drawing, _) => None,
        })
        .collect()
}

/// A source as written: the image's own, and its width. Any other query is left in it.
pub(crate) fn read(src: String) -> (String, Option<u8>) {
    let width = source(&src).and_then(|_| {
        let (_, written) = src.split_once("?w=")?;
        let width: u8 = written.parse().ok()?;
        (NARROWEST..=WIDEST).contains(&width).then_some(width)
    });
    match (width, src.split_once('?')) {
        (Some(width), Some((source, _))) => (source.to_owned(), Some(width)),
        _ => (src, None),
    }
}

pub(crate) fn written(src: &str, width: Option<u8>) -> String {
    match width {
        Some(width) => format!("{src}?w={width}"),
        None => src.to_owned(),
    }
}

/// The width a drag to `percent` gives.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped between the narrowest and the widest"
)]
pub fn width_near(percent: f32) -> u8 {
    let stop = STOPS.into_iter().find(|stop| (f32::from(*stop) - percent).abs() <= NEAR);
    let within = percent.clamp(f32::from(NARROWEST), f32::from(WIDEST));
    stop.unwrap_or_else(|| within.round() as u8)
}

/// A step wider or narrower, on a multiple of the step.
pub fn width_beside(width: u8, wider: bool) -> u8 {
    const STEP: u8 = 5;
    let stepped =
        if wider { (width / STEP + 1) * STEP } else { width.div_ceil(STEP).saturating_sub(1) * STEP };
    stepped.clamp(NARROWEST, WIDEST)
}

pub fn width(document: &Document, path: &[usize]) -> Option<u8> {
    match tree::block(document, path)? {
        Block::Image { width, .. } => *width,
        _ => None,
    }
}

/// Only an image of the application's own has a width; whether it has another one now.
pub fn set_width(document: &mut Document, path: &[usize], to: Option<u8>) -> bool {
    let Some((blocks, index)) = tree::siblings_mut(document, path) else {
        return false;
    };
    match &mut blocks[index] {
        Block::Image { src, width, .. } if source(src).is_some() && *width != to => {
            *width = to;
            true
        }
        _ => false,
    }
}

/// What the caret meets past one end of a leaf or of an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beside {
    Image(Vec<usize>),
    /// Its start, or its end when it is met going back.
    Leaf(Position),
}

/// A rule is stepped over.
pub fn beside(document: &Document, path: &[usize], forward: bool) -> Option<Beside> {
    let units = edit::units(document);
    let here = units.iter().position(|(unit, _)| unit == path)?;
    let mut back = units[..here].iter().rev();
    let mut ahead = units[here + 1..].iter();
    std::iter::from_fn(|| if forward { ahead.next() } else { back.next() }).find_map(|(unit, leaf)| {
        if *leaf {
            let length = tree::leaf(document, unit).map_or(0, |leaf| leaf.len());
            return Some(Beside::Leaf(Position {
                path: unit.clone(),
                offset: if forward { 0 } else { length },
            }));
        }
        let image = matches!(tree::block(document, unit), Some(Block::Image { .. }));
        image.then(|| Beside::Image(unit.clone()))
    })
}

/// The image gone, the caret in the text before it, or in what is left.
pub fn remove(document: &mut Document, path: &[usize]) -> Selection {
    let before = match beside(document, path, false) {
        Some(Beside::Leaf(position)) => position,
        _ => Position { path: path.to_vec(), offset: 0 },
    };
    if let Some((blocks, index)) = tree::siblings_mut(document, path) {
        blocks.remove(index);
    }
    edit::prune(&mut document.blocks);
    Selection::caret(tree::clamp(document, &before))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read as read_note, write};

    fn sized() -> String {
        format!("avant\n\n![schéma]({DRAWING_SOURCE}a1?w=50)\n\naprès")
    }

    #[test]
    fn the_width_is_read_and_written_back() {
        let document = read_note(&sized());

        assert_eq!(width(&document, &[1]), Some(50));
        assert!(matches!(
            &document.blocks[1],
            Block::Image { src, .. } if *src == format!("{DRAWING_SOURCE}a1")
        ));
        assert_eq!(write(&document), sized());
    }

    #[test]
    fn every_width_from_the_narrowest_to_the_widest_is_read() {
        for (written, width_read) in [(9, None), (10, Some(10)), (100, Some(100)), (101, None)] {
            let document = read_note(&format!("![a]({DRAWING_SOURCE}a1?w={written})"));
            assert_eq!(width(&document, &[0]), width_read, "{written}");
        }
    }

    #[test]
    fn a_drawing_takes_a_width_and_gives_it_back() {
        let mut document = read_note(&sized());

        assert!(set_width(&mut document, &[1], Some(75)));
        assert!(!set_width(&mut document, &[1], Some(75)), "as it was");
        assert!(write(&document).contains(&format!("{DRAWING_SOURCE}a1?w=75)")));
        assert!(set_width(&mut document, &[1], None));
        assert!(write(&document).contains(&format!("{DRAWING_SOURCE}a1)")));
    }

    #[test]
    fn what_is_no_drawing_takes_no_width() {
        let mut document = read_note("text\n\n![a](https://a.fr/a.png?w=50)");

        for path in [&[0][..], &[1], &[7], &[]] {
            assert!(!set_width(&mut document, path, Some(50)), "{path:?}");
            assert_eq!(width(&document, path), None, "{path:?}");
        }
        assert!(write(&document).contains("(https://a.fr/a.png?w=50)"));
    }

    #[test]
    fn what_is_not_a_width_is_left_as_written() {
        for query in ["w=5", "w=101", "w=large", "x=50", "w=50&x=1", "w="] {
            let written = format!("![a]({DRAWING_SOURCE}a1?{query})");
            let document = read_note(&written);
            assert_eq!(width(&document, &[0]), None, "{query}");
            assert_eq!(write(&document), written);
        }
    }

    #[test]
    fn an_image_of_the_application_s_own_is_found_whatever_its_query() {
        for (src, found) in [
            (format!("{DRAWING_SOURCE}a1"), Some((Source::Drawing, "a1"))),
            (format!("{DRAWING_SOURCE}a1?w=large"), Some((Source::Drawing, "a1"))),
            (format!("{DRAWING_SOURCE}a1?x=1?w=2"), Some((Source::Drawing, "a1"))),
            (format!("{ATTACHMENT_SOURCE}b2?w=50"), Some((Source::Attachment, "b2"))),
            ("https://a.fr/a.png".to_owned(), None),
            (String::new(), None),
        ] {
            assert_eq!(source(&src), found, "{src}");
        }
    }

    #[test]
    fn an_attached_image_keeps_its_width_as_a_drawing_does() {
        let written = format!("![capture]({ATTACHMENT_SOURCE}b2?w=75)");
        let mut document = read_note(&written);

        assert_eq!(width(&document, &[0]), Some(75));
        assert_eq!(write(&document), written);
        assert!(set_width(&mut document, &[0], Some(25)));
        assert_eq!(write(&document), format!("![capture]({ATTACHMENT_SOURCE}b2?w=25)"));
    }

    #[test]
    fn the_attachments_shown_are_listed_in_the_text_s_order_wherever_they_are() {
        let document = read_note(&format!(
            "![a]({ATTACHMENT_SOURCE}one?w=50)\n\n> ![b]({ATTACHMENT_SOURCE}two)\n\n\
             - ![c]({DRAWING_SOURCE}three)\n\n![d](https://a.fr/four.png)\n\n[e]({ATTACHMENT_SOURCE}five)"
        ));

        assert_eq!(attachments(&document), ["one", "two"]);
    }

    #[test]
    fn an_attached_image_inserted_is_one_step_and_round_trips_with_its_words() {
        let mut document = read_note("avant\n\nla_suite {{host}}");
        let mut history = crate::History::default();
        let start = Selection::caret(Position { path: vec![0], offset: 5 });
        history.record(&document, &start);
        let pasted = Document { blocks: vec![attached("9b1c")] };
        let selection = edit::insert_document(&mut document, &start, pasted);
        let image = find(&document, &format!("{ATTACHMENT_SOURCE}9b1c")).unwrap();

        assert!(set_alt(&mut document, &image, "le plan_v2 {{host}}"));
        assert!(!set_alt(&mut document, &image, "le plan_v2 {{host}}"), "as it was");
        assert_eq!(alt(&document, &image), Some("le plan_v2 {{host}}"));
        let written = write(&document);
        assert_eq!(
            written,
            format!("avant\n\n![le plan_v2 {{{{host}}}}]({ATTACHMENT_SOURCE}9b1c)\n\nla_suite {{{{host}}}}")
        );
        assert_eq!(write(&read_note(&written)), written);
        let (undone, _) = history.undo((&document, &selection)).unwrap();
        assert_eq!(write(&undone), "avant\n\nla_suite {{host}}");
    }

    #[test]
    fn a_drag_stops_near_the_quarters() {
        for (percent, stopped) in [
            (22.0, 25),
            (21.9, 22),
            (28.0, 25),
            (28.1, 28),
            (51.4, 50),
            (72.0, 75),
            (61.4, 61),
            (61.5, 62),
            (98.0, 100),
            (140.0, 100),
            (2.0, 10),
        ] {
            assert_eq!(width_near(percent), stopped, "{percent}");
        }
    }

    #[test]
    fn a_step_goes_to_the_next_multiple_of_five() {
        for (width, narrower, wider) in
            [(50, 45, 55), (52, 50, 55), (49, 45, 50), (100, 95, 100), (10, 10, 15), (12, 10, 15)]
        {
            assert_eq!((width_beside(width, false), width_beside(width, true)), (narrower, wider), "{width}");
        }
    }

    fn leaf(path: &[usize], offset: usize) -> Beside {
        let path = path.to_vec();
        Beside::Leaf(Position { path, offset })
    }

    #[test]
    fn the_caret_meets_the_image_then_the_text_past_it() {
        let document = read_note(&sized());

        assert_eq!(beside(&document, &[0], true), Some(Beside::Image(vec![1])));
        assert_eq!(beside(&document, &[2], false), Some(Beside::Image(vec![1])));
        assert_eq!(beside(&document, &[1], true), Some(leaf(&[2], 0)));
        assert_eq!(beside(&document, &[1], false), Some(leaf(&[0], 5)));
    }

    #[test]
    fn past_the_ends_there_is_nothing_to_meet() {
        let document = read_note(&sized());

        assert_eq!(beside(&document, &[0], false), None);
        assert_eq!(beside(&document, &[2], true), None);
        assert_eq!(beside(&document, &[9], true), None);
    }

    #[test]
    fn a_rule_is_stepped_over_and_an_item_gone_into() {
        let ruled = read_note("ab\n\n---\n\n---\n\n- c");
        assert_eq!(beside(&ruled, &[0], true), Some(leaf(&[3, 0, 0], 0)));
        assert_eq!(beside(&ruled, &[3, 0, 0], false), Some(leaf(&[0], 2)));
    }

    #[test]
    fn an_image_removed_leaves_the_caret_in_the_text_before_it() {
        let mut document = read_note(&sized());
        let selection = remove(&mut document, &[1]);

        assert_eq!(write(&document), "avant\n\naprès");
        assert_eq!(selection, Selection::caret(Position { path: vec![0], offset: 5 }));
    }

    #[test]
    fn an_image_removed_first_leaves_the_caret_in_the_text_after_it() {
        for markdown in ["![a](b)\n\naprès", "> ![a](b)\n\naprès", "![a](b)\n\n![c](d)\n\naprès"] {
            let mut document = read_note(markdown);
            let path = if markdown.starts_with('>') { vec![0, 0] } else { vec![0] };
            let selection = remove(&mut document, &path);
            assert_eq!(
                tree::leaf(&document, &selection.head.path).map(|leaf| leaf.len()),
                Some(5),
                "{markdown}"
            );
        }
    }

    #[test]
    fn an_image_removed_alone_leaves_a_paragraph_to_type_in() {
        let mut document = read_note(&format!("![a]({DRAWING_SOURCE}a1)"));
        remove(&mut document, &[0]);

        assert_eq!(document.blocks, [Block::Paragraph(Vec::new())]);
    }
}
