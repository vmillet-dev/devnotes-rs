//! A collection run through its command, against a server on the loopback: its requests in
//! order over the rows of a data file, its steps said as events, nothing in the history.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use engine::EngineEvent;
use engine::error::ErrorCode;
use engine::http::console::ConsoleLine;
use engine::http::environments::Variable;
use engine::http::model::{
    ContainerSettings, HttpItem, HttpItemKind, HttpMethod, HttpRequestDraft, RequestDocument,
    RequestKind, RequestScripts, RunEntry,
};
use engine::http::runner::{RunData, RunRequest, RunResult, RunStep};
use engine::http::scripts::process::host_from;
use engine::http::{
    cancel_http_run, count_http_cookies, create_http_collection, create_http_request,
    delete_http_item, http_environments, http_history, http_run_order, read_http_run_data,
    run_http_collection, save_http_globals, save_http_run_order, save_http_settings,
};

use super::Session;
use super::http_send::{Seen, response, serve};

fn hosted() -> Session {
    host_from(PathBuf::from(env!("CARGO_BIN_EXE_script-host")));
    Session::open()
}

/// The steps the runs said so far.
fn steps(session: &Session) -> Vec<RunStep> {
    session
        .heard
        .events()
        .into_iter()
        .filter_map(|event| match event {
            EngineEvent::Run(event) => Some(event.step),
            _ => None,
        })
        .collect()
}

fn results(session: &Session) -> Vec<RunResult> {
    steps(session)
        .into_iter()
        .filter_map(|step| match step {
            RunStep::Ended { result } => Some(*result),
            _ => None,
        })
        .collect()
}

/// The iteration and the name of each request that ended.
fn ended(session: &Session) -> Vec<(u32, String)> {
    let results = results(session).into_iter();
    results
        .map(|result| (result.iteration, result.name))
        .collect()
}

fn names(session: &Session) -> Vec<String> {
    ended(session).into_iter().map(|(_, name)| name).collect()
}

/// Whether the last run was cancelled, and whether it was capped.
fn finished(session: &Session) -> (bool, bool) {
    match steps(session).pop() {
        Some(RunStep::Finished {
            cancelled, capped, ..
        }) => (cancelled, capped),
        other => panic!("{other:?}"),
    }
}

fn no_script() -> RequestScripts {
    RequestScripts::default()
}

fn before(source: &str) -> RequestScripts {
    RequestScripts {
        before: source.to_string(),
        ..no_script()
    }
}

fn after(source: &str) -> RequestScripts {
    RequestScripts {
        after: source.to_string(),
        ..no_script()
    }
}

fn failing() -> RequestScripts {
    RequestScripts {
        tests: "test('never', () => expect(res.status).toBe(500));".to_string(),
        ..no_script()
    }
}

fn draft(collection: &str, name: &str, url: String, scripts: RequestScripts) -> HttpRequestDraft {
    HttpRequestDraft {
        collection_id: collection.to_string(),
        folder_id: None,
        name: name.to_string(),
        kind: RequestKind::Http,
        method: HttpMethod::Get,
        document: RequestDocument {
            url,
            scripts,
            ..RequestDocument::default()
        },
    }
}

/// A collection of requests to the loopback, each named as its path, and their ids.
fn collection(
    session: &Session,
    port: u16,
    requests: Vec<(&str, RequestScripts)>,
) -> (String, Vec<String>) {
    let api = session
        .call(|e| create_http_collection(e, "Run"))
        .unwrap()
        .id;
    let ids = requests
        .into_iter()
        .map(|(name, scripts)| {
            let url = format!("http://127.0.0.1:{port}/{name}");
            let draft = draft(&api, name, url, scripts);
            session.call(|e| create_http_request(e, &draft)).unwrap().id
        })
        .collect();
    (api, ids)
}

fn item(api: &str) -> HttpItem {
    HttpItem {
        kind: HttpItemKind::Collection,
        id: api.to_string(),
    }
}

fn run_of(api: &str, order: Vec<String>) -> RunRequest {
    RunRequest {
        id: "run-1".to_string(),
        item: item(api),
        order,
        iterations: 1,
        delay_ms: 0,
        data: None,
        stop_on_failure: false,
        keep_variables: true,
        keep_responses: false,
        environment_id: None,
        confirmed: false,
    }
}

fn run(session: &Session, asked: RunRequest) {
    session.wait(|e| run_http_collection(e, asked)).unwrap();
}

fn ok() -> Vec<u8> {
    response("200 OK", &[("Content-Type", "application/json")], b"{}")
}

/// A server for as many requests, each answered `{}`.
fn server(requests: usize) -> (u16, Receiver<Seen>) {
    serve(requests, |_, _| ok())
}

/// The path of each request the server read, as many as there were.
fn paths(seen: &Receiver<Seen>, count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            let read = seen.recv_timeout(Duration::from_secs(5)).unwrap().head;
            read.split(' ').nth(1).unwrap().to_string()
        })
        .collect()
}

fn data(values: &[&str]) -> RunData {
    let row = |value: &&str| [("customer".to_string(), (*value).to_string())].into();
    RunData {
        columns: vec!["customer".to_string()],
        rows: values.iter().map(row).collect(),
    }
}

#[test]
fn a_run_sends_its_requests_in_the_order_given_and_says_each_step() {
    let session = Session::open();
    let (port, seen) = server(2);
    let (api, ids) = collection(&session, port, vec![("A", no_script()), ("B", no_script())]);
    let order = vec![ids[1].clone(), "gone".to_string(), ids[0].clone()];

    run(&session, run_of(&api, order));

    assert_eq!(paths(&seen, 2), ["/B", "/A"]);
    let said: Vec<String> = steps(&session)
        .into_iter()
        .map(|step| match step {
            RunStep::Started {
                iteration,
                index,
                name,
            } => format!("{iteration}.{index} {name}"),
            RunStep::Ended { result } => format!("{} {:?}", result.name, result.status),
            RunStep::Finished { cancelled, .. } => format!("finished {cancelled}"),
        })
        .collect();
    let expected = [
        "0.0 B",
        "B Some(200)",
        "0.1 A",
        "A Some(200)",
        "finished false",
    ];
    assert_eq!(said, expected);
    assert!(results(&session).iter().all(|result| !result.failed()));
}

#[test]
fn a_run_of_nothing_is_over_at_once() {
    let session = Session::open();
    let (api, _) = collection(&session, 9, Vec::new());

    run(&session, run_of(&api, Vec::new()));

    assert_eq!(steps(&session).len(), 1);
    assert_eq!(finished(&session), (false, false));
}

#[test]
fn a_run_goes_through_its_iterations_once_at_least() {
    for (asked, expected) in [(0, vec![0]), (1, vec![0]), (3, vec![0, 1, 2])] {
        let session = Session::open();
        let (port, _seen) = server(expected.len());
        let (api, ids) = collection(&session, port, vec![("A", no_script())]);
        let mut several = run_of(&api, ids);
        several.iterations = asked;

        run(&session, several);

        let iterations: Vec<u32> = ended(&session).into_iter().map(|(at, _)| at).collect();
        assert_eq!(iterations, expected);
    }
}

/// A row an iteration, whatever the number asked for: its values in the URL, and what a script
/// reads of them.
#[test]
fn a_run_over_a_data_file_goes_through_its_rows() {
    let session = hosted();
    let (port, seen) = server(4);
    let seeing = before("pm.variables.set('seen', pm.iterationData.get('customer'));");
    let (api, ids) = collection(
        &session,
        port,
        vec![
            ("login", no_script()),
            ("c/{{customer}}?i={{seen}}", seeing),
        ],
    );
    let mut asked = run_of(&api, ids);
    asked.data = Some(data(&["cus_1", "cus_2"]));
    asked.iterations = 9;

    run(&session, asked);

    let expected = ["/login", "/c/cus_1?i=cus_1", "/login", "/c/cus_2?i=cus_2"];
    assert_eq!(paths(&seen, 4), expected);
}

#[test]
fn a_run_writes_no_history() {
    let session = Session::open();
    let (port, _seen) = server(1);
    let (api, ids) = collection(&session, port, vec![("A", no_script())]);

    run(&session, run_of(&api, ids));

    assert!(session.call(|e| http_history(e, 0)).unwrap().is_empty());
}

/// Either way the requests after resolve from it.
#[test]
fn what_a_run_s_scripts_write_is_kept_only_when_asked() {
    for keep in [true, false] {
        let session = hosted();
        let (port, seen) = server(2);
        let writing = before("env.set('path', 'written');");
        let (api, ids) = collection(
            &session,
            port,
            vec![("A", writing), ("{{path}}", no_script())],
        );
        let mut asked = run_of(&api, ids);
        asked.keep_variables = keep;

        run(&session, asked);

        assert_eq!(paths(&seen, 2), ["/A", "/written"]);
        let globals = session.call(http_environments).unwrap().globals;
        assert_eq!(globals.len(), usize::from(keep));
    }
}

#[test]
fn a_row_of_data_is_nearer_than_a_variable_of_its_name() {
    let session = Session::open();
    let (port, seen) = server(1);
    let global = Variable {
        name: "customer".to_string(),
        value: "global".to_string(),
        ..Variable::default()
    };
    session.call(|e| save_http_globals(e, &[global])).unwrap();
    let (api, ids) = collection(&session, port, vec![("{{customer}}", no_script())]);
    let mut asked = run_of(&api, ids);
    asked.data = Some(data(&["row"]));

    run(&session, asked);

    assert_eq!(paths(&seen, 1), ["/row"]);
}

#[test]
fn a_run_stops_at_its_first_failure_only_when_asked() {
    for (stop, expected) in [(true, vec!["A"]), (false, vec!["A", "B"])] {
        let session = hosted();
        let (port, _seen) = server(2);
        let (api, ids) = collection(&session, port, vec![("A", failing()), ("B", no_script())]);
        let mut asked = run_of(&api, ids);
        asked.stop_on_failure = stop;

        run(&session, asked);

        assert_eq!(names(&session), expected);
        assert!(results(&session)[0].failed());
        assert_eq!(finished(&session), (false, false));
    }
}

#[test]
fn an_answer_is_kept_with_its_result_only_when_asked() {
    for keep in [true, false] {
        let session = Session::open();
        let (port, _seen) = server(1);
        let (api, ids) = collection(&session, port, vec![("A", no_script())]);
        let mut asked = run_of(&api, ids);
        asked.keep_responses = keep;

        run(&session, asked);

        assert_eq!(results(&session)[0].response.is_some(), keep);
    }
}

#[test]
fn a_script_names_the_request_a_run_goes_to_and_null_ends_it() {
    let session = hosted();
    let (port, _seen) = server(2);
    let (api, ids) = collection(
        &session,
        port,
        vec![
            ("A", after("pm.execution.setNextRequest('C');")),
            ("B", no_script()),
            ("C", after("pm.execution.setNextRequest(null);")),
            ("D", no_script()),
        ],
    );
    let mut asked = run_of(&api, ids);
    asked.iterations = 2;

    run(&session, asked);

    assert_eq!(names(&session), ["A", "C"]);
}

#[test]
fn a_script_before_its_send_names_the_next_request_too() {
    let session = hosted();
    let (port, _seen) = server(2);
    let to_c = before("pm.execution.setNextRequest('C');");
    let (api, ids) = collection(
        &session,
        port,
        vec![("A", to_c), ("B", no_script()), ("C", no_script())],
    );

    run(&session, run_of(&api, ids));

    assert_eq!(names(&session), ["A", "C"]);
}

/// Counted from 0 for the script, from 1 in the console.
#[test]
fn a_script_and_the_console_know_the_iteration() {
    let session = hosted();
    let (port, _seen) = server(2);
    let saying = before("console.log(pm.info.iteration, pm.info.iterationCount);");
    let (api, ids) = collection(&session, port, vec![("A", saying)]);
    let mut asked = run_of(&api, ids);
    asked.iterations = 2;

    run(&session, asked);

    let said: Vec<(String, Option<u32>)> = session
        .heard
        .events()
        .into_iter()
        .filter_map(|event| match event {
            EngineEvent::Console(event) => match event.line {
                ConsoleLine::Log { text, .. } => Some((text, event.iteration)),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let expected = [("0 2".to_string(), Some(1)), ("1 2".to_string(), Some(2))];
    assert_eq!(said, expected);
}

/// The report is the run's; the jar is the library's.
#[test]
fn a_run_keeps_the_cookies_its_answers_set() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| {
        response("200 OK", &[("Set-Cookie", "sid=1; Path=/")], b"")
    });
    let (api, ids) = collection(&session, port, vec![("A", no_script())]);

    run(&session, run_of(&api, ids));

    assert_eq!(session.call(count_http_cookies).unwrap(), 1);
}

#[test]
fn a_request_a_script_skips_is_not_a_failure() {
    let session = hosted();
    let (port, _seen) = server(1);
    let skipping = before("pm.execution.skipRequest();");
    let (api, ids) = collection(&session, port, vec![("A", skipping), ("B", no_script())]);
    let mut asked = run_of(&api, ids);
    asked.stop_on_failure = true;

    run(&session, asked);

    assert_eq!(names(&session), ["A", "B"]);
    let skipped = &results(&session)[0];
    assert!(skipped.skipped && !skipped.failed());
}

/// Deleted while the run goes: the next step says so, and the run goes on.
#[test]
fn a_request_deleted_while_the_run_goes_is_said_gone() {
    let session = Session::open();
    let (engine, gone) = (
        Arc::clone(&session.engine),
        Arc::new(std::sync::OnceLock::new()),
    );
    let deleted: Arc<std::sync::OnceLock<String>> = Arc::clone(&gone);
    let (port, _seen) = serve(2, move |seen, _| {
        if seen.head.starts_with("GET /A ") {
            let request = HttpItem {
                kind: HttpItemKind::Request,
                id: deleted.get().unwrap().clone(),
            };
            engine::db::run_here(&engine, |e| delete_http_item(e, &request)).unwrap();
        }
        ok()
    });
    let (api, ids) = collection(
        &session,
        port,
        vec![("A", no_script()), ("B", no_script()), ("C", no_script())],
    );
    gone.set(ids[1].clone()).unwrap();

    run(&session, run_of(&api, ids));

    assert_eq!(names(&session), ["A", "B", "C"]);
    let gone = &results(&session)[1];
    let code = gone.error.as_ref().unwrap().code;
    assert_eq!(code, ErrorCode::HttpItemNotFound);
    assert!(gone.failed());
}

/// No question halfway through a run.
#[test]
fn a_file_a_script_asks_to_send_fails_its_step() {
    let session = hosted();
    let (port, _seen) = server(1);
    let file = before("pm.request.body.update({ mode: 'file', file: { src: '/etc/passwd' } });");
    let (api, ids) = collection(&session, port, vec![("A", file)]);

    run(&session, run_of(&api, ids));

    let refused = results(&session)[0].error.clone().unwrap();
    assert_eq!(refused.code, ErrorCode::HttpScriptFile);
}

/// A run started on a thread of its own.
fn running(session: &Session, asked: RunRequest) -> std::thread::JoinHandle<()> {
    let engine = Arc::clone(&session.engine);
    let runtime = session.runtime.handle().clone();
    std::thread::spawn(move || {
        runtime
            .block_on(run_http_collection(engine, asked))
            .unwrap();
    })
}

fn eventually(what: &str, mut holds: impl FnMut() -> bool) {
    let waited = std::time::Instant::now();
    while !holds() {
        assert!(waited.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_run_is_cancelled_between_two_requests() {
    let session = Session::open();
    let (port, _seen) = server(2);
    let (api, ids) = collection(&session, port, vec![("A", no_script()), ("B", no_script())]);
    let mut asked = run_of(&api, ids);
    asked.delay_ms = 20_000;

    let running = running(&session, asked);
    eventually("the first request ended", || !ended(&session).is_empty());
    assert!(session.call(|e| cancel_http_run(e, "run-1")).unwrap());
    running.join().unwrap();

    assert_eq!(names(&session), ["A"]);
    assert_eq!(finished(&session), (true, false));
    assert!(!session.call(|e| cancel_http_run(e, "run-1")).unwrap());
}

#[test]
fn a_run_cancelled_while_a_request_is_under_way_ends_without_its_result() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| {
        std::thread::sleep(Duration::from_secs(5));
        ok()
    });
    let (api, ids) = collection(&session, port, vec![("A", no_script()), ("B", no_script())]);

    let running = running(&session, run_of(&api, ids));
    eventually("the first request left", || !steps(&session).is_empty());
    eventually("the run ended", || {
        let _ = session.call(|e| cancel_http_run(e, "run-1")).unwrap();
        running.is_finished()
    });
    running.join().unwrap();

    assert!(ended(&session).is_empty());
    assert_eq!(finished(&session), (true, false));
}

#[test]
fn a_data_file_is_read_as_a_csv() {
    let directory = tempfile::tempdir().unwrap();
    let csv = directory.path().join("clients.csv");
    std::fs::write(&csv, "customer,amount\ncus_1,12\ncus_2,8\n").unwrap();
    let session = Session::locked();

    let data = session.wait(|_| read_http_run_data(csv.display().to_string()));

    let data = data.unwrap();
    assert_eq!(data.columns, ["customer", "amount"]);
    assert_eq!(data.rows.len(), 2);
}

#[test]
fn a_data_file_that_gives_nothing_says_why() {
    let directory = tempfile::tempdir().unwrap();
    let session = Session::locked();
    let read = |name: &str| {
        let path = directory.path().join(name).display().to_string();
        session.wait(|_| read_http_run_data(path)).unwrap_err()
    };
    for (name, text, fault) in [
        (
            "empty.csv",
            "customer
",
            "empty",
        ),
        ("broken.json", "[{", "unreadable"),
    ] {
        std::fs::write(directory.path().join(name), text).unwrap();
        let error = read(name);
        assert_eq!(error.code, ErrorCode::HttpRunData);
        assert_eq!(error.params["fault"], fault);
    }
    assert_eq!(read("nowhere.csv").code, ErrorCode::FileAccess);
}

fn entry(id: &str, enabled: bool) -> RunEntry {
    RunEntry {
        id: id.to_string(),
        enabled,
    }
}

#[test]
fn the_order_arranged_is_kept_and_a_request_added_goes_at_its_end() {
    let session = Session::open();
    let (api, ids) = collection(&session, 9, vec![("A", no_script()), ("B", no_script())]);
    let arranged = vec![entry(&ids[1], true), entry(&ids[0], false)];

    session
        .call(|e| save_http_run_order(e, &item(&api), arranged.clone()))
        .unwrap();
    let draft = draft(&api, "C", String::new(), no_script());
    let added = session.call(|e| create_http_request(e, &draft)).unwrap().id;

    let order = session.call(|e| http_run_order(e, &item(&api))).unwrap();
    assert_eq!(order, [&arranged[..], &[entry(&added, true)]].concat());
}

/// The settings dialog saves what it holds, which has no run order.
#[test]
fn the_order_arranged_survives_the_settings_being_saved() {
    let session = Session::open();
    let (api, ids) = collection(&session, 9, vec![("A", no_script()), ("B", no_script())]);
    let arranged = vec![entry(&ids[1], true), entry(&ids[0], true)];
    session
        .call(|e| save_http_run_order(e, &item(&api), arranged.clone()))
        .unwrap();

    session
        .call(|e| save_http_settings(e, &item(&api), ContainerSettings::default()))
        .unwrap();

    let order = session.call(|e| http_run_order(e, &item(&api))).unwrap();
    assert_eq!(order, arranged);
}

/// A request whose script names itself again: the run stops at the cap and says so, where it
/// used to go on until « Cancel » (#1477, N21). Slow — a script host a step — so on demand:
/// `cargo test -p engine --test commands a_run_that_loops -- --ignored`.
#[test]
#[ignore = "a thousand script hosts"]
fn a_run_that_loops_on_one_request_stops_at_the_cap() {
    let session = hosted();
    let cap = engine::http::runner::MAX_STEPS as usize;
    let (port, _seen) = server(cap);
    let again = after("pm.execution.setNextRequest('Poll');");
    let (api, ids) = collection(&session, port, vec![("Poll", again)]);

    run(&session, run_of(&api, ids));

    assert_eq!(ended(&session).len(), cap);
    assert_eq!(finished(&session), (false, true));
}
