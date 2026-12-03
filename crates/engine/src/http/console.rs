//! The console under a request: what left and what came back — a script's sends included —,
//! what the scripts logged, the tests that failed and what stopped. Each line crosses once, as
//! an event, a secret in force written as its `{{name}}` and an auth header masked; nothing of
//! it is kept.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};

use super::history;
use super::model::KeyValue;
use super::scripts::model::{
    LogEntry, LogLevel, Outcome, Script, ScriptKind, ScriptLevel, ScriptStop, TestResult,
};
use super::scripts::network::ScriptSend;
use super::send::{Exchange, SentResponse};
use super::variables;
use crate::error::{AppError, ErrorCode};

/// The script a line comes from: its kind, and the request, folder or collection that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleOrigin {
    pub kind: ScriptKind,
    pub level: ScriptLevel,
    pub name: String,
}

impl ConsoleOrigin {
    #[must_use]
    pub fn of(id: Option<&str>, scripts: &[Script]) -> Option<Self> {
        let script = scripts
            .iter()
            .find(|script| Some(script.id.as_str()) == id)?;
        Some(Self {
            kind: script.kind,
            level: script.level,
            name: script.name.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsoleLine {
    /// A request leaving: the send's own, or one a script sent (`by`).
    Out {
        method: String,
        url: String,
        headers: Vec<KeyValue>,
        by: Option<ConsoleOrigin>,
    },
    In {
        status: u16,
        reason: String,
        millis: u32,
        size: u32,
        by: Option<ConsoleOrigin>,
    },
    /// What came back in place of an answer, as an error's code and the values it states.
    Failed {
        code: ErrorCode,
        params: BTreeMap<String, String>,
        by: Option<ConsoleOrigin>,
    },
    Log {
        level: LogLevel,
        text: String,
        by: Option<ConsoleOrigin>,
    },
    /// A test that failed.
    Test {
        name: String,
        expected: Option<String>,
        actual: Option<String>,
        message: Option<String>,
        by: Option<ConsoleOrigin>,
    },
    Stopped {
        stop: ScriptStop,
    },
    /// An extraction whose path led nowhere: its variable was left as it was.
    Missed {
        path: String,
        variable: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleEvent {
    /// The send it belongs to, under the id the front sent it with.
    pub id: String,
    pub at: DateTime<Utc>,
    /// The request sent, and in a run of several its iteration, from 1: the line's right column.
    pub request: String,
    pub iteration: Option<u32>,
    pub line: ConsoleLine,
}

/// A text cut where a secret is written as its `{{name}}`: `true` for those, shown apart.
#[must_use]
pub fn secret_segments(text: &str) -> Vec<(String, bool)> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let name_at = open + 2;
        let Some(close) = rest[name_at..].find("}}").map(|at| name_at + at) else {
            break;
        };
        let name = &rest[name_at..close];
        if name.is_empty() || name.contains(['{', '}']) {
            parts.push((rest[..name_at].to_owned(), false));
            rest = &rest[name_at..];
            continue;
        }
        if open > 0 {
            parts.push((rest[..open].to_owned(), false));
        }
        parts.push((rest[open..close + 2].to_owned(), true));
        rest = &rest[close + 2..];
    }
    if !rest.is_empty() {
        parts.push((rest.to_owned(), false));
    }
    parts
}

/// A request as the console shows it: each secret in force written as its name, an auth or a
/// cookie header masked as the history masks it.
#[must_use]
pub fn out(
    exchange: &Exchange,
    secrets: &[(String, String)],
    by: Option<ConsoleOrigin>,
) -> ConsoleLine {
    let shown = history::shown(exchange, secrets);
    ConsoleLine::Out {
        method: shown.method.to_string(),
        url: shown.url,
        headers: shown.headers,
        by,
    }
}

#[must_use]
pub fn answered(response: &SentResponse, by: Option<ConsoleOrigin>) -> ConsoleLine {
    ConsoleLine::In {
        status: response.status,
        reason: response.reason.clone(),
        millis: response.millis,
        size: response.size,
        by,
    }
}

#[must_use]
pub fn failed(error: AppError, by: Option<ConsoleOrigin>) -> ConsoleLine {
    ConsoleLine::Failed {
        code: error.code,
        params: error.params,
        by,
    }
}

/// What a phase leaves in the console, in the order it happened: its logs and its sends, then
/// the tests that failed and what stopped it.
#[must_use]
pub fn phase(
    logs: Vec<LogEntry>,
    sends: Vec<ScriptSend>,
    outcome: &Outcome,
    scripts: &[Script],
    secrets: &[(String, String)],
) -> Vec<(DateTime<Utc>, ConsoleLine)> {
    let now = Utc::now();
    let mut lines: Vec<(DateTime<Utc>, ConsoleLine)> = logs
        .into_iter()
        .map(|entry| {
            (
                entry.at.unwrap_or(now),
                ConsoleLine::Log {
                    level: entry.level,
                    text: variables::hide(&entry.text, secrets),
                    by: ConsoleOrigin::of(entry.script.as_deref(), scripts),
                },
            )
        })
        .collect();
    for send in sends {
        let by = ConsoleOrigin::of(send.script.as_deref(), scripts);
        lines.push((send.started, out(&send.exchange, secrets, by.clone())));
        lines.push((
            send.ended,
            match send.answer {
                Ok(response) => answered(&response, by),
                Err(error) => failed(error.into(), by),
            },
        ));
    }
    // Stable: what was said at the same instant keeps its order.
    lines.sort_by_key(|(at, _)| *at);
    lines.extend(
        outcome
            .tests
            .iter()
            .filter(|test| !test.passed && !test.skipped)
            .map(|test| (now, tested(test, scripts, secrets))),
    );
    if let Some(failure) = &outcome.failure {
        lines.push((
            now,
            ConsoleLine::Stopped {
                stop: ScriptStop::of(failure, scripts),
            },
        ));
    }
    lines
}

fn tested(test: &TestResult, scripts: &[Script], secrets: &[(String, String)]) -> ConsoleLine {
    let hide = |text: &Option<String>| text.as_deref().map(|text| variables::hide(text, secrets));
    ConsoleLine::Test {
        name: variables::hide(&test.name, secrets),
        expected: hide(&test.expected),
        actual: hide(&test.actual),
        message: hide(&test.message),
        by: ConsoleOrigin::of(test.script.as_deref(), scripts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::HttpMethod;
    use crate::http::scripts::model::{FailureKind, ScriptFailure};
    use crate::http::send::{SendError, SentBody};

    fn script(id: &str, kind: ScriptKind, level: ScriptLevel, name: &str) -> Script {
        Script {
            id: id.to_string(),
            kind,
            level,
            name: name.to_string(),
            ..Script::default()
        }
    }

    fn scripts() -> [Script; 2] {
        [
            script("s1", ScriptKind::Before, ScriptLevel::Collection, "API"),
            script("s2", ScriptKind::Tests, ScriptLevel::Request, "Pay"),
        ]
    }

    fn origin(script: &Script) -> ConsoleOrigin {
        ConsoleOrigin {
            kind: script.kind,
            level: script.level,
            name: script.name.clone(),
        }
    }

    fn header(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn exchange(url: &str, headers: Vec<KeyValue>) -> Exchange {
        Exchange {
            method: HttpMethod::Delete,
            url: url.to_string(),
            headers,
            body: SentBody::None,
        }
    }

    fn secrets() -> [(String, String); 1] {
        [("token".to_string(), "s3cr3t".to_string())]
    }

    /// Seconds after an instant.
    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_760_000_000 + seconds, 0).unwrap()
    }

    fn log(text: &str, script: &str, seconds: i64) -> LogEntry {
        LogEntry {
            level: LogLevel::Warn,
            text: text.to_string(),
            script: Some(script.to_string()),
            at: Some(at(seconds)),
        }
    }

    fn sent(answer: Result<SentResponse, SendError>) -> ScriptSend {
        ScriptSend {
            script: Some("s1".to_string()),
            exchange: exchange("https://auth/s3cr3t", Vec::new()),
            started: at(1),
            ended: at(3),
            answer,
        }
    }

    fn lines(logs: Vec<LogEntry>, sends: Vec<ScriptSend>, outcome: &Outcome) -> Vec<ConsoleLine> {
        phase(logs, sends, outcome, &scripts(), &secrets())
            .into_iter()
            .map(|(_, line)| line)
            .collect()
    }

    #[test]
    fn a_request_leaves_with_its_secrets_written_as_their_names_and_its_auth_masked() {
        let headers = vec![
            header("Authorization", "Bearer s3cr3t"),
            header("X-Trace", "s3cr3t-1"),
        ];

        let line = out(
            &exchange("https://shop.test/me?key=s3cr3t", headers),
            &secrets(),
            None,
        );

        let expected = ConsoleLine::Out {
            method: "DELETE".to_string(),
            url: "https://shop.test/me?key={{token}}".to_string(),
            headers: vec![
                header("Authorization", "Bearer ••••••••"),
                header("X-Trace", "{{token}}-1"),
            ],
            by: None,
        };
        assert_eq!(line, expected);
    }

    #[test]
    fn what_came_back_is_its_status_its_time_and_its_size() {
        let response: SentResponse = serde_json::from_value(serde_json::json!({
            "status": 201, "reason": "Created", "millis": 12, "size": 34, "url": "", "headers": [],
            "body": "", "binary": false, "cut": false, "incomplete": false, "redirects": [],
            "language": "json", "pretty": null, "cookies": [], "graphql": null,
            "exchange": { "method": "GET", "url": "", "headers": [], "body": { "kind": "none" } },
        }))
        .unwrap();

        let expected = ConsoleLine::In {
            status: 201,
            reason: "Created".to_string(),
            millis: 12,
            size: 34,
            by: Some(origin(&scripts()[0])),
        };
        assert_eq!(answered(&response, Some(origin(&scripts()[0]))), expected);
        assert_eq!(
            lines(Vec::new(), vec![sent(Ok(response))], &Outcome::default())[1],
            expected
        );
    }

    /// The order it happened in: a script's send around what it logged meanwhile.
    #[test]
    fn a_phase_says_its_logs_and_its_sends_in_the_order_they_came() {
        let logs = vec![log("s3cr3t between", "s1", 2), log("last", "gone", 4)];

        let said = lines(
            logs,
            vec![sent(Err(SendError::Refused("down".to_string())))],
            &Outcome::default(),
        );

        let by = Some(origin(&scripts()[0]));
        let expected = [
            ConsoleLine::Out {
                method: "DELETE".to_string(),
                url: "https://auth/{{token}}".to_string(),
                headers: Vec::new(),
                by: by.clone(),
            },
            ConsoleLine::Log {
                level: LogLevel::Warn,
                text: "{{token}} between".to_string(),
                by: by.clone(),
            },
            ConsoleLine::Failed {
                code: ErrorCode::HttpRefused,
                params: BTreeMap::new(),
                by,
            },
            ConsoleLine::Log {
                level: LogLevel::Warn,
                text: "last".to_string(),
                by: None,
            },
        ];
        assert_eq!(said, expected);
    }

    #[test]
    fn logs_of_one_instant_keep_their_order() {
        let said = lines(
            vec![log("a", "s1", 1), log("b", "s1", 1), log("c", "s1", 0)],
            Vec::new(),
            &Outcome::default(),
        );

        let texts: Vec<_> = said
            .iter()
            .map(|line| match line {
                ConsoleLine::Log { text, .. } => text.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(texts, ["c", "a", "b"]);
    }

    /// After what the phase logged: the tests that failed, then what stopped it.
    #[test]
    fn a_phase_ends_on_its_failed_tests_and_what_stopped_it() {
        let test = |name: &str| TestResult {
            name: name.to_string(),
            script: Some("s2".to_string()),
            ..TestResult::default()
        };
        let failed = TestResult {
            expected: Some("\"s3cr3t\"".to_string()),
            actual: Some("\"usd\"".to_string()),
            message: Some("not s3cr3t".to_string()),
            ..test("currency s3cr3t")
        };
        let failure = ScriptFailure {
            kind: FailureKind::Error,
            script: Some("s1".to_string()),
            line: Some(4),
            message: "boom".to_string(),
        };
        let outcome = Outcome {
            tests: vec![
                TestResult {
                    passed: true,
                    ..test("passes")
                },
                TestResult {
                    skipped: true,
                    ..test("later")
                },
                failed,
            ],
            failure: Some(failure.clone()),
            ..Outcome::default()
        };

        let said = lines(vec![log("first", "s1", 0)], Vec::new(), &outcome);

        let expected = ConsoleLine::Test {
            name: "currency {{token}}".to_string(),
            expected: Some("\"{{token}}\"".to_string()),
            actual: Some("\"usd\"".to_string()),
            message: Some("not {{token}}".to_string()),
            by: Some(origin(&scripts()[1])),
        };
        assert_eq!(said.len(), 3);
        assert_eq!(said[1], expected);
        assert_eq!(
            said[2],
            ConsoleLine::Stopped {
                stop: ScriptStop::of(&failure, &scripts())
            }
        );
    }

    #[test]
    fn a_text_is_cut_where_a_secret_is_written_as_its_name() {
        for (text, parts) in [
            ("", vec![]),
            ("plain", vec![("plain", false)]),
            ("{{token}}", vec![("{{token}}", true)]),
            (
                "a {{b}} c {{d}}",
                vec![
                    ("a ", false),
                    ("{{b}}", true),
                    (" c ", false),
                    ("{{d}}", true),
                ],
            ),
            ("open {{b", vec![("open {{b", false)]),
            ("{{}} x", vec![("{{", false), ("}} x", false)]),
            (
                "{{a{{b}}",
                vec![("{{", false), ("a", false), ("{{b}}", true)],
            ),
        ] {
            let cut = secret_segments(text);
            let cut: Vec<(&str, bool)> = cut
                .iter()
                .map(|(part, secret)| (part.as_str(), *secret))
                .collect();
            assert_eq!(cut, parts, "{text}");
        }
    }
}
