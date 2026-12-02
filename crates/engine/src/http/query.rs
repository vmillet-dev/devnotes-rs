//! A request's query string and its parameters table, kept in step both ways. Nothing is
//! decoded or encoded: `{{page}}` and `%20` read back exactly as they were typed.

use super::model::KeyValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuerySide {
    Url,
    Params,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncedQuery {
    pub url: String,
    pub params: Vec<KeyValue>,
}

/// The side that was edited wins; the other is rewritten from it.
pub fn sync(url: &str, params: &[KeyValue], edited: QuerySide) -> SyncedQuery {
    match edited {
        QuerySide::Url => SyncedQuery {
            url: url.to_string(),
            params: params_from_url(url, params),
        },
        QuerySide::Params => SyncedQuery {
            url: url_with_params(url, params),
            params: params.to_vec(),
        },
    }
}

/// `(before the query, the query, from the fragment on)`: the `#` ends the query.
fn parts(url: &str) -> (&str, Option<&str>, &str) {
    let (head, fragment) = url.find('#').map_or((url, ""), |at| url.split_at(at));
    match head.split_once('?') {
        Some((base, query)) => (base, Some(query), fragment),
        None => (head, None, fragment),
    }
}

/// The URL's pairs replace the table's enabled rows in order; a disabled row is not in the URL
/// and stays where it was, and a description follows its key.
fn params_from_url(url: &str, previous: &[KeyValue]) -> Vec<KeyValue> {
    let (_, query, _) = parts(url);
    let mut typed = query
        .unwrap_or("")
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (key.to_string(), value.to_string())
        });

    let mut rows = Vec::with_capacity(previous.len());
    for row in previous {
        if !row.enabled {
            rows.push(row.clone());
        } else if let Some((key, value)) = typed.next() {
            let description = if key == row.key {
                row.description.clone()
            } else {
                String::new()
            };
            rows.push(KeyValue {
                enabled: true,
                key,
                value,
                description,
            });
        }
    }
    rows.extend(typed.map(|(key, value)| KeyValue {
        enabled: true,
        key,
        value,
        description: String::new(),
    }));
    rows
}

/// The enabled rows with a key, as `key=value` joined by `&`; no row, no `?`.
fn url_with_params(url: &str, params: &[KeyValue]) -> String {
    let (base, _, fragment) = parts(url);
    let query: Vec<String> = params
        .iter()
        .filter(|row| row.enabled && !row.key.is_empty())
        .map(|row| format!("{}={}", row.key, row.value))
        .collect();
    if query.is_empty() {
        format!("{base}{fragment}")
    } else {
        format!("{base}?{}{fragment}", query.join("&"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn described(key: &str, value: &str, description: &str) -> KeyValue {
        KeyValue {
            description: description.to_string(),
            ..row(key, value)
        }
    }

    fn off(key: &str, value: &str) -> KeyValue {
        KeyValue {
            enabled: false,
            ..row(key, value)
        }
    }

    fn from_url(url: &str, params: &[KeyValue]) -> Vec<KeyValue> {
        let synced = sync(url, params, QuerySide::Url);
        assert_eq!(synced.url, url, "the URL edited is kept as typed");
        synced.params
    }

    fn from_params(url: &str, params: &[KeyValue]) -> String {
        let synced = sync(url, params, QuerySide::Params);
        assert_eq!(synced.params, params, "the table edited is kept as typed");
        synced.url
    }

    /// Nothing decoded: `{{page}}` and `%20` read back as typed; a pair without `=` has an empty
    /// value, an empty pair is none, and the fragment ends the query.
    #[test]
    fn the_url_s_pairs_become_rows_as_typed() {
        let rows = from_url(
            "https://shop.test/a?q=a%20b&&page={{page}}&flag#top?x=1",
            &[],
        );

        assert_eq!(
            rows,
            [row("q", "a%20b"), row("page", "{{page}}"), row("flag", "")]
        );
    }

    /// The pairs take the enabled rows' places in order; a row switched off is not in the URL
    /// and stays where it was; a description follows its key; rows the URL no longer holds go.
    #[test]
    fn the_url_s_pairs_replace_the_enabled_rows_in_order() {
        let table = [
            described("q", "old", "the search"),
            off("debug", "1"),
            described("page", "1", "which page"),
            row("gone", "x"),
        ];

        let rows = from_url("https://shop.test/a?q=new&sort=asc", &table);

        assert_eq!(
            rows,
            [
                described("q", "new", "the search"),
                off("debug", "1"),
                row("sort", "asc"),
            ]
        );
        assert_eq!(from_url("https://shop.test/a", &table), [off("debug", "1")]);
    }

    /// The enabled rows with a key, in order; none, no `?`; the fragment stays at the end.
    #[test]
    fn the_rows_rewrite_the_url_s_query() {
        let table = [
            row("q", "{{term}}"),
            off("debug", "1"),
            row("", "lost"),
            row("page", "2"),
        ];

        assert_eq!(
            from_params("https://shop.test/a?old=1#top", &table),
            "https://shop.test/a?q={{term}}&page=2#top"
        );
        assert_eq!(
            from_params("https://shop.test/a?old=1#top", &[off("debug", "1")]),
            "https://shop.test/a#top"
        );
    }
}
