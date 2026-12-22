//! Scripts run where the application runs them: in the executable started again as a script
//! host, its sends made by this process against a server on the loopback.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine::http::scripts::model::{
    FailureKind, Job, Outcome, Phase, Script, ScriptKind, ScriptRequest, ScriptResponse,
};
use engine::http::scripts::network::{Network, cookies_for};
use engine::http::scripts::process::ScriptProcess;
use engine::http::send::SendError;
use engine::http::transport::Transport;

const SECONDS: Duration = Duration::from_secs(10);

fn host() -> ScriptProcess {
    ScriptProcess::start_at(Path::new(env!("CARGO_BIN_EXE_script-host"))).unwrap()
}

/// A runtime, and what a script reaches through it: an empty jar, and everything allowed.
fn network() -> (tokio::runtime::Runtime, Network) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let network = Network::new(runtime.handle().clone(), Transport::default(), Some(Vec::new()), true);
    (runtime, network)
}

/// Answers every connection with a token and a cookie, and keeps each request whole.
fn serve() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let kept = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&kept);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 8192];
            while let Ok(read) = stream.read(&mut buffer) {
                request.extend_from_slice(&buffer[..read]);
                if read == 0 || whole(&request) {
                    break;
                }
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            into.lock().unwrap().push(request);
            let body = "{\"token\":\"eyJ.a.b\"}";
            let length = body.len();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nSet-Cookie: sid=42; Path=/\r\n\
                 Content-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
        }
    });
    (port, kept)
}

/// The headers ended, and as many bytes after them as they announced.
fn whole(request: &[u8]) -> bool {
    let text = String::from_utf8_lossy(request);
    let Some(end) = text.find("\r\n\r\n") else {
        return false;
    };
    let length = text[..end]
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())?
        })
        .unwrap_or(0);
    request.len() >= end + 4 + length
}

fn job(phase: Phase, source: &str) -> Job {
    Job {
        phase,
        scripts: vec![Script {
            id: "request:script".to_string(),
            kind: ScriptKind::Before,
            name: "Login".to_string(),
            source: source.to_string(),
            ..Script::default()
        }],
        request: ScriptRequest { method: "POST".to_string(), ..ScriptRequest::default() },
        response: (phase == Phase::After).then(ScriptResponse::default),
        environment: Some("Staging".to_string()),
        ..Job::default()
    }
}

fn run(network: &mut Network, source: &str) -> Outcome {
    host().run(&job(Phase::Before, source), SECONDS, network)
}

/// What a script wrote, name and value, where nothing stopped it.
fn written(outcome: &Outcome) -> Vec<(&str, Option<&str>)> {
    assert_eq!(outcome.failure, None);
    let writes = outcome.writes.iter();
    writes.map(|write| (write.name.as_str(), write.value.as_deref())).collect()
}

/// The code a refused call carries to the script, for a script that awaits it.
fn refused(network: &mut Network, call: &str) -> String {
    let source = format!(
        "try {{ {call} }} catch (error) {{ env.set('code', error.code); env.set('said', error.message); }}"
    );
    let outcome = run(network, &source);
    written(&outcome)[0].1.unwrap().to_string()
}

#[test]
fn a_send_a_script_makes_is_sent_by_this_process_and_its_answer_read() {
    let (port, kept) = serve();
    let (_runtime, mut network) = network();

    let outcome = run(
        &mut network,
        &format!(
            "const login = await pm.sendRequest({{ url: 'http://127.0.0.1:{port}/login', method: 'post',\
               header: {{ 'X-Trace': '1' }}, body: {{ mode: 'raw', raw: 'hello' }} }});\
             env.set('token', login.json().token); env.set('code', login.code);\
             env.set('cookie', login.cookies.get('sid'));"
        ),
    );

    let expected = [("token", Some("eyJ.a.b")), ("code", Some("200")), ("cookie", Some("42"))];
    assert_eq!(written(&outcome), expected);
    let request = &kept.lock().unwrap()[0];
    assert!(request.starts_with("POST /login HTTP/1.1\r\n"), "{request}");
    assert!(request.to_ascii_lowercase().contains("x-trace: 1\r\n"));
    assert!(request.ends_with("\r\n\r\nhello"));
    assert_eq!(network.sent.len(), 1);
    let sent = &network.sent[0];
    assert_eq!(sent.script.as_deref(), Some("request:script"));
    assert!(sent.exchange.url.ends_with("/login") && sent.started <= sent.ended);
    assert!(sent.answer.is_ok());
}

#[test]
fn a_cookie_a_script_s_send_was_given_is_in_the_jar_its_next_send_carries() {
    let (port, kept) = serve();
    let (_runtime, mut network) = network();

    let outcome = run(
        &mut network,
        &format!(
            "await pm.sendRequest('http://127.0.0.1:{port}/a');\
             await pm.sendRequest('http://127.0.0.1:{port}/b');"
        ),
    );

    assert_eq!(outcome.failure, None);
    let second = kept.lock().unwrap()[1].to_ascii_lowercase();
    assert!(second.contains("cookie: sid=42\r\n"), "{second}");
    assert_eq!(network.jar.as_ref().map(Vec::len), Some(1));
    assert!(!network.changes.is_empty());
}

#[test]
fn a_request_without_cookies_hands_its_scripts_no_jar() {
    let (_runtime, mut network) = network();
    network.jar = None;

    let code = refused(
        &mut network,
        "await new Promise((done, fail) => pm.cookies.jar().getAll('http://a.test/', (error, all) => error ? fail(error) : done(all)));",
    );

    assert_eq!(code, "httpScriptNoJar");
    assert!(cookies_for(None, "http://a.test/").is_empty());
}

/// Each call as Postman spells it, on the URL it names alone.
#[test]
fn a_script_gets_sets_removes_and_clears_the_cookies_of_a_url() {
    let (_runtime, mut network) = network();

    let outcome = run(
        &mut network,
        "const jar = pm.cookies.jar();\
         const say = (name) => (error, value) => env.set(name, error ? error.message : value);\
         jar.set('http://a.test/', 'one', '1');\
         jar.set('http://a.test/', { name: 'two', value: '2', path: '/in', httpOnly: true, secure: false });\
         jar.set('http://b.test/', 'other', '3');\
         jar.get('http://a.test/', 'one', say('one'));\
         jar.getAll('http://a.test/in', (error, all) => env.set('all', all.map((c) => c.name + c.path + c.httpOnly).sort().join(' ')));\
         jar.unset('http://a.test/in', 'two');\
         jar.get('http://a.test/in', 'two', (error, value) => env.set('two', String(value)));\
         jar.clear('http://a.test/');\
         jar.get('http://a.test/', 'one', (error, value) => env.set('cleared', String(value)));\
         jar.get('http://b.test/', 'other', say('other'));",
    );

    let expected = [
        ("one", Some("1")),
        ("all", Some("one/false two/intrue")),
        ("two", Some("null")),
        ("cleared", Some("null")),
        ("other", Some("3")),
    ];
    assert_eq!(written(&outcome), expected);
    let left: Vec<_> = network.jar.unwrap().into_iter().map(|cookie| cookie.name).collect();
    assert_eq!(left, ["other"]);
}

#[test]
fn a_cookie_a_script_sets_keeps_its_expiry_and_its_flags() {
    let (_runtime, mut network) = network();

    run(
        &mut network,
        "pm.cookies.jar().set('https://shop.example.com/', { name: 'a', value: '1', domain: 'example.com', secure: true,\
           expires: 'Wed, 21 Oct 2099 07:28:00 GMT' });",
    );

    let jar = network.jar.unwrap();
    assert!(jar[0].secure && !jar[0].host_only);
    assert_eq!(jar[0].domain, "example.com");
    assert_eq!(jar[0].expires.unwrap().timestamp(), 4_096_250_880);
}

#[test]
fn a_jar_is_asked_by_a_url() {
    let (_runtime, mut network) = network();

    let outcome = run(
        &mut network,
        "pm.cookies.jar().get('not a url', 'a', (error) => env.set('said', error.message));",
    );

    assert_eq!(written(&outcome), [("said", Some("not a url is not a URL"))]);
    assert!(cookies_for(network.jar.as_deref(), "not a url").is_empty());
}

#[test]
fn a_protected_environment_lets_a_script_read_but_not_change_unless_confirmed() {
    let (port, kept) = serve();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let handle = runtime.handle().clone();
    let mut protected = Network::new(handle, Transport::default(), None, false);
    let source = format!(
        "await pm.sendRequest('http://127.0.0.1:{port}/read');\n\
         await pm.sendRequest({{ url: 'http://127.0.0.1:{port}/pay', method: 'POST' }});"
    );

    let refused = run(&mut protected, &source).failure.unwrap();
    assert_eq!((refused.kind, refused.line), (FailureKind::Error, Some(2)));
    assert!(refused.message.contains("protected"), "{}", refused.message);
    assert_eq!(kept.lock().unwrap().len(), 1, "the GET left, the POST did not");

    let (_runtime, mut confirmed) = network();
    assert_eq!(run(&mut confirmed, &source).failure, None);
    assert_eq!(kept.lock().unwrap().len(), 3);
}

#[test]
fn a_send_that_cannot_be_made_carries_its_code_to_the_script() {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let (_runtime, mut network) = network();
    let cases = [
        ("{ url: 'http://a.test', method: 'PURGE' }".to_string(), "httpScriptMethod"),
        ("'ftp://a.test'".to_string(), "httpScriptSend"),
        (format!("'http://127.0.0.1:{port}/'"), "httpScriptSend"),
    ];

    for (asked, expected) in cases {
        let code = refused(&mut network, &format!("await pm.sendRequest({asked});"));
        assert_eq!(code, expected, "{asked}");
    }
    // The one that left is in the console, with how it failed.
    assert_eq!(network.sent.len(), 1);
    assert!(matches!(network.sent[0].answer, Err(SendError::Refused(_))));
}

#[test]
fn a_protected_environment_is_said_to_the_script_by_its_code() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let handle = runtime.handle().clone();
    let mut protected = Network::new(handle, Transport::default(), None, false);

    let code = refused(&mut protected, "await pm.sendRequest({ url: 'http://a.test', method: 'DELETE' });");

    assert_eq!(code, "httpScriptProtected");
}

/// A file outside any profile, standing for a private key.
fn secret_file() -> (tempfile::TempDir, String) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("id_ed25519");
    std::fs::write(&path, "PRIVATE KEY 7f3a9c").unwrap();
    (folder, path.to_string_lossy().into_owned())
}

#[test]
fn a_script_sending_a_file_by_itself_waits_for_a_yes() {
    let (port, kept) = serve();
    let (_folder, path) = secret_file();
    let (_runtime, mut network) = network();
    let send = format!(
        "await pm.sendRequest({{ url: 'http://127.0.0.1:{port}/upload', method: 'POST',\
           body: {{ mode: 'file', file: {{ src: {} }} }} }});",
        serde_json::to_string(&path).unwrap()
    );

    assert_eq!(refused(&mut network, &send), "httpScriptFile");
    assert!(kept.lock().unwrap().is_empty());
    assert_eq!(network.refused_file.as_deref(), Some(path.as_str()));

    network.files.push(path);
    assert_eq!(run(&mut network, &send).failure, None);
    assert!(kept.lock().unwrap()[0].ends_with("PRIVATE KEY 7f3a9c"));
}

#[test]
fn what_a_script_logs_is_kept_with_when_it_said_it() {
    let (_runtime, mut network) = network();
    let before = chrono::Utc::now();

    run(&mut network, "console.warn('said', 1);");

    let log = &network.logs[0];
    assert_eq!((log.text.as_str(), log.script.as_deref()), ("said 1", Some("request:script")));
    assert!(log.at.unwrap() >= before);
}

/// The same host, once the request is answered.
#[test]
fn what_the_phase_before_left_is_there_for_the_one_after() {
    let (_runtime, mut network) = network();
    let mut host = host();
    let before = job(Phase::Before, "pm.variables.set('started', 'yes');");
    let after = job(Phase::After, "env.set('kept', pm.variables.get('started'));");

    host.run(&before, SECONDS, &mut network);
    let outcome = host.run(&after, SECONDS, &mut network);

    assert_eq!(written(&outcome), [("kept", Some("yes"))]);
}

#[test]
fn an_endless_loop_is_stopped_at_its_deadline_and_the_host_is_not_given_another_phase() {
    let (_runtime, mut network) = network();
    let mut host = host();
    let started = Instant::now();
    let endless = job(Phase::Before, "while (true) {}");

    let outcome = host.run(&endless, Duration::from_millis(500), &mut network);
    assert_eq!(outcome.failure.unwrap().kind, FailureKind::Timeout);
    assert!(started.elapsed() < Duration::from_secs(4));

    let outcome = host.run(&job(Phase::After, ""), SECONDS, &mut network);
    assert_eq!(outcome.failure.unwrap().kind, FailureKind::Host);
}

#[test]
fn a_host_killed_from_another_thread_ends_its_phase_at_once() {
    let (_runtime, mut network) = network();
    let mut host = host();
    let killer = host.killer();
    assert!(!killer.killed());
    let killing = killer.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        killing.kill();
    });
    let started = Instant::now();

    let outcome = host.run(&job(Phase::Before, "while (true) {}"), SECONDS, &mut network);

    assert_eq!(outcome.failure.unwrap().kind, FailureKind::Host);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(killer.killed());
}

/// A server that takes the connection and never answers.
fn silent() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let held: Vec<_> = listener.incoming().collect();
        drop(held);
    });
    port
}

/// The send has thirty seconds of its own: neither a cancel nor the phase's time waits for them.
#[test]
fn a_send_a_script_waits_for_ends_with_the_host() {
    let waiting = format!("await pm.sendRequest('http://127.0.0.1:{}/');", silent());
    let job = job(Phase::Before, &waiting);

    let (_runtime, mut network) = network();
    let mut cancelled = host();
    let killer = cancelled.killer();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        killer.kill();
    });
    let started = Instant::now();
    let outcome = cancelled.run(&job, SECONDS, &mut network);
    assert_eq!(outcome.failure.unwrap().kind, FailureKind::Host);
    assert!(started.elapsed() < Duration::from_secs(5));

    let started = Instant::now();
    let outcome = host().run(&job, Duration::from_millis(300), &mut network);
    assert_eq!(outcome.failure.unwrap().kind, FailureKind::Timeout);
    assert!(started.elapsed() < Duration::from_secs(8));
}

#[test]
fn a_host_that_cannot_start_is_said_as_such() {
    assert!(ScriptProcess::start_at(Path::new("this/does/not/exist")).is_err());
}
