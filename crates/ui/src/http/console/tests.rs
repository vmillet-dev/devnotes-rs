//! What a line of the console says, who it comes from, and its colour.

use engine::error::ErrorCode;
use engine::http::scripts::model::{FailureKind, LogLevel, ScriptKind, ScriptLevel, ScriptStop};
use i18n::Language;

use super::*;

fn by(kind: ScriptKind) -> ConsoleOrigin {
    ConsoleOrigin {
        level: ScriptLevel::Collection,
        kind,
        name: "API".to_owned(),
    }
}

fn out(by: Option<ConsoleOrigin>) -> ConsoleLine {
    ConsoleLine::Out {
        method: "GET".to_owned(),
        url: "https://a.fr".to_owned(),
        headers: Vec::new(),
        by,
    }
}

fn got(status: u16, by: Option<ConsoleOrigin>) -> ConsoleLine {
    ConsoleLine::In {
        status,
        reason: "Why".to_owned(),
        millis: 12,
        size: 34,
        by,
    }
}

fn failed(code: ErrorCode) -> ConsoleLine {
    ConsoleLine::Failed {
        code,
        params: std::collections::BTreeMap::default(),
        by: None,
    }
}

fn log(text: &str, by: Option<ConsoleOrigin>) -> ConsoleLine {
    ConsoleLine::Log {
        level: LogLevel::Log,
        text: text.to_owned(),
        by,
    }
}

fn test(expected: Option<&str>, actual: Option<&str>) -> ConsoleLine {
    ConsoleLine::Test {
        name: "is fast".to_owned(),
        expected: expected.map(str::to_owned),
        actual: actual.map(str::to_owned),
        message: Some("too slow".to_owned()),
        by: Some(by(ScriptKind::Tests)),
    }
}

fn stopped() -> ConsoleLine {
    ConsoleLine::Stopped {
        stop: ScriptStop {
            kind: FailureKind::Error,
            level: Some(ScriptLevel::Request),
            script: None,
            name: None,
            owner: None,
            line: None,
            message: "x is not defined".to_owned(),
        },
    }
}

fn missed() -> ConsoleLine {
    ConsoleLine::Missed {
        path: "$.token".to_owned(),
        variable: "token".to_owned(),
    }
}

#[test]
fn a_line_says_what_it_has_to_say() {
    for (line, holds) in [
        (out(None), vec!["GET https://a.fr"]),
        (got(200, None), vec!["200", "Why", "12", "34"]),
        (log("hello", None), vec!["hello"]),
        (test(Some("1"), Some("2")), vec!["is fast", "1", "2"]),
        (test(Some("1"), None), vec!["is fast", "1", "—"]),
        (test(None, None), vec!["is fast", "too slow"]),
        (stopped(), vec!["x is not defined"]),
        (missed(), vec!["$.token", "token"]),
    ] {
        let words = sentence(&line, Language::En);
        assert!(
            holds.iter().all(|each| words.contains(each)),
            "{line:?}: {words}"
        );
    }
}

/// The code's own sentence, or that the send failed.
#[test]
fn a_failure_is_said_by_its_code() {
    let timeout = sentence(&failed(ErrorCode::HttpTimeout), Language::En);
    let network = sentence(&failed(ErrorCode::HttpNetwork), Language::En);

    assert!(!timeout.is_empty() && !network.is_empty());
    assert_ne!(timeout, network);
}

/// A script's own request is said as sent by it, whatever phase it is of.
#[test]
fn a_line_is_signed_by_its_script_or_by_the_request() {
    let signed = |line: ConsoleLine, request: &str| {
        let event = ConsoleEvent {
            id: "1".to_owned(),
            at: chrono::Utc::now(),
            request: request.to_owned(),
            iteration: None,
            line,
        };
        let of = Of {
            key: "key",
            name: "Login",
        };
        origin(&event, of, Language::En)
    };
    let scripts: Vec<String> = [ScriptKind::Before, ScriptKind::After, ScriptKind::Tests]
        .into_iter()
        .map(|kind| signed(log("x", Some(by(kind))), ""))
        .collect();
    let sent: Vec<String> = [
        out(Some(by(ScriptKind::Before))),
        got(200, Some(by(ScriptKind::Tests))),
    ]
    .into_iter()
    .map(|line| signed(line, ""))
    .collect();

    assert!(
        scripts.iter().all(|words| words.contains("API")),
        "{scripts:?}"
    );
    assert!(
        scripts[0] != scripts[1] && scripts[1] != scripts[2],
        "{scripts:?}"
    );
    assert!(
        sent[0] == sent[1] && !scripts.contains(&sent[0]),
        "{sent:?}"
    );
    for (line, request, name) in [
        (out(None), "", "Login"),
        (stopped(), "", "Login"),
        (missed(), "Ping", "Ping"),
    ] {
        assert!(signed(line, request).contains(name), "{name}");
    }
}

#[test]
fn what_went_wrong_is_red() {
    let p = palette(&egui::Context::default());
    for (line, ink) in [
        (out(None), p.text_0),
        (got(399, None), p.text_0),
        (got(400, None), p.red),
        (log("x", None), p.text_0),
        (failed(ErrorCode::HttpTimeout), p.red),
        (test(None, None), p.red),
        (stopped(), p.red),
        (missed(), p.red),
    ] {
        assert_eq!(ink_of(&line, p), ink, "{line:?}");
    }
}
