//! A collection or a folder run: its requests one after the other, over iterations or the rows
//! of a data file, each sent as a send is — scripts, tests, extractions — but written in no
//! history. What a run is told and what it says back; the loop is the command's.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use super::model::{
    HttpItem, HttpItemKind, HttpMethod, HttpNode, HttpRequest, HttpTree, RequestKind, RunEntry,
};
use super::scripts::model::{ScriptStop, TestResult};
use super::send::SentResponse;
use crate::error::{AppError, ErrorCode, FileContext};

/// The rows of a data file, each an iteration; its columns are `pm.iterationData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunData {
    pub columns: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
}

/// The most a run's data file may weigh: past it, it is refused before it is read.
pub const RUN_DATA_LIMIT: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DataFault {
    #[error("The file reads as neither a CSV with a header nor a JSON array of objects")]
    Unreadable,
    #[error("The file holds no row")]
    Empty,
    #[error("The file is past the size a run reads")]
    TooLarge,
}

/// The file at `path`, read where it lies.
pub fn read_file(path: &str) -> Result<RunData, AppError> {
    let size = std::fs::metadata(path).context(path)?.len();
    if size > RUN_DATA_LIMIT {
        return Err(DataFault::TooLarge.into());
    }
    let text = std::fs::read_to_string(path).context(path)?;
    read_data(&text).map_err(AppError::from)
}

/// A CSV with its header, or a JSON array of objects: what the file's text reads as.
pub fn read_data(text: &str) -> Result<RunData, DataFault> {
    let text = text.trim_start_matches('\u{feff}');
    let data = if text.trim_start().starts_with('[') {
        from_json(text)?
    } else {
        from_csv(text)?
    };
    if data.rows.is_empty() {
        return Err(DataFault::Empty);
    }
    Ok(data)
}

fn from_json(text: &str) -> Result<RunData, DataFault> {
    let rows: Vec<serde_json::Map<String, serde_json::Value>> =
        serde_json::from_str(text).map_err(|_| DataFault::Unreadable)?;
    let mut columns: Vec<String> = Vec::new();
    let rows = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|(key, value)| {
                    if !columns.contains(&key) {
                        columns.push(key.clone());
                    }
                    let value = match value {
                        serde_json::Value::String(text) => text,
                        other => other.to_string(),
                    };
                    (key, value)
                })
                .collect()
        })
        .collect();
    Ok(RunData { columns, rows })
}

/// RFC 4180: a field between quotes holds commas, line breaks and doubled quotes.
fn records(text: &str) -> Result<Vec<Vec<String>>, DataFault> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            (true, '"') => quoted = false,
            (false, '"') if field.is_empty() => quoted = true,
            (false, ',') => record.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => {
                record.push(std::mem::take(&mut field));
                records.push(std::mem::take(&mut record));
            }
            (_, c) => field.push(c),
        }
    }
    if quoted {
        return Err(DataFault::Unreadable);
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    records.retain(|record| record.iter().any(|field| !field.trim().is_empty()));
    Ok(records)
}

fn from_csv(text: &str) -> Result<RunData, DataFault> {
    let records = records(text)?;
    // One line, one field with a space in it: a sentence, not a header waiting for its rows.
    if let [only] = records.as_slice()
        && let [field] = only.as_slice()
        && field.trim().contains(char::is_whitespace)
    {
        return Err(DataFault::Unreadable);
    }
    let mut records = records.into_iter();
    let columns: Vec<String> = records
        .next()
        .ok_or(DataFault::Empty)?
        .into_iter()
        .map(|column| column.trim().to_string())
        .collect();
    if columns.iter().all(String::is_empty) {
        return Err(DataFault::Unreadable);
    }
    let rows = records
        .map(|record| {
            columns
                .iter()
                .zip(record.into_iter().chain(std::iter::repeat(String::new())))
                .filter(|(column, _)| !column.is_empty())
                .map(|(column, value)| (column.clone(), value))
                .collect()
        })
        .collect();
    Ok(RunData { columns, rows })
}

/// What a run is asked to do: its switches are the runner's checkboxes, each its own.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
pub struct RunRequest {
    /// Chosen by the front: what its events and « Annuler » name it by.
    pub id: String,
    /// The collection or the folder run.
    pub item: HttpItem,
    /// Its requests in the order they run, those left out absent.
    pub order: Vec<String>,
    pub iterations: u32,
    pub delay_ms: u32,
    /// An iteration a row, over `iterations`.
    pub data: Option<RunData>,
    pub stop_on_failure: bool,
    /// What the scripts and the extractions write is kept; otherwise for the run alone.
    pub keep_variables: bool,
    /// Each answer kept in the report, for the session.
    pub keep_responses: bool,
    pub environment_id: Option<String>,
    /// The one yes a protected environment asked for before the run.
    pub confirmed: bool,
}

/// An error as its code and the values its sentence states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunError {
    pub code: ErrorCode,
    pub params: BTreeMap<String, String>,
}

/// One request of one iteration, once it ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResult {
    pub iteration: u32,
    pub request_id: String,
    pub name: String,
    /// The folders it sits in, under the item run.
    pub path: Vec<String>,
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub status: Option<u16>,
    pub reason: String,
    pub millis: u32,
    pub tests: Vec<TestResult>,
    /// What kept it from an answer.
    pub error: Option<RunError>,
    pub stop: Option<ScriptStop>,
    /// `pm.execution.skipRequest()`: not sent, not failed.
    pub skipped: bool,
    pub response: Option<SentResponse>,
}

impl RunResult {
    /// No answer, a script that stopped, or a test that failed.
    #[must_use]
    pub fn failed(&self) -> bool {
        !self.skipped
            && (self.error.is_some()
                || self.stop.is_some()
                || self.tests.iter().any(|test| !test.passed && !test.skipped))
    }
}

/// What a report sums up: the requests that failed of those that ended, the tests that passed
/// of those that ran.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunSummary {
    pub failures: u32,
    pub requests: u32,
    pub passed: u32,
    pub tests: u32,
}

impl RunSummary {
    #[must_use]
    pub fn of(results: &[RunResult]) -> Self {
        let count = |held: usize| u32::try_from(held).unwrap_or(u32::MAX);
        let ran = || {
            results
                .iter()
                .flat_map(|result| &result.tests)
                .filter(|test| !test.skipped)
        };
        Self {
            failures: count(results.iter().filter(|result| result.failed()).count()),
            requests: count(results.len()),
            passed: count(ran().filter(|test| test.passed).count()),
            tests: count(ran().count()),
        }
    }
}

/// The run a send belongs to: its sends are named `run:<id>#<iteration>.<step>`.
#[must_use]
pub fn run_of(send_id: &str) -> Option<&str> {
    send_id.strip_prefix("run:")?.split('#').next()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStep {
    /// A request is about to leave: the progress line says which.
    Started {
        iteration: u32,
        index: u32,
        name: String,
    },
    Ended {
        result: Box<RunResult>,
    },
    /// The run is over: ran to its end, stopped at a failure or by a script, cancelled, or
    /// `capped` at [`MAX_STEPS`] in one iteration.
    Finished {
        cancelled: bool,
        millis: u32,
        capped: bool,
    },
}

/// Requests one iteration sends at most: a script that names its own request again would
/// otherwise loop until « Cancel », keeping a result a step.
pub const MAX_STEPS: u32 = 1_000;

/// Whether the run stops here rather than send the next request it was pointed to.
pub(crate) fn capped(steps: u32, next: Option<usize>) -> bool {
    next.is_some() && steps >= MAX_STEPS
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEvent {
    pub id: String,
    pub step: RunStep,
}

/// A request under the item run, in the tree's order: its id, its name, and the folders between.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub id: String,
    pub name: String,
    pub path: Vec<String>,
}

/// Each request under `item`, in the tree's order.
#[must_use]
pub fn placed_under(tree: &HttpTree, item: &HttpItem) -> Vec<Placed> {
    fn walk(nodes: &[HttpNode], path: &[String], out: &mut Vec<Placed>) {
        for node in nodes {
            match node {
                HttpNode::Request { request } => out.push(Placed {
                    id: request.id.clone(),
                    name: request.name.clone(),
                    path: path.to_vec(),
                }),
                HttpNode::Folder { folder, children } => {
                    let mut deeper = path.to_vec();
                    deeper.push(folder.name.clone());
                    walk(children, &deeper, out);
                }
            }
        }
    }
    fn find<'a>(nodes: &'a [HttpNode], id: &str) -> Option<&'a [HttpNode]> {
        nodes.iter().find_map(|node| match node {
            HttpNode::Folder { folder, children } if folder.id == id => Some(children.as_slice()),
            HttpNode::Folder { children, .. } => find(children, id),
            HttpNode::Request { .. } => None,
        })
    }
    let mut out = Vec::new();
    for collection in &tree.collections {
        let children = match item.kind {
            HttpItemKind::Collection if collection.collection.id == item.id => {
                Some(collection.children.as_slice())
            }
            HttpItemKind::Folder => find(&collection.children, &item.id),
            _ => None,
        };
        if let Some(children) = children {
            walk(children, &[], &mut out);
        }
    }
    out
}

/// The order a run takes: the one last arranged, less the requests gone since, then those added
/// since in the tree's order, each run.
#[must_use]
pub fn run_order(saved: &[RunEntry], placed: &[Placed]) -> Vec<RunEntry> {
    let here = |id: &str| placed.iter().any(|request| request.id == id);
    let mut order: Vec<RunEntry> = Vec::with_capacity(placed.len());
    for entry in saved {
        if here(&entry.id) && !order.iter().any(|kept| kept.id == entry.id) {
            order.push(entry.clone());
        }
    }
    for request in placed {
        if !order.iter().any(|kept| kept.id == request.id) {
            order.push(RunEntry {
                id: request.id.clone(),
                enabled: true,
            });
        }
    }
    order
}

/// What a request of a run ended as.
#[must_use]
pub fn result_of(
    iteration: u32,
    request: &HttpRequest,
    path: Vec<String>,
    answer: Result<SentResponse, AppError>,
    keep_response: bool,
) -> RunResult {
    let mut result = RunResult {
        iteration,
        request_id: request.id.clone(),
        name: request.name.clone(),
        path,
        kind: request.kind,
        method: request.method,
        status: None,
        reason: String::new(),
        millis: 0,
        tests: Vec::new(),
        error: None,
        stop: None,
        skipped: false,
        response: None,
    };
    match answer {
        Ok(response) => {
            result.status = Some(response.status);
            result.reason.clone_from(&response.reason);
            result.millis = response.millis;
            result.tests.clone_from(&response.scripts.tests);
            result.stop.clone_from(&response.scripts.failure);
            result.response = keep_response.then_some(response);
        }
        Err(error) if error.code == ErrorCode::HttpScriptSkipped => result.skipped = true,
        Err(error) => {
            result.error = Some(RunError {
                code: error.code,
                params: error.params,
            });
        }
    }
    result
}

/// A request of the order that is no longer in the library when its turn comes.
#[must_use]
pub fn gone(iteration: u32, placed: &Placed, error: AppError) -> RunResult {
    RunResult {
        iteration,
        request_id: placed.id.clone(),
        name: placed.name.clone(),
        path: placed.path.clone(),
        kind: RequestKind::Http,
        method: HttpMethod::Get,
        status: None,
        reason: String::new(),
        millis: 0,
        tests: Vec::new(),
        error: Some(RunError {
            code: error.code,
            params: error.params,
        }),
        stop: None,
        skipped: false,
        response: None,
    }
}

/// The runs under way, by id: whether « Annuler » was asked, and the send each is at.
#[derive(Default)]
pub struct Runs {
    running: Mutex<HashMap<String, (bool, Option<String>)>>,
}

impl Runs {
    pub fn start(&self, id: &str) {
        if let Ok(mut running) = self.running.lock() {
            running.insert(id.to_string(), (false, None));
        }
    }

    /// The send it is at, which « Annuler » cancels too.
    pub fn at(&self, id: &str, send: &str) {
        if let Ok(mut running) = self.running.lock()
            && let Some((_, at)) = running.get_mut(id)
        {
            *at = Some(send.to_string());
        }
    }

    #[must_use]
    pub fn cancelled(&self, id: &str) -> bool {
        self.running
            .lock()
            .ok()
            .and_then(|running| running.get(id).map(|(cancelled, _)| *cancelled))
            .unwrap_or(true)
    }

    /// The send to cancel with it; `None` when no run of that id is under way.
    pub fn cancel(&self, id: &str) -> Option<Option<String>> {
        let mut running = self.running.lock().ok()?;
        let (cancelled, at) = running.get_mut(id)?;
        *cancelled = true;
        Some(at.clone())
    }

    pub fn cancel_all(&self) {
        if let Ok(mut running) = self.running.lock() {
            running
                .values_mut()
                .for_each(|(cancelled, _)| *cancelled = true);
        }
    }

    pub fn finish(&self, id: &str) {
        if let Ok(mut running) = self.running.lock() {
            running.remove(id);
        }
    }
}

/// `pm.execution.setNextRequest`: the request named, or `null` to end the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    To(String),
    End,
}

/// Where a run goes after a request: on, to the request a script named, or to its end.
#[must_use]
pub fn next_index(order: &[Placed], at: usize, next: Option<&Next>) -> Option<usize> {
    match next {
        None => (at + 1 < order.len()).then_some(at + 1),
        Some(Next::End) => None,
        Some(Next::To(name)) => order.iter().position(|placed| &placed.name == name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::{
        HttpCollection, HttpCollectionNode, HttpFolder, HttpRequestSummary, RequestDocument,
    };
    use crate::http::scripts::model::ScriptsAnswer;
    use crate::notes::language::Language;

    fn columns(data: &RunData) -> Vec<&str> {
        data.columns.iter().map(String::as_str).collect()
    }

    fn row(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect()
    }

    /// A JSON array of objects: its keys in the order first met, a text as it is and the rest
    /// as JSON; a byte-order mark before it is no reason to refuse it.
    #[test]
    fn a_json_array_of_objects_is_read_a_row_an_object() {
        let data = read_data(
            "\u{feff}  [{\"user\":\"ada\",\"age\":36},{\"admin\":true,\"user\":\"bob\"}]",
        )
        .unwrap();

        assert_eq!(columns(&data), ["user", "age", "admin"]);
        assert_eq!(
            data.rows,
            [
                row(&[("user", "ada"), ("age", "36")]),
                row(&[("admin", "true"), ("user", "bob")])
            ]
        );
    }

    /// RFC 4180: a quoted field holds commas, line breaks and doubled quotes; a short row ends
    /// on empty values, an unnamed column is left out, blank lines and CRs are nothing.
    #[test]
    fn a_csv_with_its_header_is_read_a_row_a_line() {
        let data =
            read_data("user , note,,age\r\nada,\"a, \"\"quoted\"\"\nnote\",x,36\r\n\r\nbob\n")
                .unwrap();

        assert_eq!(columns(&data), ["user", "note", "", "age"]);
        assert_eq!(
            data.rows,
            [
                row(&[
                    ("user", "ada"),
                    ("note", "a, \"quoted\"\nnote"),
                    ("age", "36")
                ]),
                row(&[("user", "bob"), ("note", ""), ("age", "")]),
            ]
        );
    }

    /// What reads as neither — a quote left open, a sentence alone, a JSON
    /// that is no array of objects — is said so; a file of no row is said empty, a line of commas being blank.
    #[test]
    fn a_file_that_reads_as_no_data_is_refused_for_what_it_is() {
        for (text, fault) in [
            ("user\n\"ada", DataFault::Unreadable),
            ("just a sentence here", DataFault::Unreadable),
            (",,\nx,y", DataFault::Empty),
            ("[1, 2]", DataFault::Unreadable),
            ("[{\"a\":", DataFault::Unreadable),
            ("user,age\n", DataFault::Empty),
            ("[]", DataFault::Empty),
            ("", DataFault::Empty),
        ] {
            assert_eq!(read_data(text), Err(fault), "{text:?}");
        }
        // A lone word is a header waiting for its rows, not a sentence.
        assert_eq!(read_data("token"), Err(DataFault::Empty));
    }

    /// Read where it lies; past the size a run reads, refused before it is read.
    #[test]
    fn a_data_file_is_read_from_disk_up_to_its_limit() {
        let scratch = tempfile::tempdir().unwrap();
        let path = scratch.path().join("users.csv");
        std::fs::write(&path, "user\nada\n").unwrap();
        let missing = scratch.path().join("missing.csv");

        let data = read_file(path.to_str().unwrap()).unwrap();

        assert_eq!(data.rows, [row(&[("user", "ada")])]);
        assert_eq!(
            read_file(missing.to_str().unwrap()).unwrap_err().code,
            ErrorCode::FileAccess
        );
    }

    /// A data file past the cap is refused before it is read whole (a defect once met).
    #[test]
    fn a_data_file_past_the_cap_is_refused_unread() {
        let scratch = tempfile::tempdir().unwrap();
        let path = scratch.path().join("rows.csv");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(RUN_DATA_LIMIT + 1).unwrap();

        let refused = read_file(path.to_str().unwrap()).unwrap_err();

        assert_eq!(refused.params["fault"], "tooLarge");
    }

    fn folder(id: &str, name: &str, children: Vec<HttpNode>) -> HttpNode {
        HttpNode::Folder {
            folder: HttpFolder {
                id: id.to_string(),
                collection_id: "c-1".to_string(),
                parent_id: None,
                name: name.to_string(),
                position: 0,
            },
            children,
        }
    }

    fn request(id: &str) -> HttpNode {
        HttpNode::Request {
            request: HttpRequestSummary {
                id: id.to_string(),
                collection_id: "c-1".to_string(),
                folder_id: None,
                name: id.to_uppercase(),
                kind: RequestKind::Http,
                method: HttpMethod::Get,
                position: 0,
            },
        }
    }

    fn tree() -> HttpTree {
        let at = crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap();
        let collection = |id: &str, children| HttpCollectionNode {
            collection: HttpCollection {
                id: id.to_string(),
                name: id.to_string(),
                position: 0,
                created_at: at,
            },
            children,
        };
        HttpTree {
            collections: vec![
                collection(
                    "c-1",
                    vec![
                        request("a"),
                        folder(
                            "f-1",
                            "Auth",
                            vec![request("b"), folder("f-2", "Deep", vec![request("c")])],
                        ),
                        request("d"),
                    ],
                ),
                collection("c-2", vec![request("other")]),
            ],
        }
    }

    fn placed(item: HttpItemKind, id: &str) -> Vec<(String, Vec<String>)> {
        placed_under(
            &tree(),
            &HttpItem {
                kind: item,
                id: id.to_string(),
            },
        )
        .into_iter()
        .map(|placed| (placed.id, placed.path))
        .collect()
    }

    /// Each request under a collection or a folder, in the tree's order, with the folders
    /// between; another collection's never, and a request is nothing to run under.
    #[test]
    fn the_requests_under_an_item_are_found_in_the_tree_s_order() {
        let path = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();

        assert_eq!(
            placed(HttpItemKind::Collection, "c-1"),
            [
                ("a".to_string(), path(&[])),
                ("b".to_string(), path(&["Auth"])),
                ("c".to_string(), path(&["Auth", "Deep"])),
                ("d".to_string(), path(&[])),
            ]
        );
        assert_eq!(
            placed(HttpItemKind::Folder, "f-2"),
            [("c".to_string(), path(&[]))]
        );
        assert!(placed(HttpItemKind::Folder, "missing").is_empty());
        assert!(placed(HttpItemKind::Request, "a").is_empty());
    }

    fn entry(id: &str, enabled: bool) -> RunEntry {
        RunEntry {
            id: id.to_string(),
            enabled,
        }
    }

    /// The order last arranged, less what went since and once each, then what was added since
    /// in the tree's order, switched on.
    #[test]
    fn a_run_takes_the_order_last_arranged_and_what_came_since() {
        let here: Vec<Placed> = placed_under(
            &tree(),
            &HttpItem {
                kind: HttpItemKind::Collection,
                id: "c-1".to_string(),
            },
        );
        let saved = [
            entry("d", false),
            entry("gone", true),
            entry("b", true),
            entry("d", true),
        ];

        let order = run_order(&saved, &here);

        assert_eq!(
            order,
            [
                entry("d", false),
                entry("b", true),
                entry("a", true),
                entry("c", true)
            ]
        );
    }

    /// `run:<id>#<iteration>.<step>` belongs to its run; any other send to none.
    #[test]
    fn a_send_says_the_run_it_belongs_to() {
        assert_eq!(run_of("run:r-1#2.3"), Some("r-1"));
        assert_eq!(run_of("run:r-1"), Some("r-1"));
        assert_eq!(run_of("send-7"), None);
    }

    fn held(name: &str) -> HttpRequest {
        let at = crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap();
        HttpRequest {
            id: name.to_lowercase(),
            collection_id: "c-1".to_string(),
            folder_id: None,
            name: name.to_string(),
            kind: RequestKind::Graphql,
            method: HttpMethod::Post,
            document: RequestDocument::default(),
            created_at: at,
            updated_at: at,
        }
    }

    fn answer(tests: Vec<TestResult>, failure: Option<ScriptStop>) -> SentResponse {
        SentResponse {
            status: 201,
            reason: "Created".to_string(),
            millis: 42,
            size: 3,
            url: String::new(),
            headers: Vec::new(),
            body: String::new(),
            binary: false,
            cut: false,
            incomplete: false,
            redirects: Vec::new(),
            language: Language::Txt,
            pretty: None,
            cookies: Vec::new(),
            exchange: crate::http::send::Exchange {
                method: HttpMethod::Post,
                url: String::new(),
                headers: Vec::new(),
                body: crate::http::send::SentBody::None,
            },
            graphql: None,
            scripts: ScriptsAnswer {
                failure,
                tests,
                ..ScriptsAnswer::default()
            },
        }
    }

    fn test(name: &str, passed: bool, skipped: bool) -> TestResult {
        TestResult {
            name: name.to_string(),
            passed,
            skipped,
            ..TestResult::default()
        }
    }

    /// An answer's status, time, tests and stop, its body kept only when asked; a skip is not a
    /// failure; another error is kept as its code and what it states.
    #[test]
    fn a_request_of_a_run_ends_as_its_answer_says() {
        let stop = ScriptStop {
            message: "boom".to_string(),
            ..ScriptStop::default()
        };
        let answered = result_of(
            2,
            &held("Login"),
            vec!["Auth".to_string()],
            Ok(answer(vec![test("ok", true, false)], Some(stop.clone()))),
            false,
        );
        let kept = result_of(
            1,
            &held("Login"),
            Vec::new(),
            Ok(answer(Vec::new(), None)),
            true,
        );
        let skipped = result_of(
            1,
            &held("Login"),
            Vec::new(),
            Err(AppError::new(ErrorCode::HttpScriptSkipped, String::new())),
            true,
        );
        let failed = result_of(
            1,
            &held("Login"),
            Vec::new(),
            Err(AppError::with(
                ErrorCode::HttpTimeout,
                String::new(),
                "delay",
                "30 s",
            )),
            true,
        );

        assert_eq!(
            (
                answered.iteration,
                answered.request_id.as_str(),
                answered.name.as_str()
            ),
            (2, "login", "Login")
        );
        assert_eq!(
            (answered.kind, answered.method, answered.path.as_slice()),
            (
                RequestKind::Graphql,
                HttpMethod::Post,
                ["Auth".to_string()].as_slice()
            )
        );
        assert_eq!(
            (answered.status, answered.reason.as_str(), answered.millis),
            (Some(201), "Created", 42)
        );
        assert_eq!(
            (answered.tests.len(), answered.stop, answered.response),
            (1, Some(stop), None)
        );
        assert!(kept.response.is_some());
        assert!(skipped.skipped && skipped.error.is_none() && !skipped.failed());
        assert_eq!(
            failed.error,
            Some(RunError {
                code: ErrorCode::HttpTimeout,
                params: BTreeMap::from([("delay".to_string(), "30 s".to_string())])
            })
        );
    }

    /// No answer, a script that stopped, or a test that failed; a test skipped is no failure, and
    /// a request skipped fails nothing.
    #[test]
    fn a_result_fails_by_its_error_its_stop_or_a_test() {
        let base = result_of(
            1,
            &held("A"),
            Vec::new(),
            Ok(answer(
                vec![test("ok", true, false), test("later", false, true)],
                None,
            )),
            false,
        );
        let failing_test = RunResult {
            tests: vec![test("bad", false, false)],
            ..base.clone()
        };
        let stopped = RunResult {
            stop: Some(ScriptStop::default()),
            ..base.clone()
        };
        let errored = RunResult {
            error: Some(RunError {
                code: ErrorCode::HttpTimeout,
                params: BTreeMap::new(),
            }),
            ..base.clone()
        };
        let skipped = RunResult {
            skipped: true,
            ..failing_test.clone()
        };

        assert!(!base.failed());
        assert!(failing_test.failed() && stopped.failed() && errored.failed());
        assert!(!skipped.failed());
    }

    /// The requests that failed of those that ended, the tests that passed of those that ran.
    #[test]
    fn a_report_sums_up_its_failures_and_its_tests() {
        let base = result_of(
            1,
            &held("A"),
            Vec::new(),
            Ok(answer(
                vec![
                    test("a", true, false),
                    test("b", false, false),
                    test("c", false, true),
                ],
                None,
            )),
            false,
        );
        let clean = RunResult {
            tests: vec![test("d", true, false)],
            ..base.clone()
        };

        let summary = RunSummary::of(&[base, clean]);

        assert_eq!(
            summary,
            RunSummary {
                failures: 1,
                requests: 2,
                passed: 2,
                tests: 3
            }
        );
        assert_eq!(RunSummary::of(&[]), RunSummary::default());
    }

    /// A request gone when its turn comes ends as the error that says so, under its place.
    #[test]
    fn a_request_gone_since_ends_as_its_error() {
        let placed = Placed {
            id: "r-9".to_string(),
            name: "Gone".to_string(),
            path: vec!["Auth".to_string()],
        };

        let result = gone(
            3,
            &placed,
            AppError::with(ErrorCode::HttpItemNotFound, String::new(), "id", "r-9"),
        );

        assert_eq!(
            (
                result.iteration,
                result.request_id.as_str(),
                result.name.as_str()
            ),
            (3, "r-9", "Gone")
        );
        assert_eq!(result.path, ["Auth"]);
        assert_eq!(result.error.unwrap().code, ErrorCode::HttpItemNotFound);
        assert_eq!(result.status, None);
    }

    /// On, to the request a script named — by its name —, or to the end; a name not in the
    /// order ends it too.
    #[test]
    fn a_run_goes_on_to_the_next_request_or_where_a_script_points() {
        let order: Vec<Placed> = ["a", "b", "c"]
            .iter()
            .map(|name| Placed {
                id: (*name).to_string(),
                name: name.to_uppercase(),
                path: Vec::new(),
            })
            .collect();

        assert_eq!(next_index(&order, 0, None), Some(1));
        assert_eq!(next_index(&order, 2, None), None);
        assert_eq!(
            next_index(&order, 2, Some(&Next::To("A".to_string()))),
            Some(0)
        );
        assert_eq!(
            next_index(&order, 0, Some(&Next::To("missing".to_string()))),
            None
        );
        assert_eq!(next_index(&order, 0, Some(&Next::End)), None);
    }

    /// A script naming its own request again would loop until « Cancel »: one iteration sends
    /// at most so many, and only stops where it would go on.
    #[test]
    fn an_iteration_stops_at_the_most_steps_it_sends() {
        assert!(capped(MAX_STEPS, Some(0)));
        assert!(!capped(MAX_STEPS - 1, Some(0)));
        assert!(!capped(MAX_STEPS, None));
    }

    /// « Annuler » reaches the run and the send it is at; a run not under way is cancelled as far
    /// as anyone asks, and answers no send; leaving cancels them all.
    #[test]
    fn a_run_under_way_is_cancelled_with_the_send_it_is_at() {
        let runs = Runs::default();
        runs.start("r-1");
        runs.start("r-2");
        assert!(!runs.cancelled("r-1"));

        runs.at("r-1", "run:r-1#1.1");
        runs.at("missing", "x");

        assert_eq!(runs.cancel("r-1"), Some(Some("run:r-1#1.1".to_string())));
        assert!(runs.cancelled("r-1"));
        assert_eq!(runs.cancel("missing"), None);
        assert!(runs.cancelled("missing"));
        runs.cancel_all();
        assert!(runs.cancelled("r-2"));
        runs.finish("r-2");
        assert_eq!(runs.cancel("r-2"), None);
    }
}
