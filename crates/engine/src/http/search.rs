//! Finding a request from the palette: by its name, its URL as typed, or where it is filed.
//! Ranked here, as the notes are searched here: the front draws the order it is given.

use chrono::{DateTime, Utc};

use super::model::{HttpMethod, RequestKind};
use crate::notes::view::fold;

/// Beside the notes, the tools and the spaces, more would not fit on screen.
pub const MAX_HITS: usize = 8;

/// A request as the palette shows it: its URL as typed, `{{baseUrl}}` and all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestHit {
    pub id: String,
    pub name: String,
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub url: String,
    /// The collection, then each folder down to the request's.
    pub place: Vec<String>,
}

/// A request and when it was last edited, which breaks a tie and orders an empty search.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub hit: RequestHit,
    pub updated_at: DateTime<Utc>,
}

/// How well a request answers, lower first: its name before its URL before its place, and a
/// start before a middle. `None` when nothing of it holds what was typed.
fn score(hit: &RequestHit, needle: &str) -> Option<u8> {
    let name = fold(&hit.name);
    if name.starts_with(needle) {
        Some(0)
    } else if name
        .split(|character: char| !character.is_alphanumeric())
        .any(|word| word.starts_with(needle))
    {
        Some(1)
    } else if name.contains(needle) {
        Some(2)
    } else if fold(&hit.url).contains(needle) {
        Some(3)
    } else if hit.place.iter().any(|part| fold(part).contains(needle)) {
        Some(4)
    } else {
        None
    }
}

/// Nothing typed lists the requests edited last.
pub fn rank(candidates: Vec<Candidate>, search: &str) -> Vec<RequestHit> {
    let needle = fold(search.trim());
    let mut scored: Vec<(u8, DateTime<Utc>, RequestHit)> = candidates
        .into_iter()
        .filter_map(|candidate| {
            let score = if needle.is_empty() {
                Some(0)
            } else {
                score(&candidate.hit, &needle)
            };
            score.map(|score| (score, candidate.updated_at, candidate.hit))
        })
        .collect();
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(b.1.cmp(&a.1))
            .then_with(|| a.2.name.cmp(&b.2.name))
    });
    scored
        .into_iter()
        .take(MAX_HITS)
        .map(|(_, _, hit)| hit)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hours: i64) -> DateTime<Utc> {
        crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap()
            + chrono::TimeDelta::hours(hours)
    }

    fn candidate(name: &str, url: &str, place: &[&str], edited: i64) -> Candidate {
        Candidate {
            hit: RequestHit {
                id: name.to_lowercase(),
                name: name.to_string(),
                kind: RequestKind::Http,
                method: HttpMethod::Get,
                url: url.to_string(),
                place: place.iter().map(ToString::to_string).collect(),
            },
            updated_at: at(edited),
        }
    }

    fn names(hits: &[RequestHit]) -> Vec<&str> {
        hits.iter().map(|hit| hit.name.as_str()).collect()
    }

    /// Its name before its URL before its place, a start before a word's start before a
    /// middle, case and accents aside; what holds nothing typed is left out.
    #[test]
    fn a_request_is_ranked_by_where_what_was_typed_stands() {
        let candidates = vec![
            candidate("Shop orders", "{{base}}/list", &["Shop"], 0),
            candidate("Ordered items", "/items", &["Shop"], 0),
            candidate("List all", "/orders", &["Shop"], 0),
            candidate("Reorder", "/re", &["Shop"], 0),
            candidate("Health", "/health", &["Shop", "Commandes Order"], 0),
            candidate("Unrelated", "/x", &["Shop"], 0),
        ];

        let hits = rank(candidates, "  ÓRDER ");

        assert_eq!(
            names(&hits),
            [
                "Ordered items",
                "Shop orders",
                "Reorder",
                "List all",
                "Health"
            ]
        );
    }

    /// A tie goes to the one edited last, then to its name.
    #[test]
    fn a_tie_goes_to_the_request_edited_last_then_to_its_name() {
        let candidates = vec![
            candidate("Login b", "/", &[], 1),
            candidate("Login a", "/", &[], 1),
            candidate("Login new", "/", &[], 5),
        ];

        let hits = rank(candidates, "login");

        assert_eq!(names(&hits), ["Login new", "Login a", "Login b"]);
    }

    /// Nothing typed lists the requests edited last, as many as fit beside the rest.
    #[test]
    fn nothing_typed_lists_the_requests_edited_last_up_to_the_most_shown() {
        let candidates: Vec<Candidate> = (0..10)
            .map(|hour| candidate(&format!("Request {hour}"), "/", &[], hour))
            .collect();

        let hits = rank(candidates, " ");

        assert_eq!(hits.len(), MAX_HITS);
        assert_eq!(names(&hits)[..2], ["Request 9", "Request 8"]);
    }
}
