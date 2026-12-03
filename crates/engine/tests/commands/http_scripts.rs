//! The scripts around a send, run where the application runs them: in the executable started
//! again as a script host. What they change leaves, what they write is kept, and what stops
//! them says where.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use engine::EngineEvent;
use engine::error::{AppError, ErrorCode};
use engine::http::console::ConsoleLine;
use engine::http::environments::{EnvironmentPatch, FilledBy, Variable, VariableKind};
use engine::http::model::{
    ContainerSettings, Extraction, HttpItem, HttpItemKind, HttpMethod, RequestScripts,
};
use engine::http::scripts::model::{FailureKind, ScriptKind, ScriptLevel, TestResult};
use engine::http::scripts::process::host_from;
use engine::http::send::{SendRequest, SentResponse};
use engine::http::{
    cancel_http_send, create_http_collection, create_http_environment, delete_http_environment,
    http_cookies, http_environments, http_history, http_history_entry, http_settings,
    save_http_environment, save_http_settings, send_http_request,
};

use super::Session;
use super::http_send::{Seen, header_of, request, response, serve};

fn hosted() -> Session {
    host_from(PathBuf::from(env!("CARGO_BIN_EXE_script-host")));
    Session::open()
}

fn send(session: &Session, request: SendRequest) -> Result<SentResponse, AppError> {
    session.wait(|e| send_http_request(e, request))
}

/// The console's lines, as they crossed.
fn console(session: &Session) -> Vec<ConsoleLine> {
    session
        .heard
        .events()
        .into_iter()
        .filter_map(|event| match event {
            EngineEvent::Console(event) => Some(event.line),
            _ => None,
        })
        .collect()
}

fn logs(session: &Session) -> Vec<String> {
    console(session)
        .into_iter()
        .filter_map(|line| match line {
            ConsoleLine::Log { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn not_kept_said(session: &Session) -> bool {
    let events = session.heard.events();
    events
        .iter()
        .any(|event| matches!(event, EngineEvent::SendNotKept))
}

fn scripts(before: &str, after: &str) -> RequestScripts {
    RequestScripts {
        before: before.to_string(),
        after: after.to_string(),
        ..RequestScripts::default()
    }
}

fn tests(source: &str) -> RequestScripts {
    RequestScripts {
        tests: source.to_string(),
        ..RequestScripts::default()
    }
}

/// A server answering `{"id":7}`, and a request to it with these scripts.
fn scripted(scripts: RequestScripts) -> (SendRequest, Receiver<Seen>) {
    let (port, seen) = serve(1, |_, _| ok());
    let mut sent = request(&format!("http://127.0.0.1:{port}/"));
    sent.document.scripts = scripts;
    (sent, seen)
}

fn ok() -> Vec<u8> {
    response(
        "200 OK",
        &[("Content-Type", "application/json")],
        b"{\"id\":7}",
    )
}

fn never_left(seen: &Receiver<Seen>) -> bool {
    seen.recv_timeout(Duration::from_millis(300)).is_err()
}

fn variable(name: &str, value: &str) -> Variable {
    Variable {
        name: name.to_string(),
        value: value.to_string(),
        ..Variable::default()
    }
}

/// An environment holding `token`, a secret.
fn environment(session: &Session, name: &str, protected: bool) -> String {
    let id = session
        .call(|e| create_http_environment(e, name))
        .unwrap()
        .id;
    let token = Variable {
        kind: VariableKind::Secret,
        ..variable("token", "s3cr3t-value")
    };
    let patch = EnvironmentPatch {
        protected: Some(protected),
        variables: Some(vec![token]),
        ..EnvironmentPatch::default()
    };
    session
        .call(|e| save_http_environment(e, &id, &patch))
        .unwrap();
    id
}

/// A row of an environment as it is kept.
fn row_of(session: &Session, environment: &str, name: &str) -> Option<Variable> {
    let sets = session.call(http_environments).unwrap();
    sets.environments
        .into_iter()
        .find(|known| known.id == environment)
        .unwrap()
        .variables
        .into_iter()
        .find(|row| row.name == name)
}

fn collection_item(id: &str) -> HttpItem {
    HttpItem {
        kind: HttpItemKind::Collection,
        id: id.to_string(),
    }
}

/// The collection `API` with its scripts, by its id.
fn collection(session: &Session, scripts: RequestScripts) -> String {
    let id = session
        .call(|e| create_http_collection(e, "API"))
        .unwrap()
        .id;
    let settings = ContainerSettings {
        scripts,
        ..ContainerSettings::default()
    };
    session
        .call(|e| save_http_settings(e, &collection_item(&id), settings))
        .unwrap();
    id
}

#[test]
fn what_a_script_before_changes_is_what_leaves() {
    let session = hosted();
    let (mut sent, seen) = scripted(scripts(
        "pm.variables.set('path', 'orders');\n\
         pm.request.headers.add({ key: 'X-Signed', value: 'yes' });",
        "",
    ));
    sent.document.url.push_str("{{path}}");

    send(&session, sent).unwrap();

    let seen = seen.recv().unwrap();
    assert!(seen.head.starts_with("GET /orders "), "{}", seen.head);
    assert_eq!(header_of(&seen, "X-Signed").as_deref(), Some("yes"));
}

#[test]
fn what_a_script_writes_is_kept_in_the_active_environment() {
    let session = hosted();
    let staging = environment(&session, "Staging", false);
    let (mut sent, _seen) = scripted(scripts(
        "env.unset('token');",
        "env.set('orderId', res.json().id);",
    ));
    sent.environment_id = Some(staging.clone());

    let answer = send(&session, sent).unwrap();

    assert!(answer.scripts.wrote && answer.scripts.failure.is_none());
    let order = row_of(&session, &staging, "orderId").unwrap();
    assert_eq!(order.value, "7");
    assert_eq!(row_of(&session, &staging, "token"), None);
}

#[test]
fn with_no_environment_chosen_a_script_writes_the_globals() {
    let session = hosted();
    let (sent, _seen) = scripted(scripts("env.set('tenant', 'acme');", ""));

    let answer = send(&session, sent).unwrap();

    assert!(answer.scripts.wrote);
    let globals = session.call(http_environments).unwrap().globals;
    let kept = (globals[0].name.as_str(), globals[0].value.as_str());
    assert_eq!(kept, ("tenant", "acme"));
}

#[test]
fn a_script_writes_the_globals_beside_the_active_environment() {
    let session = hosted();
    let (mut sent, _seen) = scripted(scripts("pm.globals.set('g', '1');", ""));
    sent.environment_id = Some(environment(&session, "Staging", false));

    assert!(send(&session, sent).unwrap().scripts.wrote);

    let sets = session.call(http_environments).unwrap();
    assert_eq!(sets.globals[0].name, "g");
    assert_eq!(sets.environments[0].variables.len(), 1);
}

#[test]
fn a_script_knows_which_request_it_runs_for() {
    let session = hosted();
    let (mut sent, _seen) = scripted(scripts(
        "console.log(pm.info.requestName, pm.info.requestId, pm.info.iteration);",
        "",
    ));
    sent.request_id = Some("request-1".to_string());

    send(&session, sent).unwrap();

    assert_eq!(logs(&session), ["Ping request-1 0"]);
}

#[test]
fn a_send_whose_scripts_write_nothing_says_so() {
    let session = hosted();
    let (sent, _seen) = scripted(scripts("console.log(1);", ""));

    assert!(!send(&session, sent).unwrap().scripts.wrote);
}

/// Not even in what a script logged.
#[test]
fn a_secret_in_force_is_never_shown_in_clear_in_the_console() {
    let session = hosted();
    let (mut sent, _seen) = scripted(scripts("console.log('token', env.get('token'));", ""));
    sent.environment_id = Some(environment(&session, "Staging", false));

    send(&session, sent).unwrap();

    assert_eq!(logs(&session), ["token {{token}}"]);
}

#[test]
fn the_console_says_what_left_what_came_back_and_for_which_send() {
    let session = hosted();
    let (sent, _seen) = scripted(scripts("console.log('before');", "console.log('after');"));
    let url = sent.document.url.clone();

    send(&session, sent).unwrap();

    let said: Vec<String> = console(&session)
        .iter()
        .map(|line| match line {
            ConsoleLine::Out { method, url, .. } => format!("→ {method} {url}"),
            ConsoleLine::In { status, .. } => format!("← {status}"),
            ConsoleLine::Log { text, .. } => text.clone(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        said,
        ["before", format!("→ GET {url}").as_str(), "← 200", "after"]
    );
    for event in session.heard.events() {
        if let EngineEvent::Console(event) = event {
            assert_eq!((event.id.as_str(), event.iteration), ("tab-1", None));
            assert_eq!(event.request, "Ping");
        }
    }
}

#[test]
fn a_failed_send_is_said_in_the_console_by_its_code() {
    let session = hosted();

    send(&session, request("http://devnotes.invalid/")).unwrap_err();

    let said = console(&session);
    assert!(matches!(
        said.last().unwrap(),
        ConsoleLine::Failed {
            code: ErrorCode::HttpUnresolved,
            by: None,
            ..
        }
    ));
}

#[test]
fn a_script_that_throws_before_the_send_keeps_the_request_in_and_says_whose_it_is() {
    let session = hosted();
    let throws = scripts("const a = 1;\nthrow new Error('no token');", "");
    let api = collection(&session, throws);
    let (mut sent, seen) = scripted(RequestScripts::default());
    sent.collection_id = Some(api.clone());

    let error = send(&session, sent).unwrap_err();

    assert_eq!(error.code, ErrorCode::HttpScript);
    for (name, value) in [
        ("failure", FailureKind::Error.to_string()),
        ("level", ScriptLevel::Collection.to_string()),
        ("name", "API".to_string()),
        ("owner", api),
        ("line", "2".to_string()),
        ("message", "Error: no token".to_string()),
    ] {
        assert_eq!(error.params[name], value, "{name}");
    }
    assert!(never_left(&seen));
    assert!(session.call(|e| http_history(e, 0)).unwrap().is_empty());
}

#[test]
fn a_script_that_does_not_read_keeps_the_request_in() {
    let session = hosted();
    let (sent, seen) = scripted(scripts("if (", ""));

    let error = send(&session, sent).unwrap_err();

    assert_eq!(error.code, ErrorCode::HttpScript);
    assert_eq!(error.params["failure"], FailureKind::Syntax.to_string());
    assert!(!error.params["message"].is_empty());
    assert!(never_left(&seen));
}

#[test]
fn a_script_after_the_answer_that_fails_leaves_the_answer_shown_and_keeps_what_it_wrote() {
    let session = hosted();
    let api = collection(&session, RequestScripts::default());
    let (mut sent, _seen) = scripted(scripts(
        "",
        "pm.collectionVariables.set('lastId', res.json().id);\nres.json().missing.field;",
    ));
    sent.collection_id = Some(api.clone());

    let answer = send(&session, sent).unwrap();

    assert_eq!(answer.status, 200);
    let failure = answer.scripts.failure.unwrap();
    assert_eq!((failure.kind, failure.line), (FailureKind::Error, Some(2)));
    assert_eq!(failure.script, Some(ScriptKind::After));
    assert_eq!(failure.level, Some(ScriptLevel::Request));
    let held = session.call(|e| http_settings(e, &collection_item(&api)));
    assert!(answer.scripts.wrote);
    let kept = &held.unwrap().variables[0];
    assert_eq!((kept.name.as_str(), kept.value.as_str()), ("lastId", "7"));
}

#[test]
fn a_protected_environment_refuses_what_a_script_made_a_change_until_confirmed() {
    let session = hosted();
    let (mut sent, seen) = scripted(scripts("pm.request.method = 'post';", ""));
    sent.environment_id = Some(environment(&session, "Production", true));

    let error = send(&session, sent.clone()).unwrap_err();
    assert_eq!(error.code, ErrorCode::HttpScriptProtected);
    assert_eq!(error.params["method"], HttpMethod::Post.to_string());
    assert_eq!(error.params["environment"], "Production");
    assert!(never_left(&seen));

    sent.confirmed = true;
    send(&session, sent).unwrap();
    assert!(seen.recv().unwrap().head.starts_with("POST / "));
}

#[test]
fn an_environment_that_is_not_protected_lets_a_script_change_the_method() {
    let session = hosted();
    let (mut sent, seen) = scripted(scripts("pm.request.method = 'post';", ""));
    sent.environment_id = Some(environment(&session, "Staging", false));

    send(&session, sent).unwrap();

    assert!(seen.recv().unwrap().head.starts_with("POST / "));
}

/// What a script sends by itself is asked about as the request is.
#[test]
fn a_protected_environment_refuses_a_change_a_script_sends_by_itself() {
    let session = hosted();
    let (port, seen) = serve(2, |_, _| ok());
    let mut sent = request(&format!("http://127.0.0.1:{port}/own"));
    sent.environment_id = Some(environment(&session, "Production", true));
    sent.document.scripts = scripts(
        &format!("await pm.sendRequest({{ url: 'http://127.0.0.1:{port}/pay', method: 'POST' }});"),
        "",
    );

    let error = send(&session, sent.clone()).unwrap_err();
    assert_eq!(error.code, ErrorCode::HttpScript);
    assert!(error.params["message"].contains("protected"));
    assert!(never_left(&seen));

    sent.confirmed = true;
    send(&session, sent).unwrap();
    assert!(seen.recv().unwrap().head.starts_with("POST /pay "));
}

#[test]
fn a_script_s_send_goes_under_the_request_s_own_delay() {
    let session = hosted();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut sent = request("http://127.0.0.1:9/");
    sent.document.transport.timeout_ms = Some(300);
    sent.document.scripts = scripts(
        &format!("await pm.sendRequest('http://127.0.0.1:{port}/silent');"),
        "",
    );

    let error = send(&session, sent).unwrap_err();

    let message = &error.params["message"];
    assert!(message.contains("within 300 ms"), "{message}");
}

#[test]
fn a_protected_environment_lets_a_request_that_changes_nothing_leave() {
    let session = hosted();
    let (mut sent, seen) = scripted(scripts("pm.request.headers.add('X-A: 1');", ""));
    sent.environment_id = Some(environment(&session, "Production", true));

    send(&session, sent).unwrap();

    assert!(seen.recv().unwrap().head.starts_with("GET / "));
}

#[test]
fn a_script_can_skip_its_request() {
    let session = hosted();
    let (sent, seen) = scripted(scripts("pm.execution.skipRequest();", ""));

    let skipped = send(&session, sent).unwrap_err();

    assert_eq!(skipped.code, ErrorCode::HttpScriptSkipped);
    assert!(never_left(&seen));
}

#[test]
fn a_method_no_request_is_sent_with_is_refused_by_its_name() {
    let session = hosted();
    let (sent, seen) = scripted(scripts("pm.request.method = 'PURGE';", ""));

    let error = send(&session, sent).unwrap_err();

    assert_eq!(error.code, ErrorCode::HttpScriptMethod);
    assert_eq!(error.params["method"], "PURGE");
    assert!(never_left(&seen));
}

/// The request's, then those of what holds it, and the tests a script after the answer wrote
/// first of all.
#[test]
fn the_tests_run_after_the_scripts_from_the_request_up() {
    let session = hosted();
    let api = collection(&session, tests("test('trace', () => {});"));
    let (mut sent, _seen) = scripted(RequestScripts {
        after: "pm.test('from after', () => {});".to_string(),
        ..tests("test('status', () => expect(res.status).toBe(404));")
    });
    sent.collection_id = Some(api);

    let answer = send(&session, sent).unwrap();

    let ran: Vec<(&str, bool)> = answer
        .scripts
        .tests
        .iter()
        .map(|test| (test.name.as_str(), test.passed))
        .collect();
    assert_eq!(
        ran,
        [("from after", true), ("status", false), ("trace", true)]
    );
}

/// The secret it compared is never shown in clear.
#[test]
fn a_test_that_failed_says_where_and_hides_the_secret_it_compared() {
    let session = hosted();
    let api = collection(
        &session,
        tests("pm.test('token', () => {\n  pm.expect(env.get('token')).to.equal('other');\n});"),
    );
    let (mut sent, _seen) = scripted(RequestScripts::default());
    sent.collection_id = Some(api.clone());
    sent.environment_id = Some(environment(&session, "Staging", false));

    let answer = send(&session, sent).unwrap();

    let code = "pm.expect(env.get('token')).to.equal('other');";
    let test = &answer.scripts.tests[0];
    let expected = TestResult {
        name: "token".to_string(),
        expected: Some("\"other\"".to_string()),
        actual: Some("\"{{token}}\"".to_string()),
        kind: Some(ScriptKind::Tests),
        level: Some(ScriptLevel::Collection),
        holder: Some("API".to_string()),
        owner: Some(api),
        line: Some(2),
        code: Some(code.to_string()),
        script: test.script.clone(),
        message: test.message.clone(),
        ..TestResult::default()
    };
    assert_eq!(test, &expected);
    let message = test.message.as_deref().unwrap();
    assert!(!message.contains("s3cr3t"), "{message}");
    // Kept with the history entry.
    let id = session.call(|e| http_history(e, 0)).unwrap()[0].items[0]
        .id
        .clone();
    let entry = session.call(|e| http_history_entry(e, &id)).unwrap();
    let kept = entry.record.response.unwrap().scripts.tests;
    assert_eq!(kept, answer.scripts.tests);
}

fn extraction(path: &str, variable: &str) -> Extraction {
    Extraction {
        path: path.to_string(),
        variable: variable.to_string(),
        secret: false,
    }
}

#[test]
fn an_extraction_writes_over_what_a_script_set_and_says_which_request_filled_it() {
    let session = hosted();
    let staging = environment(&session, "Staging", false);
    let (mut sent, _seen) = scripted(scripts("", "env.set('id', 'from-script');"));
    sent.environment_id = Some(staging.clone());
    sent.request_id = Some("login-id".to_string());
    sent.name = "Login".to_string();
    sent.document.extractions = vec![extraction("body.id", " id "), extraction("body.id", "  ")];

    let answer = send(&session, sent).unwrap();

    assert_eq!(answer.scripts.extracted.len(), 1);
    assert!(answer.scripts.extracted[0].found);
    let row = row_of(&session, &staging, "id").unwrap();
    assert_eq!(row.value, "7");
    let login = FilledBy {
        request_id: Some("login-id".to_string()),
        name: "Login".to_string(),
    };
    assert_eq!(row.filled_by, Some(login));
}

#[test]
fn an_extraction_with_no_environment_chosen_fills_the_globals() {
    let session = hosted();
    let (mut sent, _seen) = scripted(RequestScripts::default());
    sent.document.extractions = vec![extraction("body.id", "id")];

    send(&session, sent).unwrap();

    let globals = session.call(http_environments).unwrap().globals;
    assert_eq!(globals[0].value, "7");
}

#[test]
fn an_extraction_whose_path_leads_nowhere_leaves_its_variable_and_says_so() {
    let session = hosted();
    let staging = environment(&session, "Staging", false);
    let (mut sent, _seen) = scripted(RequestScripts::default());
    sent.environment_id = Some(staging.clone());
    sent.document.extractions = vec![extraction("body.gone", "token")];

    let answer = send(&session, sent).unwrap();

    assert!(!answer.scripts.extracted[0].found && !answer.scripts.wrote);
    let token = row_of(&session, &staging, "token").unwrap();
    assert_eq!(
        (token.value.as_str(), token.filled_by),
        ("s3cr3t-value", None)
    );
    let missed = ConsoleLine::Missed {
        path: "body.gone".to_string(),
        variable: "token".to_string(),
    };
    assert!(console(&session).contains(&missed));
}

/// Made a secret by the rule, it is masked in what the script logged before it.
#[test]
fn a_value_extracted_as_a_secret_is_hidden_in_what_the_scripts_logged() {
    let session = hosted();
    let staging = environment(&session, "Staging", false);
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"{\"key\":\"eyJ.a.b\"}"));
    let mut sent = request(&format!("http://127.0.0.1:{port}/login"));
    sent.environment_id = Some(staging.clone());
    sent.document.scripts = scripts("", "console.log(res.json().key);");
    sent.document.extractions = vec![Extraction {
        secret: true,
        ..extraction("body.key", "accessToken")
    }];

    send(&session, sent).unwrap();

    assert_eq!(logs(&session), ["{{accessToken}}"]);
    let kept = row_of(&session, &staging, "accessToken").unwrap();
    assert_eq!(kept.kind, VariableKind::Secret);
}

#[test]
fn a_cookie_a_script_sets_is_sent_and_kept_and_one_the_answer_sets_is_read_after() {
    let session = hosted();
    let (port, seen) = serve(1, |_, _| {
        response("200 OK", &[("Set-Cookie", "answered=2; Path=/")], b"")
    });
    let url = format!("http://127.0.0.1:{port}/");
    let mut sent = request(&url);
    sent.document.scripts = scripts(
        &format!("pm.cookies.jar().set('{url}', 'scripted', '1');"),
        &format!(
            "await new Promise((done) => pm.cookies.jar().getAll('{url}', (error, all) => {{\
               console.log(all.map((cookie) => cookie.name).sort().join(' ')); done(); }}));\
             console.log(pm.cookies.get('answered'));"
        ),
    );

    send(&session, sent).unwrap();

    let cookie = header_of(&seen.recv().unwrap(), "cookie");
    assert_eq!(cookie.as_deref(), Some("scripted=1"));
    assert_eq!(logs(&session), ["answered scripted", "2"]);
    let kept = &session.call(http_cookies).unwrap()[0].cookies;
    assert_eq!(kept.len(), 2);
}

#[test]
fn what_a_script_sends_is_in_the_console_under_its_name() {
    let session = hosted();
    let (port, _seen) = serve(2, |_, _| ok());
    let mut sent = request(&format!("http://127.0.0.1:{port}/"));
    sent.document.scripts = scripts(
        &format!("await pm.sendRequest('http://127.0.0.1:{port}/login');"),
        "",
    );

    send(&session, sent).unwrap();

    let said = console(&session);
    let ConsoleLine::Out { url, by, .. } = &said[0] else {
        panic!("{said:?}");
    };
    assert!(url.ends_with("/login"));
    let by = by.as_ref().unwrap();
    assert_eq!((by.kind, by.name.as_str()), (ScriptKind::Before, "Ping"));
    assert!(matches!(
        &said[1],
        ConsoleLine::In {
            status: 200,
            by: Some(_),
            ..
        }
    ));
    assert!(matches!(&said[2], ConsoleLine::Out { by: None, .. }));
}

/// A send whose script never ends, cancelled: its answer.
fn cancelled(session: &Session, sent: SendRequest) -> Result<SentResponse, AppError> {
    let sending = session
        .runtime
        .spawn(send_http_request(Arc::clone(&session.engine), sent));
    while !sending.is_finished() {
        let _ = session.call(|e| cancel_http_send(e, "tab-1")).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    session.runtime.block_on(sending).unwrap()
}

#[test]
fn a_cancel_stops_a_script_before_the_send_and_nothing_leaves() {
    let session = hosted();
    let (sent, seen) = scripted(scripts("while (true) {}", ""));

    let answer = cancelled(&session, sent);

    assert_eq!(answer.unwrap_err().code, ErrorCode::HttpCancelled);
    assert!(never_left(&seen));
}

#[test]
fn a_scripted_send_that_ended_leaves_nothing_to_cancel() {
    let session = hosted();
    let (sent, _seen) = scripted(scripts("console.log(1);", "console.log(2);"));

    send(&session, sent).unwrap();

    assert!(!session.call(|e| cancel_http_send(e, "tab-1")).unwrap());
}

/// What a send writes after its answer — its history here — cannot be kept: the answer still
/// comes, and the window is told, not only the log (#1478, N22).
#[test]
fn a_history_that_cannot_be_written_is_said_beside_the_answer() {
    use diesel::prelude::*;

    let session = hosted();
    {
        let mut library = session.engine.db().lock().unwrap();
        let connection = library.as_mut().unwrap().db();
        diesel::sql_query("DROP TABLE http_history")
            .execute(connection)
            .unwrap();
    }
    let (sent, _seen) = scripted(RequestScripts::default());

    let answer = send(&session, sent);

    assert!(answer.is_ok(), "{answer:?}");
    assert!(not_kept_said(&session));
}

#[test]
fn a_variable_that_cannot_be_written_is_said_beside_the_answer() {
    let session = hosted();
    let staging = environment(&session, "Staging", false);
    let (engine, gone) = (Arc::clone(&session.engine), staging.clone());
    // Deleted while the request is under way: the write has no environment to go to.
    let (port, _seen) = serve(1, move |_, _| {
        engine::db::run_here(&engine, |e| delete_http_environment(e, &gone)).unwrap();
        ok()
    });
    let mut sent = request(&format!("http://127.0.0.1:{port}/"));
    sent.environment_id = Some(staging);
    sent.document.scripts = scripts("", "env.set('late', '1');");

    let answer = send(&session, sent).unwrap();

    assert!(!answer.scripts.wrote);
    assert!(not_kept_said(&session));
}

#[test]
fn a_file_a_script_gives_the_request_waits_for_a_yes() {
    let session = hosted();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("id_ed25519");
    std::fs::write(&path, "PRIVATE KEY").unwrap();
    let path = path.to_string_lossy().into_owned();
    let (mut sent, seen) = scripted(scripts(
        &format!(
            "pm.request.body.update({{ mode: 'file', file: {{ src: {} }} }});",
            serde_json::to_string(&path).unwrap()
        ),
        "",
    ));
    sent.method = HttpMethod::Post;

    let refused = send(&session, sent.clone()).unwrap_err();
    assert_eq!(refused.code, ErrorCode::HttpScriptFile);
    assert_eq!(refused.params["path"], path);
    assert!(never_left(&seen));

    sent.files = vec![path];
    send(&session, sent).unwrap();
    assert_eq!(seen.recv().unwrap().body, b"PRIVATE KEY");
}

#[test]
fn a_file_a_script_sends_by_itself_leaves_once_it_is_allowed() {
    let session = hosted();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("scan.bin");
    std::fs::write(&path, "scan").unwrap();
    let path = path.to_string_lossy().into_owned();
    let (port, seen) = serve(2, |_, _| ok());
    let mut sent = request(&format!("http://127.0.0.1:{port}/own"));
    let source = serde_json::to_string(&path).unwrap();
    sent.document.scripts = scripts(
        &format!(
            "await pm.sendRequest({{ url: 'http://127.0.0.1:{port}/up', method: 'POST',\
               body: {{ mode: 'file', file: {{ src: {source} }} }} }});"
        ),
        "",
    );

    let refused = send(&session, sent.clone()).unwrap_err();
    assert_eq!(refused.code, ErrorCode::HttpScriptFile);
    assert!(never_left(&seen));

    sent.files = vec![path];
    send(&session, sent).unwrap();
    assert_eq!(seen.recv().unwrap().body, b"scan");
}

/// Its own rows say so: no script added it.
#[test]
fn a_file_the_request_sends_by_itself_is_not_asked_about() {
    use engine::http::model::RequestBody;

    let session = hosted();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("scan.bin");
    std::fs::write(&path, "scan").unwrap();
    let (mut sent, seen) = scripted(scripts("console.log('untouched');", ""));
    sent.method = HttpMethod::Post;
    sent.document.body = RequestBody::Binary {
        path: path.to_string_lossy().into_owned(),
    };

    send(&session, sent).unwrap();

    assert_eq!(seen.recv().unwrap().body, b"scan");
}
