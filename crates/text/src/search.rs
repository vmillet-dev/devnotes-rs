//! What the search bar looks for (the reference's `SearchSpec` over `@codemirror/search`): a
//! text or a regular expression, matching case or not, whole words or not. Matches are `char`
//! ranges.

use std::ops::Range;

use regex::{Captures, Regex, RegexBuilder};

/// Past this many, the count stops: typing in the field stays smooth on a 2 MB snippet.
pub const COUNT_CAP: usize = 1000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub search: String,
    pub replace: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regexp: bool,
}

/// How many matches, and which one the selection is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Count {
    pub total: usize,
    /// One-based; `None` while the selection is on none of them.
    pub current: Option<usize>,
    pub capped: bool,
}

impl Query {
    /// `None` for nothing to look for, or a pattern that does not read.
    fn matcher(&self) -> Option<Regex> {
        if self.search.is_empty() {
            return None;
        }
        let pattern = if self.regexp {
            self.search.clone()
        } else {
            regex::escape(&self.search)
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .multi_line(true)
            .build()
            .ok()
    }

    /// Whether the pattern reads; an empty search is valid and finds nothing.
    pub fn is_valid(&self) -> bool {
        self.search.is_empty() || self.matcher().is_some()
    }

    /// What replaces `found`: in a regular expression, `$&` is the match, `$1` its first group
    /// whatever follows it, `$$` a dollar, as in the reference; a text replaces as it is written.
    pub fn replacement(&self, found: &str) -> String {
        if !self.regexp {
            return self.replace.clone();
        }
        let Some(matcher) = self.matcher() else {
            return self.replace.clone();
        };
        let Some(captures) = matcher.captures(found) else {
            return self.replace.clone();
        };
        expanded(&self.replace, &captures)
    }
}

/// ⚠️ Not the crate's own expansion, which reads `$1px` as a group named `1px`: nothing.
fn expanded(template: &str, captures: &Captures<'_>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        // The longest number that is a group: `$12` with two groups is the first, then `2`.
        let group = (1..=digits).rev().find_map(|length| {
            let number: usize = after[..length].parse().ok()?;
            (1..captures.len())
                .contains(&number)
                .then_some((number, length))
        });
        let taken = if let Some((number, length)) = group {
            out.push_str(captures.get(number).map_or("", |found| found.as_str()));
            length
        } else if after.starts_with('&') {
            out.push_str(&captures[0]);
            1
        } else {
            out.push('$');
            usize::from(after.starts_with('$'))
        };
        rest = &after[taken..];
    }
    out + rest
}

/// Every match of `query` in `text`, up to `cap`.
pub fn find(text: &str, query: &Query, cap: usize) -> Vec<Range<usize>> {
    let Some(matcher) = query.matcher() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    // Byte offsets walked once into char offsets, in order.
    let (mut byte, mut chars) = (0, 0);
    let mut to_char = |at: usize| {
        chars += text[byte..at].chars().count();
        byte = at;
        chars
    };
    for hit in matcher.find_iter(text) {
        if hit.is_empty() {
            continue;
        }
        if query.whole_word && !whole_word(text, hit.start(), hit.end()) {
            continue;
        }
        let start = to_char(hit.start());
        let end = to_char(hit.end());
        found.push(start..end);
        if found.len() >= cap {
            break;
        }
    }
    found
}

fn whole_word(text: &str, start: usize, end: usize) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let before = text[..start].chars().next_back().is_none_or(|c| !word(c));
    let after = text[end..].chars().next().is_none_or(|c| !word(c));
    before && after
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(search: &str) -> Query {
        Query {
            search: search.into(),
            ..Query::default()
        }
    }

    fn pattern(search: &str) -> Query {
        Query {
            regexp: true,
            ..query(search)
        }
    }

    fn found(text: &str, query: &Query) -> Vec<Range<usize>> {
        find(text, query, COUNT_CAP)
    }

    #[test]
    fn a_text_is_found_ignoring_case_unless_asked() {
        let exact = Query {
            case_sensitive: true,
            ..query("été")
        };

        assert_eq!(found("Été été", &query("été")), [0..3, 4..7]);
        assert_eq!(found("Été été", &exact), vec![4..7]);
    }

    /// An underscore and an accented letter are of a word.
    #[test]
    fn whole_words_skip_a_match_inside_a_word() {
        let whole = Query {
            whole_word: true,
            ..query("id")
        };

        assert_eq!(found("id user_id idx éid (id)", &whole), [0..2, 20..22]);
    }

    #[test]
    fn a_regular_expression_reads_its_metacharacters_and_a_text_does_not() {
        assert_eq!(found("a 12 b 345", &pattern(r"\d+")), [2..4, 7..10]);
        assert_eq!(found("a.b axb", &query("a.b")), vec![0..3]);
    }

    /// A line each, as an editor reads them.
    #[test]
    fn a_regular_expression_s_anchors_are_the_line_s() {
        assert_eq!(found("ab\nab", &pattern("^a")), [0..1, 3..4]);
        assert_eq!(found("ab\nab", &pattern("b$")), [1..2, 4..5]);
    }

    #[test]
    fn a_match_of_nothing_is_none() {
        assert!(found("ab", &pattern("x*")).is_empty());
        assert_eq!(found("xab", &pattern("x*")), vec![0..1]);
    }

    #[test]
    fn nothing_is_found_of_an_empty_search_or_a_pattern_that_does_not_read() {
        assert!(found("ab", &query("")).is_empty());
        assert!(found("a(b", &pattern("(")).is_empty());
        assert!(query("").is_valid() && query("(").is_valid() && pattern("a").is_valid());
        assert!(!pattern("(").is_valid());
    }

    #[test]
    fn ranges_are_characters_not_bytes() {
        assert_eq!(found("éé x🦀 x", &query("x")), [3..4, 6..7]);
    }

    #[test]
    fn as_many_matches_as_asked_are_found() {
        assert_eq!(find("aaaa", &query("a"), 2), [0..1, 1..2]);
        assert_eq!(find("aa", &query("a"), 2).len(), 2);
    }

    fn replaced(search: &str, replace: &str, found: &str) -> String {
        Query {
            replace: replace.into(),
            ..pattern(search)
        }
        .replacement(found)
    }

    /// `$1px` was read as a group named `1px`, and replaced by nothing (#1776).
    #[test]
    fn a_replacement_names_the_match_and_its_groups() {
        for (template, expected) in [
            ("$2=$1 ($&)", "5432=port (port:5432)"),
            ("$1px", "portpx"),
            ("$1_$2", "port_5432"),
            ("$12", "port2"),
            ("$01", "port"),
            ("$3 $0", "$3 $0"),
            ("$$1 $total $", "$1 $total $"),
            ("é$2é", "é5432é"),
            ("", ""),
        ] {
            assert_eq!(
                replaced(r"(\w+):(\w+)", template, "port:5432"),
                expected,
                "{template}"
            );
        }
    }

    #[test]
    fn a_group_that_took_no_part_is_empty() {
        assert_eq!(replaced("a(b)?", "[$1]", "a"), "[]");
    }

    #[test]
    fn a_replacement_is_as_written_where_no_group_can_be_read() {
        assert_eq!(query_replacing("a", "$1$&").replacement("a"), "$1$&");
        assert_eq!(replaced("(", "$1", "a"), "$1");
        assert_eq!(replaced("(b)", "$1", "a"), "$1");
    }

    fn query_replacing(search: &str, replace: &str) -> Query {
        Query {
            replace: replace.into(),
            ..query(search)
        }
    }
}
