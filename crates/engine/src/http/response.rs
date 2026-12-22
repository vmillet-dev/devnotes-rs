//! What an answer is read as: its language, its cookies, its JSON laid out. Pure, so the send
//! module only gathers bytes.

use serde::{Deserialize, Serialize};

use super::model::KeyValue;
use crate::notes::language::Language;

/// A `Set-Cookie`, its attributes named.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    /// As the server wrote it: `Max-Age` or `Expires`, whichever came.
    pub expires: Option<String>,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: Option<String>,
    /// The URL that answered with it, when it was set by a redirect on the way; `None` for one
    /// the answer itself set.
    #[serde(default)]
    pub from: Option<String>,
}

fn essence(content_type: Option<&str>) -> String {
    content_type
        .and_then(|kind| kind.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// The language a text body is coloured and saved in, read off its type.
pub fn language(content_type: Option<&str>, body: &str) -> Language {
    let kind = essence(content_type);
    let has = |word: &str| kind.contains(word);
    if has("json") {
        Language::Json
    } else if has("html") {
        Language::Html
    } else if has("xml") {
        Language::Xml
    } else if has("javascript") || has("ecmascript") {
        Language::Js
    } else if has("css") {
        Language::Css
    } else if has("yaml") {
        Language::Yml
    } else if has("graphql") {
        Language::Graphql
    } else if kind.is_empty() && looks_like_json(body) {
        Language::Json
    } else {
        Language::Txt
    }
}

fn looks_like_json(body: &str) -> bool {
    let trimmed = body.trim_start();
    (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde::de::IgnoredAny>(body).is_ok()
}

/// Every `Set-Cookie` of the answer, in its order.
pub fn cookies(headers: &[KeyValue]) -> Vec<Cookie> {
    headers
        .iter()
        .filter(|header| header.key.eq_ignore_ascii_case("set-cookie"))
        .filter_map(|header| cookie(&header.value))
        .collect()
}

fn cookie(line: &str) -> Option<Cookie> {
    let mut parts = line.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut cookie = Cookie {
        name: name.to_string(),
        value: value.trim().trim_matches('"').to_string(),
        ..Cookie::default()
    };
    for attribute in parts {
        let (key, value) = attribute
            .split_once('=')
            .map_or((attribute.trim(), ""), |(key, value)| (key.trim(), value.trim()));
        match key.to_ascii_lowercase().as_str() {
            "domain" => cookie.domain = Some(value.to_string()),
            "path" => cookie.path = Some(value.to_string()),
            // `Max-Age` wins over `Expires`, as a browser reads them.
            "max-age" => cookie.expires = Some(format!("Max-Age={value}")),
            "expires" if cookie.expires.is_none() => cookie.expires = Some(value.to_string()),
            "httponly" => cookie.http_only = true,
            "secure" => cookie.secure = true,
            "samesite" => cookie.same_site = Some(value.to_string()),
            _ => {}
        }
    }
    Some(cookie)
}

/// The most a JSON is laid out to. Two spaces a level: a few kilobytes of brackets, thousands of
/// levels deep, would write gigabytes.
const LAID_OUT_AT_MOST: usize = 16 * 1024 * 1024;

/// Laid out two spaces a level, its tokens copied as they came: re-serialising would round a
/// number past `f64` (`12345678901234567890`) and write `1.10` as `1.1`. `None` when it does
/// not read as JSON, or would take more than `LAID_OUT_AT_MOST`: it is shown as it came.
pub fn pretty_json(text: &str) -> Option<String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;
    let mut out = String::with_capacity(text.len() + text.len() / 2);
    let mut depth = 0usize;
    let mut chars = text.chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        out.push('\n');
        out.extend(std::iter::repeat_n("  ", depth));
    };
    while let Some(c) = chars.next() {
        if out.len() > LAID_OUT_AT_MOST {
            return None;
        }
        match c {
            '"' => {
                out.push('"');
                let mut escaped = false;
                for inner in chars.by_ref() {
                    out.push(inner);
                    if escaped {
                        escaped = false;
                    } else if inner == '\\' {
                        escaped = true;
                    } else if inner == '"' {
                        break;
                    }
                }
            }
            '{' | '[' => {
                let close = if c == '{' { '}' } else { ']' };
                while chars.peek().is_some_and(|next| next.is_whitespace()) {
                    chars.next();
                }
                if chars.peek() == Some(&close) {
                    chars.next();
                    out.push(c);
                    out.push(close);
                } else {
                    out.push(c);
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(',');
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(key: &str, value: &str) -> KeyValue {
        KeyValue { key: key.to_string(), value: value.to_string(), ..KeyValue::default() }
    }

    /// Read off its type, whatever its case and parameters; with none, a body that parses as
    /// JSON is JSON. A type that says otherwise wins over a body that looks like JSON.
    #[test]
    fn an_answer_is_coloured_in_the_language_its_type_names() {
        for (kind, body, expected) in [
            (Some("application/json; charset=utf-8"), "", Language::Json),
            (Some("application/problem+json"), "", Language::Json),
            (Some("TEXT/HTML"), "", Language::Html),
            (Some("application/xhtml+xml"), "", Language::Html),
            (Some("image/svg+xml"), "", Language::Xml),
            (Some("application/javascript"), "", Language::Js),
            (Some("text/ecmascript"), "", Language::Js),
            (Some("text/css"), "", Language::Css),
            (Some("application/x-yaml"), "", Language::Yml),
            (Some("application/graphql"), "", Language::Graphql),
            (Some("text/plain"), "{\"a\":1}", Language::Txt),
            (None, "  [1, 2]", Language::Json),
            (None, "{\"a\":1}", Language::Json),
            (None, "{not json", Language::Txt),
            (None, "\"just a string\"", Language::Txt),
            (Some(" ; charset=utf-8"), "{}", Language::Json),
        ] {
            assert_eq!(language(kind, body), expected, "{kind:?} {body:?}");
        }
    }

    /// Every `Set-Cookie`, in order, its attributes named; a quoted value read without its
    /// quotes; a line that names no cookie left out.
    #[test]
    fn each_set_cookie_is_read_with_its_attributes() {
        let headers = [
            header("Content-Type", "text/plain"),
            header("X-Not-A-Cookie", "a=b"),
            header("set-cookie", "sid=\"abc=1\"; Domain=shop.test; Path=/; HttpOnly; Secure; SameSite=Lax"),
            header("Set-Cookie", "theme=dark"),
            header("Set-Cookie", "no equals sign"),
            header("Set-Cookie", " =nameless"),
        ];

        let cookies = cookies(&headers);

        assert_eq!(
            cookies,
            [
                Cookie {
                    name: "sid".to_string(),
                    value: "abc=1".to_string(),
                    domain: Some("shop.test".to_string()),
                    path: Some("/".to_string()),
                    http_only: true,
                    secure: true,
                    same_site: Some("Lax".to_string()),
                    ..Cookie::default()
                },
                Cookie { name: "theme".to_string(), value: "dark".to_string(), ..Cookie::default() },
            ]
        );
    }

    /// As a browser reads them, whichever comes first.
    #[test]
    fn max_age_wins_over_expires() {
        for line in [
            "a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Max-Age=60",
            "a=1; Max-Age=60; Expires=Wed, 21 Oct 2026 07:28:00 GMT",
        ] {
            let read = cookies(&[header("Set-Cookie", line)]);

            assert_eq!(read[0].expires.as_deref(), Some("Max-Age=60"), "{line}");
        }
        let expires = cookies(&[header("Set-Cookie", "a=1; expires=Wed, 21 Oct 2026 07:28:00 GMT")]);
        assert_eq!(expires[0].expires.as_deref(), Some("Wed, 21 Oct 2026 07:28:00 GMT"));
    }

    /// Two spaces a level; an empty object or array stays on its line; what a string holds is
    /// left alone.
    #[test]
    fn json_is_laid_out_two_spaces_a_level() {
        let pretty = pretty_json(
            r#"{"a":[1,{"b":"x, y: {z}"}],"empty":{ },"none":[ ],"q":"say \"hi, you: {x}\" now"}"#,
        )
        .unwrap();

        assert_eq!(
            pretty,
            "{\n  \"a\": [\n    1,\n    {\n      \"b\": \"x, y: {z}\"\n    }\n  ],\n  \"empty\": {},\n  \"none\": [],\n  \"q\": \"say \\\"hi, you: {x}\\\" now\"\n}"
        );
    }

    /// Its tokens copied as they came: re-serialising would round a number past `f64` and write
    /// `1.10` as `1.1`.
    #[test]
    fn json_laid_out_keeps_its_numbers_as_written() {
        let pretty = pretty_json("[12345678901234567890, 1.10, -0e5]").unwrap();

        assert_eq!(pretty, "[\n  12345678901234567890,\n  1.10,\n  -0e5\n]");
    }

    /// A few kilobytes of brackets, or a megabyte of zeros under them, took all the memory there
    /// is: past the most it is laid out to, the answer is shown as it came.
    #[test]
    fn json_that_would_take_too_much_once_laid_out_is_left_as_it_came() {
        let under = |levels: usize, held: &str| format!("{}{held}{}", "[".repeat(levels), "]".repeat(levels));

        assert!(pretty_json(&under(1_000, "0")).is_some());
        assert_eq!(pretty_json(&under(100_000, "0")), None);
        assert_eq!(pretty_json(&under(200, &vec!["0"; 500_000].join(","))), None);
    }

    #[test]
    fn what_is_not_json_is_not_laid_out_and_a_lone_value_is_bare() {
        assert_eq!(pretty_json("{\"a\":"), None);
        assert_eq!(pretty_json("plain text"), None);
        assert_eq!(pretty_json("  42 ").as_deref(), Some("42"));
    }
}
