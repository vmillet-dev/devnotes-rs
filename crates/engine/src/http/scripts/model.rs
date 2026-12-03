//! What crosses between a request, the script host and the prelude: the job a phase runs, and
//! what it leaves behind. Plain data, read and written as JSON on both sides.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::closed_enum::closed_enum;
use crate::http::model::{
    FormPart, HttpMethod, KeyValue, RequestBody, RequestDocument, RequestKind,
};
use crate::http::response::Cookie;

closed_enum! {
    /// Before the request leaves, or once it is answered: the tests run in the second.
    pub enum Phase {
        #[default]
        Before = "before",
        After = "after",
    }
}

closed_enum! {
    pub enum ScriptKind {
        #[default]
        Before = "before",
        After = "after",
        Tests = "tests",
    }
}

closed_enum! {
    /// Who holds a script.
    pub enum ScriptLevel {
        #[default]
        Request = "request",
        Folder = "folder",
        Collection = "collection",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Script {
    /// Chosen by whoever builds the job: what a failure and a test name it by.
    pub id: String,
    pub level: ScriptLevel,
    pub kind: ScriptKind,
    /// The request, folder or collection that holds it.
    pub name: String,
    /// The folder's or the collection's id; `None` for the request's own.
    pub owner: Option<String>,
    pub source: String,
}

/// A row as a script reads it: Postman's `{ key, value, disabled }`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptRow {
    pub key: String,
    pub value: String,
    pub disabled: bool,
    /// `file` for a multipart part sent from a path.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptFile {
    pub src: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptGraphql {
    pub query: String,
    pub variables: String,
}

/// A body by Postman's modes: `none`, `raw` (with its language), `urlencoded`, `formdata`,
/// `file` and `graphql`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptBody {
    pub mode: String,
    pub raw: String,
    pub language: String,
    pub urlencoded: Vec<ScriptRow>,
    pub formdata: Vec<ScriptRow>,
    pub file: ScriptFile,
    pub graphql: ScriptGraphql,
}

/// The request as a script reads and changes it: its own rows, its `{{variables}}` as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<ScriptRow>,
    pub body: ScriptBody,
}

/// What a script changed and Rust cannot send.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RequestFault {
    #[error("The method {0} is not one a request is sent with")]
    Method(String),
}

fn row(key: &str, value: &str, enabled: bool) -> ScriptRow {
    ScriptRow {
        key: key.to_string(),
        value: value.to_string(),
        disabled: !enabled,
        part: None,
    }
}

fn rows_of(rows: &[KeyValue]) -> Vec<ScriptRow> {
    rows.iter()
        .map(|kv| row(&kv.key, &kv.value, kv.enabled))
        .collect()
}

/// The script's rows back as the request's, each keeping the description of the row of its name.
fn key_values(rows: &[ScriptRow], before: &[KeyValue]) -> Vec<KeyValue> {
    rows.iter()
        .map(|row| KeyValue {
            enabled: !row.disabled,
            key: row.key.clone(),
            value: row.value.clone(),
            description: before
                .iter()
                .find(|known| known.key == row.key)
                .map(|known| known.description.clone())
                .unwrap_or_default(),
        })
        .collect()
}

impl ScriptBody {
    fn of(kind: RequestKind, document: &RequestDocument) -> Self {
        let mut body = Self {
            mode: "none".to_string(),
            language: "text".to_string(),
            ..Self::default()
        };
        if kind == RequestKind::Graphql {
            body.mode = "graphql".to_string();
            body.graphql = ScriptGraphql {
                query: document.graphql.query.clone(),
                variables: document.graphql.variables.clone(),
            };
            return body;
        }
        match &document.body {
            RequestBody::None => {}
            RequestBody::Json { text } => {
                body.mode = "raw".to_string();
                body.raw.clone_from(text);
                body.language = "json".to_string();
            }
            RequestBody::Text { text } => {
                body.mode = "raw".to_string();
                body.raw.clone_from(text);
            }
            RequestBody::Form { fields } => {
                body.mode = "urlencoded".to_string();
                body.urlencoded = rows_of(fields);
            }
            RequestBody::Multipart { parts } => {
                body.mode = "formdata".to_string();
                body.formdata = parts
                    .iter()
                    .map(|part| ScriptRow {
                        part: Some(if part.file { "file" } else { "text" }.to_string()),
                        ..row(&part.key, &part.value, part.enabled)
                    })
                    .collect();
            }
            RequestBody::Binary { path } => {
                body.mode = "file".to_string();
                body.file.src.clone_from(path);
            }
        }
        body
    }

    /// The body a request sends for this one; what Rust has no kind for keeps the one it had.
    fn onto(&self, before: &RequestBody) -> RequestBody {
        match self.mode.as_str() {
            "none" => RequestBody::None,
            "raw" if self.language.eq_ignore_ascii_case("json") => RequestBody::Json {
                text: self.raw.clone(),
            },
            "raw" => RequestBody::Text {
                text: self.raw.clone(),
            },
            "urlencoded" => {
                let fields = match before {
                    RequestBody::Form { fields } => fields.as_slice(),
                    _ => &[],
                };
                RequestBody::Form {
                    fields: key_values(&self.urlencoded, fields),
                }
            }
            "formdata" => RequestBody::Multipart {
                parts: self
                    .formdata
                    .iter()
                    .map(|row| FormPart {
                        enabled: !row.disabled,
                        key: row.key.clone(),
                        value: row.value.clone(),
                        file: row.part.as_deref() == Some("file"),
                        description: String::new(),
                    })
                    .collect(),
            },
            "file" => RequestBody::Binary {
                path: self.file.src.clone(),
            },
            _ => before.clone(),
        }
    }
}

impl ScriptRequest {
    #[must_use]
    pub fn of(kind: RequestKind, method: HttpMethod, document: &RequestDocument) -> Self {
        Self {
            method: method.to_string(),
            url: document.url.clone(),
            headers: rows_of(&document.headers),
            body: ScriptBody::of(kind, document),
        }
    }

    /// What the script left, written over the request: its method, URL, headers and body. A
    /// GraphQL request keeps its kind, and takes the query and variables back.
    pub fn onto(
        &self,
        kind: RequestKind,
        document: &mut RequestDocument,
    ) -> Result<HttpMethod, RequestFault> {
        let method = self
            .method
            .trim()
            .to_ascii_uppercase()
            .parse::<HttpMethod>()
            .map_err(|()| RequestFault::Method(self.method.clone()))?;
        document.url.clone_from(&self.url);
        document.headers = key_values(&self.headers, &document.headers);
        if kind == RequestKind::Graphql {
            if self.body.mode == "graphql" {
                document.graphql.query.clone_from(&self.body.graphql.query);
                document
                    .graphql
                    .variables
                    .clone_from(&self.body.graphql.variables);
            }
        } else {
            document.body = self.body.onto(&document.body);
        }
        Ok(method)
    }

    /// A request a script sends by itself, its body by Postman's modes.
    #[must_use]
    pub fn document(&self) -> RequestDocument {
        let mut document = RequestDocument {
            url: self.url.clone(),
            ..RequestDocument::default()
        };
        document.headers = key_values(&self.headers, &[]);
        document.body = self.body.onto(&RequestBody::None);
        document
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptCookie {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub expires: Option<String>,
    pub http_only: bool,
    pub secure: bool,
}

impl From<&Cookie> for ScriptCookie {
    fn from(cookie: &Cookie) -> Self {
        Self {
            name: cookie.name.clone(),
            value: cookie.value.clone(),
            domain: cookie.domain.clone(),
            path: cookie.path.clone(),
            expires: cookie.expires.clone(),
            http_only: cookie.http_only,
            secure: cookie.secure,
        }
    }
}

/// The answer as a script reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptResponse {
    pub code: u16,
    pub reason: String,
    pub headers: Vec<ScriptRow>,
    /// As text, up to what the response pane shows.
    pub body: String,
    pub millis: u32,
    pub size: u32,
    pub cookies: Vec<ScriptCookie>,
}

closed_enum! {
    /// A level of variables, as the prelude names it; `data` is a row of a run's data file.
    pub enum LayerScope {
        #[default]
        Data = "data",
        Request = "request",
        Folder = "folder",
        Collection = "collection",
        Environment = "environment",
        Globals = "globals",
    }
}

/// One level's variables, raw: a script reads `{{other}}` in a value as written.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptLayer {
    pub scope: LayerScope,
    pub from: String,
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptInfo {
    /// From 0.
    pub iteration: u32,
    pub iteration_count: u32,
    pub request_name: String,
    pub request_id: Option<String>,
}

/// One phase of one request: its scripts in the order they run, and what they read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Job {
    pub phase: Phase,
    pub scripts: Vec<Script>,
    pub request: ScriptRequest,
    pub response: Option<ScriptResponse>,
    /// The nearest first: data, request, folders, collection, environment, globals.
    pub layers: Vec<ScriptLayer>,
    /// The active environment's name; `None` with « Aucun », where `env.set` writes the globals.
    pub environment: Option<String>,
    pub cookies: Vec<ScriptCookie>,
    pub info: ScriptInfo,
}

closed_enum! {
    /// Where a script wrote.
    pub enum WriteScope {
        #[default]
        Environment = "environment",
        Globals = "globals",
        Collection = "collection",
        Data = "data",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VariableWrite {
    pub scope: WriteScope,
    pub name: String,
    /// `None` unsets it.
    pub value: Option<String>,
    pub secret: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    pub skipped: bool,
    pub message: Option<String>,
    /// As the prelude writes a value: a text quoted, the rest as JSON.
    pub expected: Option<String>,
    pub actual: Option<String>,
    /// The script it was written in, and the line of the assertion that failed.
    pub script: Option<String>,
    pub line: Option<u32>,
    /// Filled by Rust from the script: whose it is, and the line of code that failed as written.
    pub kind: Option<ScriptKind>,
    pub level: Option<ScriptLevel>,
    pub holder: Option<String>,
    pub owner: Option<String>,
    pub code: Option<String>,
}

impl TestResult {
    /// Placed in the script that wrote it, `scripts` the phase's.
    #[must_use]
    pub fn placed(self, scripts: &[Script]) -> Self {
        let Some(script) = self
            .script
            .as_deref()
            .and_then(|id| scripts.iter().find(|script| script.id == id))
        else {
            return self;
        };
        let code = self.line.and_then(|line| {
            let index = usize::try_from(line).ok()?.checked_sub(1)?;
            script
                .source
                .lines()
                .nth(index)
                .map(|code| code.trim().to_string())
        });
        Self {
            kind: Some(script.kind),
            level: Some(script.level),
            holder: Some(script.name.clone()),
            owner: script.owner.clone(),
            code,
            ..self
        }
    }
}

closed_enum! {
    pub enum FailureKind {
        /// Thrown by the script.
        #[default]
        Error = "error",
        /// It does not read as JavaScript.
        Syntax = "syntax",
        /// Past its time: an endless loop, or a wait that never ends.
        Timeout = "timeout",
        Memory = "memory",
        /// The script host could not be started, or stopped.
        Host = "host",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptFailure {
    pub kind: FailureKind,
    pub script: Option<String>,
    pub line: Option<u32>,
    pub message: String,
}

/// `pm.execution.setNextRequest`: `set` once called, `name` `None` to stop a run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NextRequest {
    pub set: bool,
    pub name: Option<String>,
}

/// What a phase left: the request as changed (before it is sent), the variables written, the
/// tests, why it stopped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Outcome {
    pub request: Option<ScriptRequest>,
    pub writes: Vec<VariableWrite>,
    pub tests: Vec<TestResult>,
    pub failure: Option<ScriptFailure>,
    pub skip: bool,
    pub next: NextRequest,
    /// `pm.variables` as the phase left them: the nearest level the request resolves from.
    pub locals: BTreeMap<String, String>,
}

impl Outcome {
    #[must_use]
    pub fn failed(failure: ScriptFailure) -> Self {
        Self {
            failure: Some(failure),
            ..Self::default()
        }
    }
}

closed_enum! {
    pub enum LogLevel {
        #[default]
        Log = "log",
        Info = "info",
        Debug = "debug",
        Warn = "warn",
        Error = "error",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LogEntry {
    pub level: LogLevel,
    pub text: String,
    pub script: Option<String>,
    /// When the host said it: set on this side, the console's time.
    #[serde(skip)]
    pub at: Option<chrono::DateTime<chrono::Utc>>,
}

/// A script that stopped, as the front names it: what failed, where, and whose script it was.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptStop {
    pub kind: FailureKind,
    pub level: Option<ScriptLevel>,
    pub script: Option<ScriptKind>,
    /// The request, folder or collection that holds it.
    pub name: Option<String>,
    /// The folder's or the collection's id, for « Ouvrir le script ».
    pub owner: Option<String>,
    pub line: Option<u32>,
    pub message: String,
}

impl ScriptStop {
    /// The stop a send refused before it left carries in its error's params.
    #[must_use]
    pub fn of_params(params: &std::collections::BTreeMap<String, String>) -> Self {
        fn parsed<T: std::str::FromStr>(
            params: &std::collections::BTreeMap<String, String>,
            name: &str,
        ) -> Option<T> {
            params.get(name).and_then(|value| value.parse().ok())
        }
        Self {
            kind: parsed(params, "failure").unwrap_or_default(),
            level: parsed(params, "level"),
            script: Some(ScriptKind::Before),
            name: params.get("name").cloned(),
            owner: params.get("owner").cloned(),
            line: parsed(params, "line"),
            message: params.get("message").cloned().unwrap_or_default(),
        }
    }

    /// `scripts` the phase's, which the failure names by id.
    #[must_use]
    pub fn of(failure: &ScriptFailure, scripts: &[Script]) -> Self {
        let script = failure
            .script
            .as_deref()
            .and_then(|id| scripts.iter().find(|script| script.id == id))
            .or_else(|| (scripts.len() == 1).then(|| &scripts[0]));
        Self {
            kind: failure.kind,
            level: script.map(|script| script.level),
            script: script.map(|script| script.kind),
            name: script.map(|script| script.name.clone()),
            owner: script.and_then(|script| script.owner.clone()),
            line: failure.line,
            message: failure.message.clone(),
        }
    }
}

/// Why the scripts kept a request from leaving.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScriptError {
    #[error("A script before the send stopped: {}", .0.message)]
    Stopped(ScriptStop),
    #[error("A script skipped the request")]
    Skipped,
    #[error("A script asked to send the file {0}")]
    File(String),
    #[error("A script set the method {0}, which no request is sent with")]
    Method(String),
    #[error("The scripts made the request a {method} on {environment}, which is protected")]
    Protected {
        method: HttpMethod,
        environment: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Extracted {
    pub path: String,
    pub variable: String,
    /// `false`: the path led nowhere, the variable was left as it was.
    pub found: bool,
}

/// What the scripts after the answer left beside it; what they logged is the console's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScriptsAnswer {
    pub failure: Option<ScriptStop>,
    /// The tests, in the order they ran: kept with the history entry.
    pub tests: Vec<TestResult>,
    /// Each extraction of the request, and whether its path still read.
    pub extracted: Vec<Extracted>,
    /// A script wrote a variable: the environments and the settings are read again.
    pub wrote: bool,
}

/// How many tests a script declares, as its tab counts them: `test(` and `pm.test(`.
#[must_use]
pub fn tests_declared(source: &str) -> usize {
    source
        .match_indices("test")
        .filter(|(at, word)| {
            let before = &source[..*at];
            let after = source[at + word.len()..].trim_start();
            let starts = before
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.'));
            after.starts_with('(') && (starts || before.ends_with("pm."))
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::graphql::GraphqlDocument;

    #[test]
    fn a_tab_counts_the_tests_its_script_declares() {
        for (source, count) in [
            ("", 0),
            ("test('a', () => {});", 1),
            ("pm.test('a', f);\ntest ('b', f);", 2),
            ("test.skip('c');", 0),
            (
                "const latest = 1; env.test('x'); attest(1); _test(1); my9test(1);",
                0,
            ),
            ("test", 0),
        ] {
            assert_eq!(tests_declared(source), count, "{source}");
        }
    }

    fn params(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

    #[test]
    fn a_stop_is_read_back_from_what_its_error_carries() {
        let carried = [
            ("failure", "syntax"),
            ("level", "folder"),
            ("name", "Auth"),
            ("owner", "f1"),
            ("line", "3"),
            ("message", "oops"),
        ];

        let stop = ScriptStop::of_params(&params(&carried));

        let expected = ScriptStop {
            kind: FailureKind::Syntax,
            level: Some(ScriptLevel::Folder),
            script: Some(ScriptKind::Before),
            name: Some("Auth".to_string()),
            owner: Some("f1".to_string()),
            line: Some(3),
            message: "oops".to_string(),
        };
        assert_eq!(stop, expected);
    }

    #[test]
    fn a_stop_read_from_an_error_that_says_little_says_as_little() {
        let stop = ScriptStop::of_params(&params(&[("failure", "unheard of"), ("line", "many")]));

        assert_eq!(
            (stop.kind, stop.level, stop.line),
            (FailureKind::Error, None, None)
        );
        assert_eq!(
            (stop.name, stop.owner, stop.message.as_str()),
            (None, None, "")
        );
    }

    fn script(id: &str, name: &str) -> Script {
        Script {
            id: id.to_string(),
            level: ScriptLevel::Folder,
            kind: ScriptKind::Tests,
            name: name.to_string(),
            owner: Some("f1".to_string()),
            source: "const a = 1;\n   expect(a).toBe(2);  ".to_string(),
        }
    }

    fn failure(script: Option<&str>) -> ScriptFailure {
        ScriptFailure {
            kind: FailureKind::Memory,
            script: script.map(str::to_string),
            line: Some(2),
            message: "boom".to_string(),
        }
    }

    #[test]
    fn a_stop_names_the_script_its_failure_names() {
        let stop = ScriptStop::of(
            &failure(Some("s2")),
            &[script("s1", "First"), script("s2", "Second")],
        );

        assert_eq!(
            (stop.kind, stop.line, stop.message.as_str()),
            (FailureKind::Memory, Some(2), "boom")
        );
        assert_eq!(
            (stop.level, stop.script),
            (Some(ScriptLevel::Folder), Some(ScriptKind::Tests))
        );
        assert_eq!(
            (stop.name.as_deref(), stop.owner.as_deref()),
            (Some("Second"), Some("f1"))
        );
    }

    /// A timeout names no script: with one alone to blame it is that one, with several none.
    #[test]
    fn a_stop_of_no_named_script_is_the_only_one_there_is() {
        let one = ScriptStop::of(&failure(None), &[script("s1", "First")]);
        let several = ScriptStop::of(
            &failure(Some("gone")),
            &[script("s1", "First"), script("s2", "Second")],
        );

        assert_eq!(one.name.as_deref(), Some("First"));
        assert_eq!((several.name, several.level), (None, None));
    }

    #[test]
    fn a_test_is_placed_in_the_script_that_wrote_it_with_its_line_of_code() {
        let test = TestResult {
            script: Some("s1".to_string()),
            line: Some(2),
            ..TestResult::default()
        };

        let placed = test.placed(&[script("s0", "Other"), script("s1", "Auth")]);

        assert_eq!(
            (placed.kind, placed.level),
            (Some(ScriptKind::Tests), Some(ScriptLevel::Folder))
        );
        assert_eq!(
            (placed.holder.as_deref(), placed.owner.as_deref()),
            (Some("Auth"), Some("f1"))
        );
        assert_eq!(placed.code.as_deref(), Some("expect(a).toBe(2);"));
    }

    #[test]
    fn a_test_of_no_known_script_or_line_stays_without_its_code() {
        let on = |script: &str, line: Option<u32>| TestResult {
            script: Some(script.to_string()),
            line,
            ..TestResult::default()
        };
        let scripts = [script("s1", "Auth")];

        for line in [None, Some(0), Some(9)] {
            let placed = on("s1", line).placed(&scripts);
            assert_eq!(
                (placed.holder.as_deref(), placed.code),
                (Some("Auth"), None),
                "{line:?}"
            );
        }
        assert_eq!(on("gone", Some(2)).placed(&scripts), on("gone", Some(2)));
        assert_eq!(
            TestResult::default().placed(&scripts),
            TestResult::default()
        );
    }

    fn header(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            description: format!("about {key}"),
            ..KeyValue::default()
        }
    }

    fn handed(document: &RequestDocument) -> ScriptRequest {
        ScriptRequest::of(RequestKind::Http, HttpMethod::Post, document)
    }

    #[test]
    fn what_a_script_changed_is_what_the_request_sends() {
        let mut document = RequestDocument {
            url: "{{baseUrl}}/pay".to_string(),
            ..RequestDocument::default()
        };
        let mut request = handed(&document);
        request.method = " put ".to_string();
        request.url.push_str("?retry=1");
        request.headers.push(row("X-Signature", "3f9a", true));
        request.headers.push(row("X-Off", "1", false));

        let method = request.onto(RequestKind::Http, &mut document).unwrap();

        assert_eq!(
            (method, document.url.as_str()),
            (HttpMethod::Put, "{{baseUrl}}/pay?retry=1")
        );
        let sent: Vec<_> = document
            .headers
            .iter()
            .map(|row| (row.key.as_str(), row.value.as_str(), row.enabled))
            .collect();
        assert_eq!(sent, [("X-Signature", "3f9a", true), ("X-Off", "1", false)]);
    }

    /// A script's rows have no description: each keeps the one of the row of its name.
    #[test]
    fn a_row_a_script_hands_back_keeps_its_description() {
        let mut document = RequestDocument {
            headers: vec![header("Accept", "application/json")],
            body: RequestBody::Form {
                fields: vec![header("q", "1")],
            },
            ..RequestDocument::default()
        };
        let mut request = handed(&document);
        request.headers[0].value = "text/csv".to_string();
        request.body.urlencoded.push(row("new", "2", true));

        request.onto(RequestKind::Http, &mut document).unwrap();

        assert_eq!(
            (
                document.headers[0].value.as_str(),
                document.headers[0].description.as_str()
            ),
            ("text/csv", "about Accept")
        );
        let RequestBody::Form { fields } = &document.body else {
            panic!("no form")
        };
        let described: Vec<_> = fields.iter().map(|row| row.description.as_str()).collect();
        assert_eq!(described, ["about q", ""]);
    }

    #[test]
    fn a_method_rust_does_not_send_is_refused_by_its_name_and_changes_nothing() {
        let mut document = RequestDocument {
            url: "https://shop.test".to_string(),
            ..RequestDocument::default()
        };
        let mut request = handed(&document);
        request.method = "PURGE".to_string();
        request.url = "https://other.test".to_string();

        let refused = request.onto(RequestKind::Http, &mut document);

        assert_eq!(refused, Err(RequestFault::Method("PURGE".to_string())));
        assert_eq!(document.url, "https://shop.test");
    }

    /// Each body by the mode a Postman script knows it by, then back as it was.
    #[test]
    fn every_body_reads_by_its_postman_mode_and_back() {
        let text = |text: &str| text.to_string();
        let part = |key: &str, file: bool| FormPart {
            key: key.to_string(),
            value: "/tmp/a.png".to_string(),
            file,
            ..FormPart::default()
        };
        for (body, mode, language) in [
            (RequestBody::None, "none", "text"),
            (
                RequestBody::Text {
                    text: text("hello"),
                },
                "raw",
                "text",
            ),
            (RequestBody::Json { text: text("{}") }, "raw", "json"),
            (
                RequestBody::Form {
                    fields: vec![header("q", "1")],
                },
                "urlencoded",
                "text",
            ),
            (
                RequestBody::Multipart {
                    parts: vec![part("file", true), part("text", false)],
                },
                "formdata",
                "text",
            ),
            (
                RequestBody::Binary {
                    path: text("/tmp/a.bin"),
                },
                "file",
                "text",
            ),
        ] {
            let mut document = RequestDocument {
                body: body.clone(),
                ..RequestDocument::default()
            };
            let request = handed(&document);
            assert_eq!(
                (request.body.mode.as_str(), request.body.language.as_str()),
                (mode, language)
            );

            request.onto(RequestKind::Http, &mut document).unwrap();

            assert_eq!(document.body, body);
        }
    }

    #[test]
    fn a_body_of_a_mode_rust_has_no_kind_for_stays_the_one_it_was() {
        let mut document = RequestDocument {
            body: RequestBody::Text {
                text: "kept".to_string(),
            },
            ..RequestDocument::default()
        };
        let mut request = handed(&document);
        request.body.mode = "graphql".to_string();

        request.onto(RequestKind::Http, &mut document).unwrap();

        assert_eq!(
            document.body,
            RequestBody::Text {
                text: "kept".to_string()
            }
        );
    }

    fn graphql() -> RequestDocument {
        RequestDocument {
            graphql: GraphqlDocument {
                query: "{ me { id } }".to_string(),
                variables: "{}".to_string(),
                ..GraphqlDocument::default()
            },
            ..RequestDocument::default()
        }
    }

    #[test]
    fn a_graphql_request_hands_its_query_and_takes_it_back() {
        let mut document = graphql();
        let mut request = ScriptRequest::of(RequestKind::Graphql, HttpMethod::Post, &document);
        assert_eq!(request.body.mode, "graphql");
        let handed = &request.body.graphql;
        assert_eq!(
            (handed.query.as_str(), handed.variables.as_str()),
            ("{ me { id } }", "{}")
        );
        request.body.graphql.query = "{ me { name } }".to_string();
        request.body.graphql.variables = "{\"a\":1}".to_string();

        request.onto(RequestKind::Graphql, &mut document).unwrap();

        assert_eq!(
            (
                document.graphql.query.as_str(),
                document.graphql.variables.as_str()
            ),
            ("{ me { name } }", "{\"a\":1}")
        );
    }

    #[test]
    fn a_graphql_request_given_another_body_keeps_its_kind() {
        let mut document = graphql();
        let mut request = ScriptRequest::of(RequestKind::Graphql, HttpMethod::Post, &document);
        request.body.mode = "raw".to_string();
        request.body.raw = "x".to_string();
        request.body.graphql.query = "{ other }".to_string();

        request.onto(RequestKind::Graphql, &mut document).unwrap();

        assert_eq!(document, graphql());
    }

    #[test]
    fn a_request_a_script_sends_by_itself_is_made_of_its_url_headers_and_body() {
        let request = ScriptRequest {
            method: "POST".to_string(),
            url: "https://auth.test/login".to_string(),
            headers: vec![row("X-Trace", "1", true)],
            body: ScriptBody {
                mode: "raw".to_string(),
                raw: "{}".to_string(),
                language: "JSON".to_string(),
                ..ScriptBody::default()
            },
        };

        let document = request.document();

        assert_eq!(document.url, "https://auth.test/login");
        assert_eq!(
            (
                document.headers[0].key.as_str(),
                document.headers[0].value.as_str()
            ),
            ("X-Trace", "1")
        );
        assert_eq!(
            document.body,
            RequestBody::Json {
                text: "{}".to_string()
            }
        );
    }

    #[test]
    fn a_cookie_an_answer_set_reaches_a_script_whole() {
        let cookie = Cookie {
            name: "sid".to_string(),
            value: "1".to_string(),
            domain: Some("shop.test".to_string()),
            path: Some("/a".to_string()),
            expires: Some("Wed, 21 Oct 2026 07:28:00 GMT".to_string()),
            http_only: true,
            secure: true,
            ..Cookie::default()
        };

        let read = ScriptCookie::from(&cookie);

        assert_eq!(
            (read.name, read.value, read.domain, read.path),
            (cookie.name, cookie.value, cookie.domain, cookie.path)
        );
        assert_eq!(
            (read.expires, read.http_only, read.secure),
            (cookie.expires, true, true)
        );
    }
}
