//! `{{name}}` in a request, resolved from the nearest level that sets it: the request, its
//! folders, its collection, the active environment, the globals. Here, when the request is
//! sent, and nowhere else. ⚠️ A snippet's `{{field}}` looks alike and is `notes::placeholder`'s:
//! the two resolvers never meet.

use std::collections::HashMap;

use super::environments::{Variable, VariableKind, is_variable_name, variable_faults};
use super::graphql::GraphqlDocument;
use super::model::{FormPart, KeyValue, RequestAuth, RequestBody, RequestDocument, RequestKind};
use super::settings::Inherited;
use crate::closed_enum::closed_enum;

closed_enum! {
    /// Where a variable resolves from, the nearest first.
    pub enum VariableScope {
        #[default]
        Request = "request",
        Folder = "folder",
        Collection = "collection",
        Environment = "environment",
        Globals = "globals",
        /// `{{$guid}}` and its kind: a value made at the send, which no level holds.
        Dynamic = "dynamic",
    }
}

/// One level's variables, and the name of what holds them: a folder, a collection, an
/// environment; empty for the request and the globals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableLayer {
    pub scope: VariableScope,
    pub from: String,
    pub variables: Vec<Variable>,
}

/// A variable as a request resolves it: the value the nearest level gives it, and the
/// levels further away it hides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedVariable {
    pub name: String,
    /// With every `{{name}}` it holds filled, as it is sent.
    pub value: String,
    pub kind: VariableKind,
    pub scope: VariableScope,
    /// The folder, collection or environment that sets it.
    pub from: Option<String>,
    pub shadows: Vec<VariableScope>,
}

/// A `{{name}}` a request holds, and what it resolves to — nothing, when no level sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedVariable {
    pub name: String,
    pub resolved: Option<ScopedVariable>,
}

/// A value naming another is filled again, this many times at most: past it, a variable that
/// names itself stays as typed and the send names it.
const NESTING: usize = 8;

/// Postman's names for a value made when the request leaves, a new one each time it is written:
/// `{{$guid}}`. No level can set one, `$` being no letter of a name.
const DYNAMIC: &[&str] = &[
    "$guid",
    "$randomUUID",
    "$timestamp",
    "$isoTimestamp",
    "$randomInt",
];

#[must_use]
pub fn is_dynamic(name: &str) -> bool {
    DYNAMIC.contains(&name)
}

fn dynamic(name: &str) -> Option<String> {
    let now = chrono::Utc::now();
    match name {
        "$guid" | "$randomUUID" => Some(uuid::Uuid::new_v4().to_string()),
        "$timestamp" => Some(now.timestamp().to_string()),
        "$isoTimestamp" => Some(now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        "$randomInt" => {
            let mut bytes = [0_u8; 2];
            let _ = getrandom::fill(&mut bytes);
            Some((u16::from_le_bytes(bytes) % 1001).to_string())
        }
        _ => None,
    }
}

/// Each `{{name}}` of a text, by its byte range and its name, in order.
fn occurrences(text: &str) -> Vec<(std::ops::Range<usize>, &str)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find("{{").map(|at| from + at) {
        let start = open + 2;
        let Some(close) = text[start..].find("}}").map(|at| start + at) else {
            break;
        };
        let name = &text[start..close];
        if is_variable_name(name) || is_dynamic(name) {
            found.push((open..close + 2, name));
            from = close + 2;
        } else {
            from = open + 1;
        }
    }
    found
}

/// Where each `{{name}}` of a text stands, braces included, by byte range: what the editor
/// colours. Braces around anything but a name are text.
pub fn spans(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    occurrences(text)
        .into_iter()
        .map(|(range, name)| (range, name.to_string()))
        .collect()
}

/// The names a text holds, in order, each once.
pub fn names_in(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, name) in occurrences(text) {
        if !names.iter().any(|known| known == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// Each `{{name}}` as one letter: what a header's name is judged by until it is filled.
#[must_use]
pub fn as_letters(text: &str) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut last = 0;
    for (range, _) in occurrences(text) {
        filled.push_str(&text[last..range.start]);
        filled.push('x');
        last = range.end;
    }
    filled.push_str(&text[last..]);
    filled
}

fn fill_once(text: &str, values: &HashMap<String, String>) -> String {
    let mut filled = String::with_capacity(text.len());
    let mut last = 0;
    for (range, name) in occurrences(text) {
        if let Some(value) = values.get(name).cloned().or_else(|| dynamic(name)) {
            filled.push_str(&text[last..range.start]);
            filled.push_str(&value);
            last = range.end;
        }
    }
    filled.push_str(&text[last..]);
    filled
}

/// What every level in force sets, the nearest winning a name.
#[derive(Debug, Clone, Default)]
pub struct Resolver {
    found: Vec<ScopedVariable>,
    values: HashMap<String, String>,
}

impl Resolver {
    /// `layers` the nearest first. A row switched off, or one its table marks, is left out.
    #[must_use]
    pub fn new(layers: &[VariableLayer]) -> Self {
        let mut found: Vec<ScopedVariable> = Vec::new();
        for layer in layers {
            let faults = variable_faults(&layer.variables);
            for (variable, fault) in layer.variables.iter().zip(faults) {
                let name = variable.name.trim();
                if !variable.enabled || name.is_empty() || fault.is_some() {
                    continue;
                }
                if let Some(known) = found.iter_mut().find(|known| known.name == name) {
                    known.shadows.push(layer.scope);
                    continue;
                }
                found.push(ScopedVariable {
                    name: name.to_string(),
                    value: variable.value.clone(),
                    kind: variable.kind,
                    scope: layer.scope,
                    from: (!layer.from.is_empty()).then(|| layer.from.clone()),
                    shadows: Vec::new(),
                });
            }
        }
        let raw: HashMap<String, String> = found
            .iter()
            .map(|variable| (variable.name.clone(), variable.value.clone()))
            .collect();
        for variable in &mut found {
            for _ in 0..NESTING {
                let next = fill_once(&variable.value, &raw);
                if next == variable.value {
                    break;
                }
                variable.value = next;
            }
        }
        let values = found
            .iter()
            .map(|variable| (variable.name.clone(), variable.value.clone()))
            .collect();
        Self { found, values }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&ScopedVariable> {
        self.found.iter().find(|variable| variable.name == name)
    }

    /// Every `{{name}}` a level sets, filled; the rest left as typed, for the send to name.
    #[must_use]
    pub fn fill(&self, text: &str) -> String {
        fill_once(text, &self.values)
    }

    /// The values of the secrets in force: what the history masks.
    #[must_use]
    pub fn secrets(&self) -> Vec<(String, String)> {
        self.found
            .iter()
            .filter(|variable| variable.kind == VariableKind::Secret && !variable.value.is_empty())
            .map(|variable| (variable.name.clone(), variable.value.clone()))
            .collect()
    }

    /// The names `texts` hold, in order, each with what it resolves to.
    #[must_use]
    pub fn used(&self, texts: &[&str]) -> Vec<UsedVariable> {
        let mut used: Vec<UsedVariable> = Vec::new();
        for text in texts {
            for name in names_in(text) {
                if !used.iter().any(|known| known.name == name) {
                    let resolved = self.get(&name).cloned().or_else(|| {
                        is_dynamic(&name).then(|| ScopedVariable {
                            name: name.clone(),
                            value: String::new(),
                            kind: VariableKind::Text,
                            scope: VariableScope::Dynamic,
                            from: None,
                            shadows: Vec::new(),
                        })
                    });
                    used.push(UsedVariable { name, resolved });
                }
            }
        }
        used
    }
}

/// Shorter than this, a secret's value is not looked for: it would be found inside every word.
pub(crate) const HIDDEN_FROM: usize = 3;

/// Each secret's value written back as its `{{name}}`, as typed and as a query encodes it: what
/// shows a request once it left — the timeline, the history — never shows the value. The longest
/// first, so a value inside another is not cut out of it.
#[must_use]
pub fn hide(text: &str, secrets: &[(String, String)]) -> String {
    let mut found: Vec<&(String, String)> = secrets
        .iter()
        .filter(|(_, value)| value.chars().count() >= HIDDEN_FROM)
        .collect();
    found.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
    let mut text = text.to_string();
    for (name, value) in found {
        let written = format!("{{{{{name}}}}}");
        text = text.replace(value.as_str(), &written);
        let encoded: String = url::form_urlencoded::byte_serialize(value.as_bytes()).collect();
        if encoded != *value {
            text = text.replace(&encoded, &written);
        }
    }
    text
}

fn fill_rows(rows: &mut [KeyValue], resolver: &Resolver) {
    for row in rows {
        row.key = resolver.fill(&row.key);
        row.value = resolver.fill(&row.value);
    }
}

fn fill_auth(auth: &mut RequestAuth, resolver: &Resolver) {
    match auth {
        RequestAuth::Basic { username, password } => {
            *username = resolver.fill(username);
            *password = resolver.fill(password);
        }
        RequestAuth::Bearer { token } => *token = resolver.fill(token),
        RequestAuth::ApiKey { name, value, .. } => {
            *name = resolver.fill(name);
            *value = resolver.fill(value);
        }
        RequestAuth::Inherit | RequestAuth::None => {}
    }
}

fn fill_body(body: &mut RequestBody, resolver: &Resolver) {
    match body {
        RequestBody::Json { text } | RequestBody::Text { text } => *text = resolver.fill(text),
        RequestBody::Form { fields } => fill_rows(fields, resolver),
        RequestBody::Multipart { parts } => {
            for FormPart { key, value, .. } in parts {
                *key = resolver.fill(key);
                *value = resolver.fill(value);
            }
        }
        RequestBody::Binary { path } => *path = resolver.fill(path),
        RequestBody::None => {}
    }
}

fn fill_graphql(graphql: &mut GraphqlDocument, resolver: &Resolver) {
    graphql.query = resolver.fill(&graphql.query);
    graphql.variables = resolver.fill(&graphql.variables);
}

/// The request and what it inherits with every `{{name}}` a level sets filled — in the URL,
/// the parameters, the headers, the body, the auth and the GraphQL query and variables.
#[must_use]
pub fn resolve(
    document: &RequestDocument,
    inherited: &Inherited,
    resolver: &Resolver,
) -> (RequestDocument, Inherited) {
    let mut document = document.clone();
    document.url = resolver.fill(&document.url);
    fill_rows(&mut document.params, resolver);
    fill_rows(&mut document.headers, resolver);
    fill_body(&mut document.body, resolver);
    fill_auth(&mut document.auth, resolver);
    fill_graphql(&mut document.graphql, resolver);

    let mut inherited = inherited.clone();
    for known in &mut inherited.headers {
        known.header.key = resolver.fill(&known.header.key);
        known.header.value = resolver.fill(&known.header.value);
    }
    fill_auth(&mut inherited.auth, resolver);
    (document, inherited)
}

/// Every text of a request a `{{name}}` can stand in, in the order the editor shows them: what
/// is sent from it, and nothing that is not.
#[must_use]
pub fn texts<'a>(
    kind: RequestKind,
    document: &'a RequestDocument,
    inherited: &'a Inherited,
) -> Vec<&'a str> {
    let sent = |rows: &'a [KeyValue]| {
        rows.iter()
            .filter(|row| row.enabled && !row.key.trim().is_empty())
    };
    let mut texts: Vec<&str> = vec![&document.url];
    for row in inherited
        .headers
        .iter()
        .map(|known| &known.header)
        .chain(sent(&document.headers))
    {
        texts.extend([row.key.as_str(), row.value.as_str()]);
    }
    let auth = match &document.auth {
        RequestAuth::Inherit => &inherited.auth,
        own => own,
    };
    match auth {
        RequestAuth::Basic { username, password } => {
            texts.extend([username.as_str(), password.as_str()]);
        }
        RequestAuth::Bearer { token } => texts.push(token),
        RequestAuth::ApiKey { name, value, .. } => texts.extend([name.as_str(), value.as_str()]),
        RequestAuth::Inherit | RequestAuth::None => {}
    }
    match kind {
        RequestKind::Graphql => {
            texts.extend([
                document.graphql.query.as_str(),
                document.graphql.variables.as_str(),
            ]);
        }
        RequestKind::Websocket => {}
        RequestKind::Http => match &document.body {
            RequestBody::Json { text } | RequestBody::Text { text } => texts.push(text),
            RequestBody::Form { fields } => {
                for row in sent(fields) {
                    texts.extend([row.key.as_str(), row.value.as_str()]);
                }
            }
            RequestBody::Multipart { parts } => {
                for part in parts.iter().filter(|part| part.enabled) {
                    texts.extend([part.key.as_str(), part.value.as_str()]);
                }
            }
            RequestBody::Binary { path } => texts.push(path),
            RequestBody::None => {}
        },
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::{ContainerSettings, HttpItemKind, KeyPlace};
    use crate::http::settings::{HttpOrigin, inherit};

    fn variable(name: &str, value: &str) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            ..Variable::default()
        }
    }

    fn secret(name: &str, value: &str) -> Variable {
        Variable {
            kind: VariableKind::Secret,
            ..variable(name, value)
        }
    }

    fn layer(scope: VariableScope, from: &str, variables: Vec<Variable>) -> VariableLayer {
        VariableLayer {
            scope,
            from: from.to_string(),
            variables,
        }
    }

    fn resolver(variables: Vec<Variable>) -> Resolver {
        Resolver::new(&[layer(VariableScope::Request, "", variables)])
    }

    fn row(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn off(key: &str, value: &str) -> KeyValue {
        KeyValue {
            enabled: false,
            ..row(key, value)
        }
    }

    fn part(key: &str, value: &str, enabled: bool) -> FormPart {
        FormPart {
            enabled,
            key: key.to_string(),
            value: value.to_string(),
            ..FormPart::default()
        }
    }

    fn origin() -> HttpOrigin {
        HttpOrigin {
            kind: HttpItemKind::Collection,
            id: "c-1".to_string(),
            name: "Shop".to_string(),
        }
    }

    /// What a collection hands down: a header and an auth.
    fn inherited(header: KeyValue, auth: RequestAuth) -> Inherited {
        let settings = ContainerSettings {
            auth,
            headers: vec![header],
            ..ContainerSettings::default()
        };
        inherit(&[(origin(), settings)])
    }

    fn bearer(token: &str) -> RequestAuth {
        RequestAuth::Bearer {
            token: token.to_string(),
        }
    }

    /// Braces around anything but a name are text; a dynamic value is a name too.
    #[test]
    fn a_name_between_double_braces_is_found_where_it_stands() {
        let found = |text: &str| -> Vec<(std::ops::Range<usize>, String)> { spans(text) };

        assert_eq!(found("{{host}}/a"), [(0..8, "host".to_string())]);
        assert_eq!(found("{{ host }} {{a.b}} {{}}"), []);
        assert_eq!(found("{{{{id}}"), [(2..8, "id".to_string())]);
        assert_eq!(found("{{id"), []);
        assert_eq!(found("x{{$guid}}"), [(1..10, "$guid".to_string())]);
        assert_eq!(found("{{$unknown}}"), []);
    }

    #[test]
    fn the_names_a_text_holds_come_in_order_each_once() {
        let names = names_in("{{b}}/{{a}}?x={{b}}");

        assert_eq!(names, ["b", "a"]);
    }

    /// What a header's name is judged by until it is filled.
    #[test]
    fn a_name_counts_as_one_letter_until_filled() {
        assert_eq!(as_letters("X-{{tenant}}-Id {{"), "X-x-Id {{");
    }

    /// The nearest level wins a name, and says which further ones it hides and who sets it.
    #[test]
    fn the_nearest_level_setting_a_name_wins_and_names_what_it_hides() {
        let layers = [
            layer(
                VariableScope::Request,
                "",
                vec![variable("host", "request")],
            ),
            layer(
                VariableScope::Folder,
                "Auth",
                vec![variable("host", "folder"), variable("user", "ada")],
            ),
            layer(
                VariableScope::Environment,
                "Prod",
                vec![variable("host", "prod")],
            ),
            layer(VariableScope::Globals, "", vec![variable("region", "eu")]),
        ];

        let resolver = Resolver::new(&layers);

        let host = resolver.get("host").unwrap();
        assert_eq!(
            (host.value.as_str(), host.scope, host.from.as_deref()),
            ("request", VariableScope::Request, None)
        );
        assert_eq!(
            host.shadows,
            [VariableScope::Folder, VariableScope::Environment]
        );
        let user = resolver.get("user").unwrap();
        assert_eq!(
            (user.scope, user.from.as_deref()),
            (VariableScope::Folder, Some("Auth"))
        );
        assert_eq!(resolver.get("region").unwrap().from, None);
        assert_eq!(resolver.get("missing"), None);
    }

    /// A row switched off, without a name, or marked by its table is left out: the next level
    /// gives the name its value.
    #[test]
    fn a_row_switched_off_unnamed_or_faulty_is_left_out() {
        let near = vec![
            Variable {
                enabled: false,
                ..variable("off", "near")
            },
            variable("  ", "nameless"),
            variable("bad name", "near"),
            Variable {
                kind: VariableKind::Number,
                ..variable("count", "many")
            },
            variable("twice", "first"),
            variable("twice", "second"),
        ];
        let far = vec![variable("off", "far"), variable("count", "3")];

        let resolver = Resolver::new(&[
            layer(VariableScope::Request, "", near),
            layer(VariableScope::Collection, "Shop", far),
        ]);

        assert_eq!(resolver.get("off").unwrap().value, "far");
        assert_eq!(resolver.get("count").unwrap().value, "3");
        assert_eq!(resolver.get("bad name"), None);
        assert_eq!(resolver.get("twice").unwrap().value, "first");
        assert_eq!(resolver.get("").map(|found| found.value.as_str()), None);
    }

    /// A value naming another is filled with it, whatever level each sits on; one that names
    /// itself, or a loop, stops filling and stays for the send to name.
    #[test]
    fn a_value_naming_another_is_filled_and_a_loop_stops() {
        let resolver = Resolver::new(&[
            layer(
                VariableScope::Request,
                "",
                vec![
                    variable("url", "{{scheme}}://{{host}}"),
                    variable("me", "{{me}}!"),
                ],
            ),
            layer(
                VariableScope::Globals,
                "",
                vec![
                    variable("scheme", "https"),
                    variable("host", "{{sub}}.shop.test"),
                    variable("sub", "api"),
                ],
            ),
        ]);

        assert_eq!(resolver.get("url").unwrap().value, "https://api.shop.test");
        assert_eq!(
            resolver.get("me").unwrap().value,
            format!("{{{{me}}}}{}", "!".repeat(NESTING + 1))
        );
        assert_eq!(
            resolver.fill("{{url}}/{{unknown}}"),
            "https://api.shop.test/{{unknown}}"
        );
    }

    /// The spelling a scope is written in reads back as that scope.
    #[test]
    fn every_scope_reads_back_from_its_spelling() {
        for scope in VariableScope::ALL {
            assert_eq!(scope.as_str().parse::<VariableScope>(), Ok(scope));
        }
    }

    /// A new value each time it is written, which no level can set.
    #[test]
    fn a_dynamic_value_is_made_each_time_it_is_written() {
        let resolver = resolver(vec![variable("x", "1")]);

        let guids = resolver.fill("{{$guid}} {{$guid}}");
        let (first, second) = guids.split_once(' ').unwrap();
        let uuid = resolver.fill("{{$randomUUID}}");
        let timestamp = resolver.fill("{{$timestamp}}");
        let iso = resolver.fill("{{$isoTimestamp}}");
        let int = resolver.fill("{{$randomInt}}");

        assert!(uuid::Uuid::parse_str(first).is_ok() && uuid::Uuid::parse_str(&uuid).is_ok());
        assert_ne!(first, second);
        assert!(timestamp.parse::<i64>().unwrap() > 1_700_000_000);
        assert!(chrono::DateTime::parse_from_rfc3339(&iso).is_ok() && iso.ends_with('Z'));
        assert!(int.parse::<u16>().unwrap() <= 1000);
        assert!(is_dynamic("$guid") && !is_dynamic("guid"));
    }

    /// What the history masks: the secrets in force, filled, and only those with a value.
    #[test]
    fn the_secrets_in_force_are_those_with_a_value() {
        let resolver = Resolver::new(&[
            layer(
                VariableScope::Request,
                "",
                vec![
                    secret("token", "{{prefix}}-42"),
                    secret("empty", ""),
                    variable("prefix", "tk"),
                ],
            ),
            layer(
                VariableScope::Globals,
                "",
                vec![secret("token", "hidden by the request")],
            ),
        ]);

        assert_eq!(
            resolver.secrets(),
            [("token".to_string(), "tk-42".to_string())]
        );
    }

    /// What the editor lists under a request: each name once, with what it resolves to.
    #[test]
    fn the_names_a_request_uses_are_listed_once_with_what_they_resolve_to() {
        let resolver = resolver(vec![variable("host", "shop.test")]);

        let used = resolver.used(&["{{host}}/{{id}}", "{{$guid}} {{host}}"]);

        let shown: Vec<(&str, Option<VariableScope>)> = used
            .iter()
            .map(|used| {
                (
                    used.name.as_str(),
                    used.resolved.as_ref().map(|found| found.scope),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("host", Some(VariableScope::Request)),
                ("id", None),
                ("$guid", Some(VariableScope::Dynamic)),
            ]
        );
    }

    /// Written back as its name, as typed and as a query encodes it; the longest first, so a
    /// value inside another is not cut out of it; too short a value would be found in every word.
    #[test]
    fn a_secret_s_value_is_written_back_as_its_name() {
        let secrets = [
            ("short".to_string(), "ab".to_string()),
            ("pass".to_string(), "p@ss word".to_string()),
            ("key".to_string(), "p@ss word and more".to_string()),
        ];

        let hidden = hide("u=p%40ss+word&k=p@ss word and more&ab", &secrets);

        assert_eq!(hidden, "u={{pass}}&k={{key}}&ab");
    }

    fn ones(text: &str) -> String {
        text.replace("{{v}}", "1")
    }

    /// Every body fills what it sends: a text, each field, each part, a file's path.
    #[test]
    fn each_body_is_filled_where_a_name_can_stand() {
        let resolver = resolver(vec![variable("v", "1")]);
        let bodies = |v: &str| {
            [
                RequestBody::Json {
                    text: v.to_string(),
                },
                RequestBody::Text {
                    text: v.to_string(),
                },
                RequestBody::Form {
                    fields: vec![row(v, v)],
                },
                RequestBody::Multipart {
                    parts: vec![part(v, v, true)],
                },
                RequestBody::Binary {
                    path: v.to_string(),
                },
                RequestBody::None,
            ]
        };

        for (body, expected) in bodies("{{v}}").into_iter().zip(bodies(&ones("{{v}}"))) {
            let document = RequestDocument {
                body,
                ..RequestDocument::default()
            };

            let (sent, _) = resolve(&document, &inherit(&[]), &resolver);

            assert_eq!(sent.body, expected);
        }
    }

    /// The request's own auth and the one it inherits, each filled.
    #[test]
    fn each_auth_is_filled_own_or_inherited() {
        let resolver = resolver(vec![variable("v", "1")]);
        let auths = |v: &str| {
            [
                RequestAuth::Basic {
                    username: v.to_string(),
                    password: v.to_string(),
                },
                bearer(v),
                RequestAuth::ApiKey {
                    name: v.to_string(),
                    value: v.to_string(),
                    place: KeyPlace::Query,
                },
                RequestAuth::None,
            ]
        };

        for (auth, expected) in auths("{{v}}").into_iter().zip(auths("1")) {
            let document = RequestDocument {
                auth: auth.clone(),
                ..RequestDocument::default()
            };

            let (sent, handed) = resolve(&document, &inherited(row("H", "h"), auth), &resolver);

            assert_eq!((&sent.auth, &handed.auth), (&expected, &expected));
        }
    }

    /// The URL, the parameters, the headers, the GraphQL query and its variables, and the
    /// headers the request inherits.
    #[test]
    fn a_request_is_filled_everywhere_else_a_name_can_stand() {
        let resolver = resolver(vec![variable("v", "1")]);
        let mut document = RequestDocument {
            url: "https://{{v}}".to_string(),
            params: vec![row("{{v}}", "{{v}}")],
            headers: vec![row("{{v}}", "{{v}}")],
            ..RequestDocument::default()
        };
        document.graphql.query = "{{v}}".to_string();
        document.graphql.variables = "{{v}}".to_string();
        let handed = inherited(row("X-{{v}}", "{{v}}"), RequestAuth::None);

        let (sent, handed) = resolve(&document, &handed, &resolver);

        assert_eq!(sent.url, "https://1");
        assert_eq!(
            (sent.params, sent.headers),
            (vec![row("1", "1")], vec![row("1", "1")])
        );
        assert_eq!(
            (sent.graphql.query.as_str(), sent.graphql.variables.as_str()),
            ("1", "1")
        );
        assert_eq!(handed.headers[0].header, row("X-1", "1"));
    }

    /// What the editor looks for names in: what is sent, and nothing that is not.
    #[test]
    fn a_request_s_texts_are_those_it_sends() {
        let handed = inherited(row("Inh", "i"), bearer("inherited"));
        let mut document = RequestDocument {
            url: "u".to_string(),
            headers: vec![row("Own", "o"), off("Off", "x"), row(" ", "unnamed")],
            body: RequestBody::Json {
                text: "body".to_string(),
            },
            ..RequestDocument::default()
        };
        document.graphql.query = "query".to_string();
        document.graphql.variables = "vars".to_string();

        let http = texts(RequestKind::Http, &document, &handed);
        let graphql = texts(RequestKind::Graphql, &document, &handed);
        let websocket = texts(RequestKind::Websocket, &document, &handed);

        assert_eq!(http, ["u", "Inh", "i", "Own", "o", "inherited", "body"]);
        assert_eq!(
            graphql,
            ["u", "Inh", "i", "Own", "o", "inherited", "query", "vars"]
        );
        assert_eq!(websocket, ["u", "Inh", "i", "Own", "o", "inherited"]);
    }

    /// Each body and each auth gives the texts it sends: a field or a part switched off none.
    #[test]
    fn each_body_and_auth_gives_the_texts_it_sends() {
        let none = inherit(&[]);
        let cases: [(RequestBody, RequestAuth, &[&str]); 6] = [
            (
                RequestBody::Text {
                    text: "t".to_string(),
                },
                RequestAuth::None,
                &["t"],
            ),
            (
                RequestBody::Form {
                    fields: vec![row("k", "v"), off("x", "y")],
                },
                RequestAuth::Basic {
                    username: "u".to_string(),
                    password: "p".to_string(),
                },
                &["u", "p", "k", "v"],
            ),
            (
                RequestBody::Multipart {
                    parts: vec![part("k", "v", true), part("x", "y", false)],
                },
                RequestAuth::ApiKey {
                    name: "n".to_string(),
                    value: "a".to_string(),
                    place: KeyPlace::Header,
                },
                &["n", "a", "k", "v"],
            ),
            (
                RequestBody::Binary {
                    path: "f".to_string(),
                },
                bearer("b"),
                &["b", "f"],
            ),
            (RequestBody::None, RequestAuth::Inherit, &[]),
            (RequestBody::None, RequestAuth::None, &[]),
        ];
        for (body, auth, expected) in cases {
            let document = RequestDocument {
                body,
                auth,
                ..RequestDocument::default()
            };

            let found = texts(RequestKind::Http, &document, &none);

            assert_eq!(&found[1..], expected, "{:?}", document.body);
        }
    }
}
