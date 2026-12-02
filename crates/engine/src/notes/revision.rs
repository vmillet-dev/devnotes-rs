//! The body as it was before an edit.
//!
//! What the trash does for a deletion, for an edit: the version that worked stays recoverable.

use std::borrow::Cow;
use std::time::Duration;

use chrono::{DateTime, Utc};
use similar::{ChangeTag, DiffTag, TextDiff};

use super::kind::NoteKind;
use super::model::Note;
use crate::count::saturating_u32;

/// How many bodies are kept per note.
///
/// A count, not a time window: a body runs to tens of kilobytes, and a cap is the bound that
/// is predictable for storage.
pub const KEEP: usize = 20;

/// Whether the body a write replaces is worth keeping.
///
/// Never a checklist — its items live in `note_items`, a second table to snapshot — nor a
/// drawing, whose scene reads as no text to compare, and never an empty body: a new note's
/// body always arrives as an update over an empty row.
pub(crate) fn worth_keeping(before: &Note, after: &Note) -> bool {
    !matches!(before.kind, NoteKind::Checklist | NoteKind::Drawing)
        && after.content != before.content
        && !before.content.is_empty()
}

/// One kept body, as the panel lists it.
///
/// Metadata only: twenty bodies across the bridge to draw twenty dates would be the whole
/// history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    pub id: String,
    pub taken_at: DateTime<Utc>,
    /// So a row can say how much a version held without carrying it.
    pub characters: u32,
}

pub(crate) fn describe(id: String, taken_at: DateTime<Utc>, content: &str) -> Revision {
    Revision {
        id,
        taken_at,
        characters: saturating_u32(content.chars().count()),
    }
}

/// One line of a kept body, compared with the text restoring it would replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    /// In both: restoring leaves it where it is.
    Kept { text: String },
    /// Only in the kept body: restoring brings it back.
    Restored { text: String },
    /// Only in the current text: restoring takes it away.
    Dropped { text: String },
    /// Unchanged lines too far from any change to be worth reading.
    Skipped { count: u32 },
}

/// Lines shown either side of a change, as a patch shows them.
const CONTEXT: usize = 3;

/// A cap on time rather than size: past it `similar` approximates instead of holding the panel.
const DIFF_TIMEOUT: Duration = Duration::from_millis(300);

/// What restoring `version` over `current` would change, line by line. Empty when the two
/// are the same text.
#[must_use]
pub fn diff(current: &str, version: &str) -> Vec<DiffLine> {
    let (current, version) = (terminated(current), terminated(version));
    let diff = TextDiff::configure()
        .timeout(DIFF_TIMEOUT)
        .diff_lines(current.as_ref(), version.as_ref());
    if diff.ops().iter().all(|op| op.tag() == DiffTag::Equal) {
        return Vec::new();
    }

    let total = diff.ops().last().map_or(0, |op| op.old_range().end);
    let mut lines = Vec::new();
    let mut shown = 0;

    for group in diff.grouped_ops(CONTEXT) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        skip(&mut lines, first.old_range().start - shown);

        for op in &group {
            for change in diff.iter_changes(op) {
                let text = change.value().trim_end_matches(['\n', '\r']).to_string();
                lines.push(match change.tag() {
                    ChangeTag::Equal => DiffLine::Kept { text },
                    ChangeTag::Insert => DiffLine::Restored { text },
                    ChangeTag::Delete => DiffLine::Dropped { text },
                });
            }
        }
        shown = last.old_range().end;
    }
    skip(&mut lines, total - shown);

    lines
}

fn skip(lines: &mut Vec<DiffLine>, count: usize) {
    if count > 0 {
        lines.push(DiffLine::Skipped {
            count: saturating_u32(count),
        });
    }
}

/// `text` ending with a newline: a last line without one is otherwise another line.
fn terminated(text: &str) -> Cow<'_, str> {
    if text.is_empty() || text.ends_with('\n') {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(format!("{text}\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(text: &str) -> DiffLine {
        DiffLine::Kept { text: text.into() }
    }

    fn numbered(lines: std::ops::RangeInclusive<u32>) -> String {
        lines.map(|n| n.to_string()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn the_same_text_has_nothing_to_show() {
        assert!(diff("a\nb", "a\nb").is_empty());
        assert!(diff("", "").is_empty());
    }

    #[test]
    fn a_changed_line_is_dropped_then_restored_between_three_lines_of_context() {
        let current = numbered(1..=10);
        let version = current.replace('5', "five");

        assert_eq!(
            diff(&current, &version),
            [
                DiffLine::Skipped { count: 1 },
                kept("2"),
                kept("3"),
                kept("4"),
                DiffLine::Dropped { text: "5".into() },
                DiffLine::Restored {
                    text: "five".into()
                },
                kept("6"),
                kept("7"),
                kept("8"),
                DiffLine::Skipped { count: 2 },
            ]
        );
    }

    #[test]
    fn a_line_only_the_kept_body_has_is_restored_and_one_only_the_current_has_dropped() {
        assert_eq!(
            diff("a\n", "a\nb\n"),
            [kept("a"), DiffLine::Restored { text: "b".into() }]
        );
        assert_eq!(
            diff("a\nb\n", "a\n"),
            [kept("a"), DiffLine::Dropped { text: "b".into() }]
        );
    }

    #[test]
    fn two_changes_far_apart_are_two_groups_with_the_run_between_folded() {
        let current = numbered(1..=20);
        let version = current
            .replace("\n2\n", "\ntwo\n")
            .replace("19", "nineteen");

        let lines = diff(&current, &version);

        assert!(lines.contains(&DiffLine::Skipped { count: 10 }));
        assert_eq!(
            lines
                .iter()
                .filter(|line| matches!(line, DiffLine::Restored { .. }))
                .count(),
            2
        );
    }

    /// A body typed in the editor seldom ends with a newline.
    #[test]
    fn a_line_both_texts_hold_shows_once_whichever_ends_without_a_newline() {
        assert_eq!(
            diff("a", "a\nb"),
            [kept("a"), DiffLine::Restored { text: "b".into() }]
        );
        assert_eq!(
            diff("a\nb", "a"),
            [kept("a"), DiffLine::Dropped { text: "b".into() }]
        );
        assert!(diff("a\nb\n", "a\nb").is_empty());
    }

    #[test]
    fn a_line_s_ending_is_not_part_of_its_text() {
        assert_eq!(
            diff("a\r\n", "b\r\n"),
            [
                DiffLine::Dropped { text: "a".into() },
                DiffLine::Restored { text: "b".into() }
            ]
        );
    }

    #[test]
    fn a_kept_body_is_described_by_its_size_in_characters() {
        let taken_at = DateTime::<Utc>::UNIX_EPOCH;

        assert_eq!(
            describe("r".into(), taken_at, "héllo"),
            Revision {
                id: "r".into(),
                taken_at,
                characters: 5
            }
        );
    }
}
