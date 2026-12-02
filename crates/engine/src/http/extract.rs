//! A value of a JSON answer kept in a variable after each send, without a script: the path as
//! the response's explorer writes it — `$.data.items[0]['a key']` — read from `body`.

use serde_json::Value;

/// One step down a path.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Key(String),
    Index(usize),
}

/// `body.access_token`, `body.items[0].id`, `body['a key']`; `None` for what does not read as
/// one.
fn steps(path: &str) -> Option<Vec<Step>> {
    let mut rest = path.trim().strip_prefix("body")?;
    let mut steps = Vec::new();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            let end = after.find(['.', '[']).unwrap_or(after.len());
            if end == 0 {
                return None;
            }
            steps.push(Step::Key(after[..end].to_string()));
            rest = &after[end..];
        } else if let Some(after) = rest.strip_prefix("['") {
            let (key, consumed) = quoted(after)?;
            steps.push(Step::Key(key));
            rest = after[consumed..].strip_prefix("']")?;
        } else {
            let after = rest.strip_prefix('[')?;
            let end = after.find(']')?;
            steps.push(Step::Index(after[..end].parse().ok()?));
            rest = &after[end + 1..];
        }
    }
    Some(steps)
}

/// A key between quotes, `\'` and `\\` read back; and how many bytes it took.
fn quoted(text: &str) -> Option<(String, usize)> {
    let mut key = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => key.push(chars.next()?.1),
            '\'' => return Some((key, at)),
            _ => key.push(c),
        }
    }
    None
}

/// The value at `path` in a JSON `body`: a text as it is, anything else as JSON. `None` when the
/// body is not JSON or the path leads nowhere — the variable is then left as it was.
#[must_use]
pub fn extract(body: &str, path: &str) -> Option<String> {
    let steps = steps(path)?;
    let root: Value = serde_json::from_str(body).ok()?;
    let mut at = &root;
    for step in &steps {
        at = match step {
            Step::Key(key) => at.get(key)?,
            Step::Index(index) => at.get(*index)?,
        };
    }
    Some(match at {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    })
}

/// The explorer's `$.data.token` as a rule reads it: `body.data.token`.
#[must_use]
pub fn body_path(explorer_path: &str) -> String {
    match explorer_path.strip_prefix('$') {
        Some(rest) => format!("body{rest}"),
        None => explorer_path.to_owned(),
    }
}

/// The key a path ends on, or `None` when it ends on an index or a bare `body`.
fn last_key(path: &str) -> Option<String> {
    match steps(path)?.pop()? {
        Step::Key(key) => Some(key),
        Step::Index(_) => None,
    }
}

/// The name proposed for a value: its key in camelCase — `access_token` is `accessToken`.
#[must_use]
pub fn variable_name_of(path: &str) -> String {
    let key = last_key(path).unwrap_or_else(|| "value".to_owned());
    let mut name = String::new();
    let mut upper = false;
    for c in key.chars() {
        if !c.is_ascii_alphanumeric() {
            upper = !name.is_empty();
        } else if upper {
            name.push(c.to_ascii_uppercase());
            upper = false;
        } else if name.is_empty() {
            name.push(c.to_ascii_lowercase());
        } else {
            name.push(c);
        }
    }
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name
    } else {
        format!("value{name}")
    }
}

/// What a key reads as when it holds something to keep out of sight.
const SECRET_WORDS: [&str; 10] = [
    "token",
    "secret",
    "passw",
    "pwd",
    "private",
    "credential",
    "session",
    "signature",
    "cookie",
    "authorization",
];

/// A key that reads as a token, a password or a key is proposed as a secret.
#[must_use]
pub fn looks_secret(path: &str) -> bool {
    let Some(key) = last_key(path) else {
        return false;
    };
    let lower = key.to_lowercase();
    if SECRET_WORDS.iter().any(|word| lower.contains(word)) {
        return true;
    }
    let ends_a_word = lower == "key" || lower.ends_with("_key") || lower.ends_with("-key");
    let camel = key
        .strip_suffix("Key")
        .is_some_and(|before| before.ends_with(|c: char| c.is_ascii_lowercase()));
    ends_a_word || camel
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"access_token":"t0k3n","items":[{"id":7},{"id":8}],"a key":"spaced","it's":"quoted","back\\slash":"b","nested":{"ok":true}}"#;

    /// A text as it is, anything else as JSON; a key with a space or a quote reached between
    /// quotes.
    #[test]
    fn a_value_is_read_at_its_path() {
        for (path, value) in [
            ("body.access_token", "t0k3n"),
            ("  body.items[1].id ", "8"),
            ("body['a key']", "spaced"),
            ("body['it\\'s']", "quoted"),
            ("body['back\\\\slash']", "b"),
            ("body.nested", "{\"ok\":true}"),
            ("body.nested.ok", "true"),
        ] {
            assert_eq!(extract(ANSWER, path).as_deref(), Some(value), "{path}");
        }
        assert_eq!(extract("[1,2]", "body").as_deref(), Some("[1,2]"));
    }

    /// The variable is then left as it was.
    #[test]
    fn a_path_leading_nowhere_or_an_answer_not_json_reads_nothing() {
        for path in [
            "body.missing",
            "body.items[5].id",
            "body.items.id",
            "access_token",
            "body.",
            "body..x",
            "body[one]",
            "body[0",
            "body['open",
            "body['a key'",
        ] {
            assert_eq!(extract(ANSWER, path), None, "{path}");
        }
        assert_eq!(extract("not json", "body"), None);
        assert_eq!(extract(r#"{"":{"x":1}}"#, "body..x"), None);
    }

    /// What the response's explorer writes, as a rule reads it.
    #[test]
    fn the_explorer_s_path_reads_from_the_body() {
        assert_eq!(body_path("$.data.token"), "body.data.token");
        assert_eq!(body_path("$['a key']"), "body['a key']");
        assert_eq!(body_path("body.x"), "body.x");
    }

    /// Its key in camelCase; a name that would not start with a letter is prefixed; an index or
    /// a bare body proposes `value`.
    #[test]
    fn a_value_is_proposed_a_name_from_its_key() {
        for (path, name) in [
            ("body.access_token", "accessToken"),
            ("body['x-request-id']", "xRequestId"),
            ("body['a key']", "aKey"),
            ("body.Token", "token"),
            ("body.userID", "userID"),
            ("body['2fa']", "value2fa"),
            ("body['__']", "value"),
            ("body.items[0]", "value"),
            ("body", "value"),
        ] {
            assert_eq!(variable_name_of(path), name, "{path}");
        }
    }

    /// A key that reads as a token, a password or a key; `key` as a word, not inside one.
    #[test]
    fn a_key_reading_as_a_secret_is_proposed_as_one() {
        for (path, secret) in [
            ("body.access_token", true),
            ("body.Password", true),
            ("body.pwd", true),
            ("body.client_secret", true),
            ("body.sessionId", true),
            ("body['Set-Cookie']", true),
            ("body.key", true),
            ("body.api_key", true),
            ("body['api-key']", true),
            ("body.apiKey", true),
            ("body.monkey", false),
            ("body.keyboard", false),
            ("body.APIKey", false),
            ("body.id", false),
            ("body.items[0]", false),
            ("not a path", false),
        ] {
            assert_eq!(looks_secret(path), secret, "{path}");
        }
    }
}
