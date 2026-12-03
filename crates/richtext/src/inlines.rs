//! A leaf's marked runs, edited by `char` offset: a hard break counts one.

use std::ops::Range;

use crate::model::{Inline, Marks};

/// One mark, as a toggle names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Strike,
    Code,
    /// `None` takes the link off.
    Link(Option<String>),
}

pub fn len(content: &[Inline]) -> usize {
    content.iter().map(Inline::len).sum()
}

/// The text, a break written `\n`.
pub fn plain(content: &[Inline]) -> String {
    content
        .iter()
        .map(|inline| match inline {
            Inline::Text { text, .. } => text.as_str(),
            Inline::HardBreak => "\n",
        })
        .collect()
}

/// The runs before `at`, and from it.
pub fn split(content: &[Inline], at: usize) -> (Vec<Inline>, Vec<Inline>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut seen = 0;
    for inline in content {
        let length = inline.len();
        if seen + length <= at {
            left.push(inline.clone());
        } else if seen >= at {
            right.push(inline.clone());
        } else if let Inline::Text { text, marks } = inline {
            let byte = byte_of(text, at - seen);
            left.push(Inline::Text {
                text: text[..byte].to_owned(),
                marks: marks.clone(),
            });
            right.push(Inline::Text {
                text: text[byte..].to_owned(),
                marks: marks.clone(),
            });
        }
        seen += length;
    }
    (left, right)
}

fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(at, _)| at)
}

pub fn insert(content: &mut Vec<Inline>, at: usize, inline: Inline) {
    let (mut left, right) = split(content, at);
    left.push(inline);
    left.extend(right);
    *content = left;
    normalize(content);
}

pub fn delete(content: &mut Vec<Inline>, range: Range<usize>) {
    let (left, rest) = split(content, range.start);
    let (_, right) = split(&rest, range.end - range.start);
    *content = left;
    content.extend(right);
    normalize(content);
}

/// Runs of equal marks joined, empty ones dropped.
pub fn normalize(content: &mut Vec<Inline>) {
    let mut joined: Vec<Inline> = Vec::with_capacity(content.len());
    for inline in content.drain(..) {
        if inline.is_empty() {
            continue;
        }
        if let (
            Some(Inline::Text { text, marks }),
            Inline::Text {
                text: more,
                marks: worn,
            },
        ) = (joined.last_mut(), &inline)
            && marks == worn
        {
            text.push_str(more);
            continue;
        }
        joined.push(inline);
    }
    *content = joined;
}

/// What typing at `at` writes with: the marks of the `char` before it, a link only inside one.
pub fn marks_at(content: &[Inline], at: usize) -> Marks {
    let mut seen = 0;
    let mut before = None;
    let mut after = None;
    for inline in content {
        let length = inline.len();
        if let Inline::Text { marks, .. } = inline {
            if seen < at && at <= seen + length {
                before = Some(marks);
            }
            if seen <= at && at < seen + length && after.is_none() {
                after = Some(marks);
            }
        }
        seen += length;
    }
    let Some(marks) = before.or(after.filter(|_| at == 0)) else {
        return Marks::default();
    };
    let mut marks = marks.clone();
    if after.is_none_or(|after| after.link != marks.link) {
        marks.link = None;
    }
    marks
}

pub fn wears(marks: &Marks, mark: &Mark) -> bool {
    match mark {
        Mark::Bold => marks.bold,
        Mark::Italic => marks.italic,
        Mark::Strike => marks.strike,
        Mark::Code => marks.code,
        Mark::Link(href) => marks.link == *href,
    }
}

pub fn put(marks: &mut Marks, mark: &Mark, on: bool) {
    match mark {
        Mark::Bold => marks.bold = on,
        Mark::Italic => marks.italic = on,
        Mark::Strike => marks.strike = on,
        Mark::Code => marks.code = on,
        Mark::Link(href) => marks.link = if on { href.clone() } else { None },
    }
}

/// Whether every `char` of `range` wears the mark.
pub fn has(content: &[Inline], range: Range<usize>, mark: &Mark) -> bool {
    let (_, rest) = split(content, range.start);
    let (inside, _) = split(&rest, range.end - range.start);
    inside.iter().all(|inline| match inline {
        Inline::Text { marks, .. } => wears(marks, mark),
        Inline::HardBreak => true,
    })
}

pub fn set(content: &mut Vec<Inline>, range: Range<usize>, mark: &Mark, on: bool) {
    let (left, rest) = split(content, range.start);
    let (mut inside, right) = split(&rest, range.end - range.start);
    for inline in &mut inside {
        if let Inline::Text { marks, .. } = inline {
            put(marks, mark, on);
        }
    }
    *content = left;
    content.extend(inside);
    content.extend(right);
    normalize(content);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(text: &str) -> Inline {
        let marks = Marks {
            bold: true,
            ..Marks::default()
        };
        let text = text.to_owned();
        Inline::Text { text, marks }
    }

    fn linked(text: &str, href: &str) -> Inline {
        let marks = Marks {
            link: Some(href.to_owned()),
            ..Marks::default()
        };
        let text = text.to_owned();
        Inline::Text { text, marks }
    }

    #[test]
    fn a_break_counts_one_and_reads_as_a_line_end() {
        let content = [Inline::text("é"), Inline::HardBreak, bold("cd")];

        assert_eq!(len(&content), 4);
        assert_eq!(plain(&content), "é\ncd");
        assert!(Inline::text("").is_empty() && !Inline::HardBreak.is_empty());
    }

    #[test]
    fn runs_are_split_at_a_char_each_half_with_its_marks() {
        let content = [Inline::text("ab"), bold("cdé"), Inline::HardBreak];
        let whole = content.to_vec();

        for (at, left) in [
            (0, vec![]),
            (1, vec![Inline::text("a")]),
            (2, vec![Inline::text("ab")]),
            (4, vec![Inline::text("ab"), bold("cd")]),
            (5, vec![Inline::text("ab"), bold("cdé")]),
            (6, whole.clone()),
            (9, whole.clone()),
        ] {
            let (before, after) = split(&content, at);
            assert_eq!(before, left, "at {at}");
            let mut joined = [before, after].concat();
            normalize(&mut joined);
            assert_eq!(joined, whole, "at {at}");
        }
    }

    #[test]
    fn a_run_goes_in_at_a_char_and_joins_one_of_its_marks() {
        let mut content = vec![Inline::text("ab"), bold("c")];

        insert(&mut content, 1, Inline::text("é"));
        assert_eq!(content, [Inline::text("aéb"), bold("c")]);
        insert(&mut content, 3, bold("x"));
        assert_eq!(content, [Inline::text("aéb"), bold("xc")]);
        insert(&mut content, 1, Inline::HardBreak);
        assert_eq!(
            content,
            [
                Inline::text("a"),
                Inline::HardBreak,
                Inline::text("éb"),
                bold("xc")
            ]
        );
    }

    #[test]
    fn what_is_deleted_goes_and_the_runs_around_it_join() {
        for (range, left) in [
            (1..4, vec![Inline::text("a"), bold("é"), Inline::HardBreak]),
            (
                0..0,
                vec![Inline::text("ab"), bold("cdé"), Inline::HardBreak],
            ),
            (2..5, vec![Inline::text("ab"), Inline::HardBreak]),
            (5..6, vec![Inline::text("ab"), bold("cdé")]),
            (0..6, vec![]),
        ] {
            let mut content = vec![Inline::text("ab"), bold("cdé"), Inline::HardBreak];
            delete(&mut content, range.clone());
            assert_eq!(content, left, "{range:?}");
        }
        let mut content = vec![Inline::text("a"), bold("b"), Inline::text("c")];
        delete(&mut content, 1..2);
        assert_eq!(content, [Inline::text("ac")]);
    }

    #[test]
    fn runs_of_equal_marks_are_one_and_empty_ones_none() {
        let mut content = vec![
            Inline::text(""),
            bold("a"),
            bold("b"),
            Inline::text("c"),
            bold(""),
            Inline::text("d"),
            Inline::HardBreak,
            Inline::HardBreak,
        ];
        normalize(&mut content);

        assert_eq!(
            content,
            [
                bold("ab"),
                Inline::text("cd"),
                Inline::HardBreak,
                Inline::HardBreak
            ]
        );
    }

    #[test]
    fn typing_writes_with_the_marks_before_the_caret() {
        let content = [Inline::text("ab"), bold("cd"), Inline::text("e")];
        let typed_bold = |at| marks_at(&content, at).bold;

        assert_eq!(
            [0, 1, 2, 3, 4, 5].map(typed_bold),
            [false, false, false, true, true, false]
        );
        assert!(
            marks_at(&[bold("a")], 0).bold,
            "with nothing before, those after"
        );
        assert!(!marks_at(&[Inline::text("a"), Inline::HardBreak, bold("b")], 2).bold);
        assert_eq!(marks_at(&[], 0), Marks::default());
        assert_eq!(marks_at(&[bold("a")], 4), Marks::default());
    }

    /// Text typed at a link's end is after it.
    #[test]
    fn a_link_grows_from_inside_alone() {
        let content = [Inline::text("a"), linked("bc", "u"), linked("d", "v")];
        let link_at = |at| marks_at(&content, at).link;

        assert_eq!(
            [0, 1, 2, 3, 4].map(link_at),
            [None, None, Some("u".to_owned()), None, None]
        );
        assert_eq!(marks_at(&content[1..], 0).link, Some("u".to_owned()));
    }

    #[test]
    fn a_range_wears_a_mark_where_every_char_of_it_does() {
        let content = [Inline::text("a"), bold("b"), Inline::HardBreak, bold("c")];
        let has_bold = |range| has(&content, range, &Mark::Bold);

        assert!(has_bold(1..4), "a break wears any");
        assert!(has_bold(1..2) && has_bold(3..4) && has_bold(2..2));
        assert!(!has_bold(0..2) && !has_bold(0..4));
        assert!(!has(&content, 1..2, &Mark::Italic));
    }

    #[test]
    fn each_mark_is_put_over_a_range_and_taken_off_it() {
        let link = Mark::Link(Some("u".to_owned()));
        for mark in [Mark::Bold, Mark::Italic, Mark::Strike, Mark::Code, link] {
            let mut content = vec![Inline::text("abcd")];

            set(&mut content, 1..3, &mark, true);
            assert!(has(&content, 1..3, &mark), "{mark:?}");
            assert!(!has(&content, 0..2, &mark) && !has(&content, 2..4, &mark));
            assert_eq!(content.len(), 3);

            set(&mut content, 0..4, &mark, false);
            assert_eq!(content, [Inline::text("abcd")], "{mark:?}");
        }
    }

    #[test]
    fn a_link_is_worn_by_its_own_address_and_none_by_no_link() {
        let content = [linked("a", "u")];
        let to = |href: Option<&str>| Mark::Link(href.map(str::to_owned));

        assert!(has(&content, 0..1, &to(Some("u"))));
        assert!(!has(&content, 0..1, &to(Some("v"))) && !has(&content, 0..1, &to(None)));
        assert!(has(&[Inline::text("a")], 0..1, &to(None)));
    }

    #[test]
    fn a_mark_is_put_on_text_alone() {
        let mut content = vec![Inline::text("a"), Inline::HardBreak, Inline::text("b")];
        set(&mut content, 0..3, &Mark::Bold, true);

        assert_eq!(content, [bold("a"), Inline::HardBreak, bold("b")]);
    }

    /// The first run after the caret says whether it is inside the link.
    #[test]
    fn a_caret_between_two_runs_of_one_link_is_inside_it() {
        let mut second = linked("b", "u");
        if let Inline::Text { marks, .. } = &mut second {
            marks.bold = true;
        }

        let marks = marks_at(&[linked("a", "u"), second, Inline::text("c")], 1);
        assert_eq!((marks.link.as_deref(), marks.bold), (Some("u"), false));
    }
}
