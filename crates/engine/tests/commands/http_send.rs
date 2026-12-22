//! Sending, against a server on the loopback: what left, what came back, and every way it fails.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use engine::error::{AppError, ErrorCode};
use engine::http::codegen::{CodeOptions, CodeTarget};
use engine::http::environments::{EnvironmentPatch, Variable, VariableKind};
use engine::http::graphql::{GraphqlDocument, QueryFault};
use engine::http::history::HistoryItem;
use engine::http::model::{
    ContainerSettings, FormPart, HttpItem, HttpItemKind, HttpMethod, HttpRequestDraft, KeyPlace, KeyValue,
    RequestAuth, RequestBody, RequestDocument, RequestKind,
};
use engine::http::send::{
    ImpliedSource, KEPT_LIMIT, NoteText, SENT_FILE_MEGABYTES, SHOWN_LIMIT, SendRequest, SentBody,
    SentResponse, USER_AGENT,
};
use engine::http::transport::TransportSettings;
use engine::http::variables::VariableScope;
use engine::http::{
    CodeRequestOf, VariablesRequest, add_graphql_variables, cancel_http_send, clear_http_cookies,
    clear_http_history, count_http_cookies, count_http_history, create_http_collection,
    create_http_environment, create_http_folder, create_http_request, delete_http_cookie,
    delete_http_cookie_domain, delete_http_history_entry, delete_http_item, describe_graphql,
    forget_http_response, generate_http_code, http_cookies, http_history, http_history_draft,
    http_history_entry, http_history_onto_request, http_response_image, http_response_note, http_variables,
    implied_http_headers, restore_http_history_entry, save_http_environment, save_http_globals,
    save_http_response, save_http_settings, send_http_request,
};
use engine::notes::language::Language;

use super::{Session, code};

/// What the server read: the request line and headers, then the body.
pub(super) struct Seen {
    pub(super) head: String,
    pub(super) body: Vec<u8>,
}

pub(super) fn read_request(stream: &mut TcpStream) -> Seen {
    let mut bytes = Vec::new();
    let mut buffer = [0; 4096];
    let end = loop {
        let read = stream.read(&mut buffer).unwrap();
        bytes.extend_from_slice(&buffer[..read]);
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end + 4;
        }
        assert!(read > 0, "the request ended before its headers");
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    while bytes.len() < end + length {
        let read = stream.read(&mut buffer).unwrap();
        bytes.extend_from_slice(&buffer[..read]);
    }
    Seen { head, body: bytes[end..end + length].to_vec() }
}

/// Answers each connection with what `answer` writes for it, and reports what it read.
pub(super) fn serve(
    connections: usize,
    answer: impl Fn(&Seen, u16) -> Vec<u8> + Send + 'static,
) -> (u16, mpsc::Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (seen, received) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming().take(connections) {
            let mut stream = stream.unwrap();
            let request = read_request(&mut stream);
            // A client that gave up — its delay ran out, it was cancelled — is not waited for.
            let _ = stream.write_all(&answer(&request, port));
            let _ = stream.flush();
            let _ = seen.send(request);
        }
    });
    (port, received)
}

/// A header of what the server read, by its name whatever its case.
pub(super) fn header_of(seen: &Seen, name: &str) -> Option<String> {
    seen.head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim().to_string())
    })
}

pub(super) fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    write!(out, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len()).unwrap();
    for (name, value) in headers {
        write!(out, "{name}: {value}\r\n").unwrap();
    }
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(body);
    out
}

pub(super) fn request(url: &str) -> SendRequest {
    SendRequest {
        id: "tab-1".to_string(),
        kind: RequestKind::Http,
        method: HttpMethod::Get,
        document: RequestDocument { url: url.to_string(), ..RequestDocument::default() },
        collection_id: None,
        folder_id: None,
        name: "Ping".to_string(),
        request_id: None,
        environment_id: None,
        confirmed: false,
        files: Vec::new(),
    }
}

fn send(session: &Session, request: SendRequest) -> Result<SentResponse, AppError> {
    session.wait(|e| send_http_request(e, request))
}

/// A `GET` of `path` on the loopback server, answered.
fn fetched(session: &Session, port: u16, path: &str) -> SentResponse {
    send(session, request(&format!("http://127.0.0.1:{port}{path}"))).unwrap()
}

fn row(key: &str, value: &str) -> KeyValue {
    KeyValue { key: key.to_string(), value: value.to_string(), ..KeyValue::default() }
}

fn off(key: &str) -> KeyValue {
    KeyValue { enabled: false, ..row(key, "") }
}

/// A collection handing `settings` down, by its id.
fn collection_with(session: &Session, settings: ContainerSettings) -> String {
    let id = session.call(|e| create_http_collection(e, "API")).unwrap().id;
    hand_down(session, HttpItemKind::Collection, &id, settings);
    id
}

fn hand_down(session: &Session, kind: HttpItemKind, id: &str, settings: ContainerSettings) {
    let item = HttpItem { kind, id: id.to_string() };
    session.call(|e| save_http_settings(e, &item, settings)).unwrap();
}

fn variables_of(variables: Vec<Variable>) -> ContainerSettings {
    ContainerSettings { variables, ..ContainerSettings::default() }
}

fn headers_of(headers: Vec<KeyValue>) -> ContainerSettings {
    ContainerSettings { headers, ..ContainerSettings::default() }
}

/// A port nothing listens on.
fn closed_port() -> u16 {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    closed.local_addr().unwrap().port()
}

/// A server that takes the connections and never answers.
fn silent(connections: usize) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let held: Vec<_> = listener.incoming().take(connections).collect();
        thread::sleep(Duration::from_secs(20));
        drop(held);
    });
    port
}

fn params(failed: &AppError) -> String {
    failed
        .params
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The history, newest first.
fn history(session: &Session) -> Vec<HistoryItem> {
    session
        .call(|e| http_history(e, 0))
        .unwrap()
        .into_iter()
        .flat_map(|day| day.items)
        .collect()
}

fn jar(session: &Session) -> Vec<String> {
    let mut names: Vec<String> = session
        .call(http_cookies)
        .unwrap()
        .into_iter()
        .flat_map(|domain| domain.cookies)
        .map(|stored| stored.cookie.name)
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn a_send_answers_locked_before_a_library_is_open() {
    let session = Session::locked();

    let answer = send(&session, request("http://127.0.0.1:9/"));

    assert_eq!(code(answer), ErrorCode::Locked);
}

#[test]
fn a_request_leaves_with_what_its_collection_hands_down_and_its_body() {
    let session = Session::open();
    let api = collection_with(
        &session,
        ContainerSettings {
            auth: RequestAuth::Bearer { token: "s3cret".to_string() },
            ..headers_of(vec![row("Accept", "application/json")])
        },
    );
    let (port, seen) = serve(1, |_, _| response("200 OK", &[], b""));
    let mut sent = request(&format!("http://127.0.0.1:{port}/users?page=1"));
    sent.method = HttpMethod::Post;
    sent.collection_id = Some(api);
    sent.document.body = RequestBody::Json { text: "{\"name\":\"Ada\"}".to_string() };

    let answer = send(&session, sent).unwrap();

    let seen = seen.recv().unwrap();
    assert!(seen.head.starts_with("POST /users?page=1 HTTP/1.1\r\n"));
    for (name, value) in [
        ("authorization", "Bearer s3cret"),
        ("accept", "application/json"),
        ("content-type", "application/json"),
    ] {
        assert_eq!(header_of(&seen, name).as_deref(), Some(value), "{name}");
    }
    assert_eq!(seen.body, b"{\"name\":\"Ada\"}");
    // The exchange says the same: what the timeline shows is what left.
    assert_eq!(answer.exchange.method, HttpMethod::Post);
    let shown = row("Authorization", "Bearer s3cret");
    assert!(answer.exchange.headers.contains(&shown));
    let text = "{\"name\":\"Ada\"}".to_string();
    assert_eq!(answer.exchange.body, SentBody::Text { text });
}

#[test]
fn every_method_leaves_as_itself() {
    let session = Session::open();
    let methods = [
        (HttpMethod::Get, "GET"),
        (HttpMethod::Post, "POST"),
        (HttpMethod::Put, "PUT"),
        (HttpMethod::Patch, "PATCH"),
        (HttpMethod::Delete, "DELETE"),
        (HttpMethod::Head, "HEAD"),
        (HttpMethod::Options, "OPTIONS"),
    ];
    let (port, seen) = serve(methods.len(), |_, _| response("204 No Content", &[], b""));

    for (method, word) in methods {
        let mut sent = request(&format!("http://127.0.0.1:{port}/a"));
        sent.method = method;
        send(&session, sent).unwrap();
        let head = seen.recv().unwrap().head;
        assert!(head.starts_with(&format!("{word} /a ")), "{head}");
    }
}

/// A request copied from a browser asks for the compressions a browser reads, and an old server
/// answers in the charset it names.
#[test]
fn an_answer_is_read_through_its_compression_and_its_charset() {
    let session = Session::open();
    // `{"said":"déjà vu"}` in Latin-1, by zlib.
    let deflated = [
        0x78, 0x9c, 0xab, 0x56, 0x2a, 0x4e, 0xcc, 0x4c, 0x51, 0xb2, 0x52, 0x4a, 0x79, 0x99, 0xf5, 0x40, 0xa1,
        0xac, 0x54, 0xa9, 0x16, 0x00, 0x3f, 0x9f, 0x06, 0xfe,
    ];
    let (port, _seen) = serve(1, move |_, _| {
        let headers =
            [("Content-Type", "application/json; charset=iso-8859-1"), ("Content-Encoding", "deflate")];
        response("200 OK", &headers, &deflated)
    });

    let answer = send(&session, request(&format!("http://127.0.0.1:{port}/"))).unwrap();

    assert_eq!(answer.body, "{\"said\":\"déjà vu\"}");
    assert_eq!(answer.pretty.as_deref(), Some("{\n  \"said\": \"déjà vu\"\n}"));
    let coding = answer
        .headers
        .iter()
        .find(|header| header.key.eq_ignore_ascii_case("content-encoding"));
    assert_eq!(coding.unwrap().value, "deflate", "the headers are shown as received");
}

#[test]
fn an_answer_says_its_status_its_body_laid_out_and_its_cookies() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| {
        response(
            "201 Created",
            &[("Content-Type", "application/json"), ("Set-Cookie", "session=abc; Path=/; HttpOnly")],
            b"{\"id\":7}",
        )
    });

    let answer = fetched(&session, port, "/");

    assert_eq!((answer.status, answer.reason.as_str()), (201, "Created"));
    assert_eq!((answer.body.as_str(), answer.size), ("{\"id\":7}", 8));
    assert!(!answer.binary && !answer.cut && !answer.incomplete);
    assert_eq!(answer.language, Language::Json);
    assert_eq!(answer.pretty.as_deref(), Some("{\n  \"id\": 7\n}"));
    assert_eq!(answer.cookies.len(), 1);
    assert!(answer.cookies[0].http_only);
    let typed = row("content-type", "application/json");
    assert!(answer.headers.contains(&typed));
}

#[test]
fn a_status_with_no_words_of_its_own_says_none() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("299 Whatever", &[], b""));

    let answer = fetched(&session, port, "/");

    assert_eq!((answer.status, answer.reason.as_str()), (299, ""));
}

fn variable(name: &str, value: &str) -> Variable {
    Variable { name: name.to_string(), value: value.to_string(), ..Variable::default() }
}

/// A request in a folder of a collection, each level setting variables, sent with Staging
/// over globals that would send it nowhere.
fn layered(session: &Session, port: u16) -> SendRequest {
    let api = collection_with(session, variables_of(vec![variable("tenant", "acme"), variable("page", "9")]));
    let invoices = session.call(|e| create_http_folder(e, &api, None, "Factures")).unwrap().id;
    let page = variables_of(vec![variable("page", "3")]);
    hand_down(session, HttpItemKind::Folder, &invoices, page);
    let staging = session.call(|e| create_http_environment(e, "Staging")).unwrap();
    let mut token = variable("token", "t0k3n");
    token.kind = VariableKind::Secret;
    let patch = EnvironmentPatch {
        variables: Some(vec![
            variable("baseUrl", &format!("http://127.0.0.1:{port}")),
            token,
            variable("tenant", "staging-tenant"),
        ]),
        ..EnvironmentPatch::default()
    };
    session.call(|e| save_http_environment(e, &staging.id, &patch)).unwrap();
    session
        .call(|e| save_http_globals(e, &[variable("baseUrl", "http://nowhere.invalid")]))
        .unwrap();

    let mut sent = request("{{baseUrl}}/invoices?page={{page}}&size={{size}}");
    sent.method = HttpMethod::Post;
    sent.collection_id = Some(api);
    sent.folder_id = Some(invoices);
    sent.environment_id = Some(staging.id);
    sent.document.variables = vec![variable("size", "50")];
    sent.document.headers = vec![row("X-Tenant", "{{tenant}}")];
    sent.document.auth = RequestAuth::Bearer { token: "{{token}}".to_string() };
    sent.document.body = RequestBody::Json { text: r#"{"tenant":"{{tenant}}"}"#.to_string() };
    sent
}

/// The request's own, a folder's, the collection's, the environment chosen, the globals.
#[test]
fn a_variable_is_listed_with_the_nearest_level_that_sets_it() {
    let session = Session::open();
    let sent = layered(&session, 9);
    let asked = VariablesRequest {
        kind: RequestKind::Http,
        document: sent.document,
        collection_id: sent.collection_id,
        folder_id: sent.folder_id,
        environment_id: sent.environment_id,
    };

    let used = session.call(|e| http_variables(e, asked)).unwrap();

    let scopes: Vec<(&str, Option<VariableScope>)> = used
        .iter()
        .map(|known| {
            let scope = known.resolved.as_ref().map(|found| found.scope);
            (known.name.as_str(), scope)
        })
        .collect();
    assert_eq!(
        scopes,
        [
            ("baseUrl", Some(VariableScope::Environment)),
            ("page", Some(VariableScope::Folder)),
            ("size", Some(VariableScope::Request)),
            // The collection is nearer than the environment.
            ("tenant", Some(VariableScope::Collection)),
            ("token", Some(VariableScope::Environment)),
        ]
    );
}

#[test]
fn a_variable_is_sent_as_the_nearest_level_sets_it_everywhere_it_is_written() {
    let session = Session::open();
    let (port, seen) = serve(1, |_, _| response("200 OK", &[], b"ok"));
    let sent = layered(&session, port);

    send(&session, sent).unwrap();

    let seen = seen.recv().unwrap();
    let line = "POST /invoices?page=3&size=50 HTTP/1.1\r\n";
    assert!(seen.head.starts_with(line), "{}", seen.head);
    assert_eq!(header_of(&seen, "x-tenant").as_deref(), Some("acme"));
    let auth = header_of(&seen, "authorization");
    assert_eq!(auth.as_deref(), Some("Bearer t0k3n"));
    assert_eq!(seen.body, br#"{"tenant":"acme"}"#);
}

#[test]
fn an_environment_gone_since_leaves_the_globals_alone() {
    let session = Session::open();
    let (port, seen) = serve(1, |_, _| response("200 OK", &[], b""));
    let base = variable("baseUrl", &format!("http://127.0.0.1:{port}"));
    session.call(|e| save_http_globals(e, &[base])).unwrap();
    let staging = session.call(|e| create_http_environment(e, "Staging")).unwrap();
    let elsewhere = EnvironmentPatch {
        variables: Some(vec![variable("baseUrl", "http://nowhere.invalid")]),
        ..EnvironmentPatch::default()
    };
    session.call(|e| save_http_environment(e, &staging.id, &elsewhere)).unwrap();
    let mut sent = request("{{baseUrl}}/a");
    sent.environment_id = Some("gone".to_string());

    send(&session, sent).unwrap();

    assert!(seen.recv().unwrap().head.starts_with("GET /a "));
}

/// The server that echoes the token included.
#[test]
fn a_secret_variable_shows_by_its_name_once_the_request_left() {
    let session = Session::open();
    let (port, seen) = serve(1, |seen, _| response("200 OK", &[], seen.head.as_bytes()));
    let sent = layered(&session, port);

    let answer = send(&session, sent).unwrap();

    assert!(seen.recv().unwrap().head.contains("t0k3n"));
    let shown = row("Authorization", "Bearer {{token}}");
    assert!(answer.exchange.headers.contains(&shown));
    let id = history(&session)[0].id.clone();
    let entry = session.call(|e| http_history_entry(e, &id)).unwrap();
    let kept = format!("{entry:?}");
    assert!(!kept.contains("t0k3n"), "{kept}");
    assert!(kept.contains("{{token}}"));
}

#[test]
fn the_history_says_which_environment_a_send_left_with() {
    let session = Session::open();
    let (port, _seen) = serve(2, |_, _| response("200 OK", &[], b""));
    let sent = layered(&session, port);

    send(&session, sent).unwrap();
    fetched(&session, port, "/");

    let names: Vec<Option<String>> = history(&session)
        .into_iter()
        .map(|item| item.summary.environment.map(|sent| sent.name))
        .collect();
    assert_eq!(names, [None, Some("Staging".to_string())]);
}

fn code_of(sent: SendRequest, target: CodeTarget, include_secrets: bool) -> CodeRequestOf {
    CodeRequestOf {
        target,
        options: CodeOptions {
            resolve_variables: true,
            include_secrets,
            multiline: false,
            follow_redirects: false,
        },
        kind: sent.kind,
        method: sent.method,
        document: sent.document,
        collection_id: sent.collection_id,
        folder_id: sent.folder_id,
        environment_id: sent.environment_id,
    }
}

#[test]
fn a_request_is_written_as_code_from_the_levels_a_send_resolves_from() {
    let session = Session::open();
    let sent = layered(&session, 8080);

    let asked = code_of(sent, CodeTarget::Curl, false);
    let written = session.call(|e| generate_http_code(e, asked)).unwrap();

    let start = "curl --request POST --url 'http://127.0.0.1:8080/invoices?page=3&size=50'";
    assert!(written.code.starts_with(start), "{}", written.code);
    assert!(written.code.contains("'Authorization: Bearer {{token}}'"));
    assert!(written.code.contains("'X-Tenant: acme'"));
    assert_eq!(written.secrets, ["token"]);
    assert_eq!(written.language, Language::Sh);
}

#[test]
fn a_secret_is_written_in_the_code_only_when_asked_for_in_clear() {
    let session = Session::open();
    let sent = layered(&session, 8080);

    let asked = code_of(sent, CodeTarget::Powershell, true);
    let written = session.call(|e| generate_http_code(e, asked)).unwrap();

    assert!(written.code.contains("'Bearer t0k3n'"), "{}", written.code);
    assert!(written.secrets.is_empty());
    assert_eq!(written.language, Language::Ps1);
}

#[test]
fn a_variable_set_nowhere_stops_the_send_by_its_name_and_records_nothing() {
    let session = Session::open();
    let mut sent = request("http://127.0.0.1:9/tenants/{{tenantId}}");
    sent.document.variables = vec![variable("other", "1")];

    let refused = send(&session, sent).unwrap_err();

    assert_eq!(refused.code, ErrorCode::HttpVariable);
    assert_eq!(params(&refused), "name=tenantId");
    assert!(history(&session).is_empty());
}

/// `api.github.com` answers 403 to a request that names no agent.
#[test]
fn a_request_names_the_application_as_the_editor_lists_it() {
    let session = Session::open();
    let (port, seen) = serve(1, |_, _| response("200 OK", &[], b"ok"));
    let plain = request(&format!("http://127.0.0.1:{port}/events"));

    let listed = session
        .call(|e| implied_http_headers(e, RequestKind::Http, &plain.document, None, None))
        .unwrap();
    let answer = send(&session, plain).unwrap();

    let listed: Vec<(String, String, ImpliedSource)> = listed
        .into_iter()
        .map(|header| (header.name, header.value, header.source))
        .collect();
    let host = format!("127.0.0.1:{port}");
    let expected = [
        ("User-Agent", USER_AGENT.to_string(), ImpliedSource::Default),
        ("Accept", "*/*".to_string(), ImpliedSource::Default),
        ("Host", host, ImpliedSource::Url),
    ];
    assert_eq!(listed, expected.map(|(name, value, by)| (name.to_string(), value, by)));
    let seen = seen.recv().unwrap();
    for (name, value, _) in listed {
        assert_eq!(header_of(&seen, &name), Some(value), "{name}");
    }
    let shown = row("User-Agent", USER_AGENT);
    assert!(answer.exchange.headers.contains(&shown));
}

#[test]
fn a_collection_names_another_agent_and_the_request_its_own_over_it() {
    let session = Session::open();
    let (port, seen) = serve(2, |_, _| response("200 OK", &[], b"ok"));
    let api = collection_with(&session, headers_of(vec![row("User-Agent", "Equipe/1")]));
    let mut placed = request(&format!("http://127.0.0.1:{port}/"));
    placed.collection_id = Some(api.clone());
    let mut own = placed.clone();
    own.document.headers = vec![row("User-Agent", "curl/8.5.0")];

    let listed = session
        .call(|e| {
            let api = Some(api.clone());
            implied_http_headers(e, RequestKind::Http, &placed.document, api, None)
        })
        .unwrap();
    send(&session, placed).unwrap();
    send(&session, own).unwrap();

    assert_eq!(listed[0].source, ImpliedSource::Above);
    assert_eq!(listed[0].from.as_ref().unwrap().name, "API");
    let agents = [seen.recv().unwrap(), seen.recv().unwrap()];
    let agents = agents.map(|seen| header_of(&seen, "user-agent").unwrap());
    assert_eq!(agents, ["Equipe/1", "curl/8.5.0"]);
}

#[test]
fn an_agent_switched_off_in_the_request_or_above_it_sends_none() {
    let session = Session::open();
    let (port, seen) = serve(2, |_, _| response("200 OK", &[], b"ok"));
    let api = collection_with(&session, headers_of(vec![off("User-Agent")]));
    let mut own = request(&format!("http://127.0.0.1:{port}/"));
    own.document.headers = vec![off("User-Agent")];
    let mut above = request(&format!("http://127.0.0.1:{port}/"));
    above.collection_id = Some(api);

    send(&session, own).unwrap();
    send(&session, above).unwrap();

    for _ in 0..2 {
        assert_eq!(header_of(&seen.recv().unwrap(), "user-agent"), None);
    }
}

#[test]
fn a_body_past_what_is_shown_is_cut_and_its_size_is_whole() {
    let session = Session::open();
    // Cut on a character, never inside one: `é` is two bytes over the edge.
    let served = format!("{}é tail", "a".repeat(SHOWN_LIMIT - 1));
    let size = served.len();
    let (port, _seen) =
        serve(1, move |_, _| response("200 OK", &[("Content-Type", "text/plain")], served.as_bytes()));

    let answer = fetched(&session, port, "/");

    assert!(answer.cut && !answer.incomplete && !answer.binary);
    assert_eq!(answer.body, "a".repeat(SHOWN_LIMIT - 1));
    assert_eq!(answer.size as usize, size);
}

#[test]
fn a_json_body_past_what_is_shown_is_not_laid_out() {
    let session = Session::open();
    let served = format!("\"{}\"", "a".repeat(SHOWN_LIMIT));
    let (port, _seen) = serve(1, move |_, _| {
        let json = [("Content-Type", "application/json")];
        response("200 OK", &json, served.as_bytes())
    });

    assert_eq!(fetched(&session, port, "/").pretty, None);
}

#[test]
fn a_reading_stops_at_what_is_kept_and_says_so() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| {
        let text = [("Content-Type", "text/plain")];
        response("200 OK", &text, &vec![b'a'; KEPT_LIMIT + 1])
    });

    let answer = fetched(&session, port, "/");

    assert!(answer.cut && answer.incomplete);
    assert_eq!(answer.size as usize, KEPT_LIMIT);
}

#[test]
fn a_body_is_saved_whole_to_a_file_until_its_tab_lets_it_go() {
    let session = Session::open();
    let large = vec![b'a'; SHOWN_LIMIT + 10];
    let served = large.clone();
    let (port, _seen) = serve(1, move |_, _| response("200 OK", &[], &served));
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("body.txt");
    let save = |id: &str| {
        let (id, target) = (id.to_string(), path.to_string_lossy().into_owned());
        session.wait(|e| save_http_response(e, id, target)).unwrap()
    };
    fetched(&session, port, "/");

    assert!(!save("another-tab"));
    assert!(save("tab-1"));
    assert_eq!(std::fs::read(&path).unwrap(), large);
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);

    session.call(|e| forget_http_response(e, "tab-1")).unwrap();
    assert!(!save("tab-1"));
}

#[test]
fn a_body_that_cannot_be_saved_names_why() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"a"));
    fetched(&session, port, "/");
    let nowhere = tempfile::tempdir().unwrap().path().join("gone").join("a");
    let target = nowhere.to_string_lossy().into_owned();

    let blank = session.wait(|e| save_http_response(e, "tab-1".to_string(), " ".to_string()));
    let failed = session.wait(|e| save_http_response(e, "tab-1".to_string(), target));

    assert_eq!(code(blank), ErrorCode::InvalidInput);
    assert_eq!(code(failed), ErrorCode::FileAccess);
}

#[test]
fn an_image_is_kept_as_bytes_not_shown_as_text() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| {
        let typed = [("Content-Type", "image/png; q=1")];
        response("200 OK", &typed, &[0x89, b'P', b'N', b'G'])
    });

    let answer = fetched(&session, port, "/a.png");
    let image = session.wait(|e| http_response_image(e, "tab-1".to_string()));

    assert!(answer.binary && answer.cut);
    assert_eq!((answer.body.as_str(), answer.size), ("", 4));
    let image = image.unwrap();
    assert_eq!(image.as_deref(), Some("data:image/png;base64,iVBORw=="));
}

#[test]
fn an_answer_that_is_no_image_or_too_heavy_is_shown_as_none() {
    let session = Session::open();
    let (port, _seen) = serve(3, |seen, _| {
        if seen.head.starts_with("GET /heavy ") {
            let png = [("Content-Type", "image/png")];
            response("200 OK", &png, &vec![0; 10 * 1024 * 1024 + 1])
        } else if seen.head.starts_with("GET /text ") {
            response("200 OK", &[("Content-Type", "text/plain")], b"a")
        } else {
            response("200 OK", &[], b"a")
        }
    });
    let image = || {
        let id = "tab-1".to_string();
        session.wait(|e| http_response_image(e, id)).unwrap()
    };

    assert_eq!(image(), None);
    for path in ["/heavy", "/text", "/untyped"] {
        fetched(&session, port, path);
        assert_eq!(image(), None, "{path}");
    }
}

fn note(session: &Session, id: Option<&str>, answer: &SentResponse, text: &str) -> NoteText {
    let (id, exchange) = (id.map(str::to_string), answer.exchange.clone());
    session.wait(|e| http_response_note(e, id, exchange, text.to_string())).unwrap()
}

/// An echo service says the token back. A run's answer is kept under no id: its exchange says
/// what left.
#[test]
fn a_note_made_of_an_answer_masks_the_auth_the_server_said_back() {
    let session = Session::open();
    let (port, _seen) = serve(1, |seen, _| {
        let auth = header_of(seen, "authorization").unwrap_or_default();
        response("200 OK", &[], format!("Authorization: {auth}").as_bytes())
    });
    let mut echo = request(&format!("http://127.0.0.1:{port}/anything"));
    echo.document.auth = RequestAuth::Bearer { token: "jeton-collection".to_string() };

    let answer = send(&session, echo).unwrap();

    assert_eq!(answer.body, "Authorization: Bearer jeton-collection");
    for id in [Some("tab-1"), None] {
        let kept = note(&session, id, &answer, &answer.body);
        assert_eq!(kept.text, "Authorization: ••••••••");
        assert!(kept.masked);
    }
    assert!(!note(&session, None, &answer, "plain").masked);
}

/// Its name is its own: only the send knows the header holds a key.
#[test]
fn a_note_made_of_an_answer_masks_an_api_key_of_any_name() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"s3cret-key"));
    let mut keyed = request(&format!("http://127.0.0.1:{port}/"));
    keyed.document.auth = RequestAuth::ApiKey {
        name: "X-Custom".to_string(),
        value: "s3cret-key".to_string(),
        place: KeyPlace::Header,
    };

    let answer = send(&session, keyed).unwrap();

    let kept = note(&session, Some("tab-1"), &answer, &answer.body);
    assert_eq!(kept.text, "••••••••");
}

#[test]
fn a_note_made_of_an_answer_writes_a_secret_variable_as_its_name() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"t0k3n"));
    let mut sent = layered(&session, port);
    sent.document.auth = RequestAuth::None;

    let answer = send(&session, sent).unwrap();

    let kept = note(&session, Some("tab-1"), &answer, "is t0k3n");
    assert_eq!(kept.text, "is {{token}}");
}

#[test]
fn a_multipart_file_part_is_sent_with_the_type_of_its_file() {
    let session = Session::open();
    let directory = tempfile::tempdir().unwrap();
    let file = |name: &str| {
        let path = directory.path().join(name);
        std::fs::write(&path, b"bytes").unwrap();
        FormPart {
            key: name.to_string(),
            value: path.to_string_lossy().into_owned(),
            file: true,
            ..FormPart::default()
        }
    };
    let text = FormPart { key: "title".to_string(), value: "Facture".to_string(), ..FormPart::default() };
    let (port, seen) = serve(1, |_, _| response("200 OK", &[], b""));
    let mut upload = request(&format!("http://127.0.0.1:{port}/upload"));
    upload.method = HttpMethod::Post;
    upload.document.body =
        RequestBody::Multipart { parts: vec![text, file("image-test.png"), file("notes.unknown")] };

    let answer = send(&session, upload).unwrap();

    let body = String::from_utf8(seen.recv().unwrap().body).unwrap();
    let after = |named: &str| {
        let from = &body[body.find(named).unwrap()..];
        from.lines().nth(1).unwrap_or_default().to_string()
    };
    let png = "Content-Type: image/png";
    assert_eq!(after("filename=\"image-test.png\""), png);
    let unknown = "Content-Type: application/octet-stream";
    assert_eq!(after("filename=\"notes.unknown\""), unknown);
    let title = "name=\"title\"\r\n\r\nFacture\r\n";
    assert!(body.contains(title), "{body}");
    let fields = ["title", "image-test.png", "notes.unknown"].map(str::to_string);
    let fields = fields.to_vec();
    assert_eq!(answer.exchange.body, SentBody::Multipart { fields });
}

/// The client's hello answered in plain text. ⚠️ Closed before the client reads, the connection
/// is reset on Windows, and the reset is all the client sees.
fn plain_over_tls() -> u16 {
    let plain = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = plain.local_addr().unwrap().port();
    thread::spawn(move || {
        let (mut stream, _) = plain.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
        thread::sleep(Duration::from_secs(2));
    });
    port
}

/// `.invalid` is reserved never to resolve.
#[test]
fn a_send_that_fails_says_why_by_a_code() {
    let session = Session::open();
    let closed = format!("http://127.0.0.1:{}/", closed_port());
    let plain = format!("https://127.0.0.1:{}/", plain_over_tls());
    for (url, expected) in [
        ("ftp://example.com", ErrorCode::HttpInvalidUrl),
        ("http://example.invalid/", ErrorCode::HttpUnresolved),
        (&closed, ErrorCode::HttpRefused),
        (&plain, ErrorCode::HttpTls),
    ] {
        assert_eq!(code(send(&session, request(url))), expected, "{url}");
    }
}

/// Closed without an answer: no known cause, so its own words are said.
#[test]
fn a_network_failure_of_no_known_kind_says_its_cause() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| Vec::new());

    let failed = send(&session, request(&format!("http://127.0.0.1:{port}/"))).unwrap_err();

    assert_eq!(failed.code, ErrorCode::HttpNetwork);
    assert!(!failed.params["cause"].is_empty());
}

#[test]
fn what_cannot_be_composed_is_refused_with_what_to_mend() {
    let session = Session::open();
    let directory = tempfile::tempdir().unwrap();
    let path = |name: &str| directory.path().join(name).to_string_lossy().into_owned();
    let (missing, heavy) = (path("missing.bin"), path("heavy.bin"));
    let length = SENT_FILE_MEGABYTES * 1024 * 1024 + 1;
    let file = std::fs::File::create(&heavy).unwrap();
    file.set_len(length).unwrap();
    let binary = |path: &str| {
        let mut sent = request("http://127.0.0.1:9/");
        let path = path.to_string();
        sent.document.body = RequestBody::Binary { path };
        sent
    };
    let header = |key: &str, value: &str| {
        let mut sent = request("http://127.0.0.1:9/");
        sent.document.headers = vec![row(key, value)];
        sent
    };
    let mut variables = request("http://127.0.0.1:9/");
    variables.kind = RequestKind::Graphql;
    variables.document.graphql.variables = "[]".to_string();

    let unreadable = format!("path={missing}");
    let too_large = format!("limit=64 path={heavy}");
    for (sent, expected, said) in [
        (binary(&missing), ErrorCode::HttpFileUnreadable, unreadable.as_str()),
        (binary(&heavy), ErrorCode::HttpFileTooLarge, &too_large),
        (header("X Bad", "1"), ErrorCode::HttpHeaderName, "header=X Bad source=request"),
        (header("X-Id", "a\nb"), ErrorCode::HttpHeaderValue, "header=X-Id source=request"),
        (variables, ErrorCode::HttpGraphqlVariables, ""),
    ] {
        let refused = send(&session, sent).unwrap_err();
        assert_eq!((refused.code, params(&refused).as_str()), (expected, said));
    }
}

/// An HTTPS server on the loopback, under a certificate it signed itself.
fn self_signed() -> u16 {
    let certified = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(certified.signing_key.serialize_der().into());
    #[expect(deprecated, reason = "ring has no post-quantum key exchange")]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key)
        .unwrap();
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let connection = rustls::ServerConnection::new(Arc::clone(&config)).unwrap();
            let mut tls = rustls::StreamOwned::new(connection, stream);
            if tls.read(&mut [0; 4096]).is_ok() {
                let _ = tls.write_all(&response("200 OK", &[], b"inside"));
                let _ = tls.flush();
            }
        }
    });
    port
}

#[test]
fn a_self_signed_server_answers_only_with_the_check_off() {
    let session = Session::open();
    let checked = request(&format!("https://127.0.0.1:{}/", self_signed()));
    let mut unchecked = checked.clone();
    unchecked.document.transport.verify_tls = Some(false);

    assert_eq!(code(send(&session, checked)), ErrorCode::HttpTls);
    assert_eq!(send(&session, unchecked).unwrap().body, "inside");
}

/// Stated with the value in force and who set it: it used to state the defaults.
#[test]
fn a_timeout_says_the_delay_in_force_and_who_set_it() {
    let session = Session::open();
    let api = collection_with(
        &session,
        ContainerSettings {
            transport: TransportSettings { timeout_ms: Some(300), ..TransportSettings::default() },
            ..ContainerSettings::default()
        },
    );
    let mut inherited = request(&format!("http://127.0.0.1:{}/slow", silent(2)));
    inherited.collection_id = Some(api);
    let mut own = inherited.clone();
    own.document.transport.timeout_ms = Some(1_000);

    for (sent, said) in [
        (inherited, "amount=300 name=API source=collection unit=ms"),
        (own, "amount=1 source=request unit=s"),
    ] {
        let failed = send(&session, sent).unwrap_err();
        assert_eq!(failed.code, ErrorCode::HttpTimeout);
        assert_eq!(params(&failed), said);
    }
}

#[test]
fn a_redirect_too_many_says_the_count_in_force_and_the_history_keeps_it() {
    let session = Session::open();
    let again = [("Location", "/again")];
    let (port, _seen) = serve(13, move |_, _| response("302 Found", &again, b""));
    let around = request(&format!("http://127.0.0.1:{port}/around"));
    let mut once = around.clone();
    once.document.transport.max_redirects = Some(1);

    for (sent, said) in [(once, "count=1 source=request"), (around, "count=10 source=default")] {
        let failed = send(&session, sent).unwrap_err();
        assert_eq!(failed.code, ErrorCode::HttpTooManyRedirects);
        assert_eq!(params(&failed), said);
    }
    let last = &history(&session)[0].summary;
    assert_eq!(last.failure, Some(ErrorCode::HttpTooManyRedirects));
    assert_eq!(last.failure_params["count"], "10");
}

#[test]
fn a_redirect_is_followed_and_recorded() {
    let session = Session::open();
    let (port, _seen) = serve(2, |seen, port| {
        if seen.head.starts_with("GET /old ") {
            let to = format!("http://127.0.0.1:{port}/new");
            response("301 Moved Permanently", &[("Location", &to)], b"")
        } else {
            response("200 OK", &[("Content-Type", "text/plain")], b"here")
        }
    });

    let answer = fetched(&session, port, "/old");

    let old = format!("http://127.0.0.1:{port}/old");
    let new = format!("http://127.0.0.1:{port}/new");
    assert_eq!((answer.body.as_str(), &answer.url), ("here", &new));
    assert_eq!(answer.redirects.len(), 1);
    let redirect = &answer.redirects[0];
    let met = (redirect.status, &redirect.from, &redirect.url);
    assert_eq!(met, (301, &old, &new));
}

#[test]
fn a_request_set_not_to_follow_redirects_answers_the_redirect_itself() {
    let session = Session::open();
    let new = [("Location", "/new")];
    let (port, _seen) = serve(1, move |_, _| response("302 Found", &new, b""));
    let mut sent = request(&format!("http://127.0.0.1:{port}/old"));
    sent.document.transport.follow_redirects = Some(false);

    let answer = send(&session, sent).unwrap();

    assert_eq!(answer.status, 302);
    assert!(answer.redirects.is_empty());
}

#[test]
fn a_303_after_a_post_becomes_a_get_without_its_body_and_a_307_sends_it_again() {
    let session = Session::open();
    let (port, seen) = serve(4, |seen, _| {
        if seen.head.starts_with("POST /see-other ") {
            response("303 See Other", &[("Location", "done")], b"")
        } else if seen.head.starts_with("POST /temporary ") {
            response("307 Temporary Redirect", &[("Location", "/kept")], b"")
        } else {
            response("200 OK", &[], b"ok")
        }
    });
    let landed = |path: &str| {
        let mut sent = request(&format!("http://127.0.0.1:{port}/{path}"));
        sent.method = HttpMethod::Post;
        sent.document.body = RequestBody::Json { text: "{\"a\":1}".to_string() };
        send(&session, sent).unwrap();
        assert_eq!(seen.recv().unwrap().body, b"{\"a\":1}");
        seen.recv().unwrap()
    };

    let after = landed("see-other");
    assert!(after.head.starts_with("GET /done "), "{}", after.head);
    assert!(after.body.is_empty());
    assert_eq!(header_of(&after, "content-type"), None);

    let after = landed("temporary");
    assert!(after.head.starts_with("POST /kept "), "{}", after.head);
    assert_eq!(after.body, b"{\"a\":1}");
    let typed = header_of(&after, "content-type");
    assert_eq!(typed.as_deref(), Some("application/json"));
}

#[test]
fn a_redirect_to_another_host_carries_neither_a_cookie_nor_the_authorization() {
    let session = Session::open();
    let (elsewhere, landed) = serve(2, |_, _| response("200 OK", &[], b"there"));
    let (port, seen) = serve(2, move |_, _| {
        let to = format!("http://localhost:{elsewhere}/landing");
        let set = ("Set-Cookie", "session=abc; Path=/");
        response("302 Found", &[("Location", to.as_str()), set], b"")
    });
    let login = format!("http://127.0.0.1:{port}/login");
    let mut sent = request(&login);
    sent.document.headers = vec![row("Authorization", "Bearer t0ken"), row("X-Trace", "1")];
    let mut typed = request(&login);
    typed.document.headers = vec![row("Cookie", "typed=1")];

    send(&session, sent).unwrap();
    send(&session, typed).unwrap();

    let here = [seen.recv().unwrap(), seen.recv().unwrap()];
    let there = [landed.recv().unwrap(), landed.recv().unwrap()];
    let auth = header_of(&here[0], "authorization");
    assert_eq!(auth.as_deref(), Some("Bearer t0ken"));
    assert_eq!(header_of(&there[0], "authorization"), None);
    assert_eq!(header_of(&there[0], "cookie"), None);
    // What is not a secret travels, and the page says where it was sent from.
    assert_eq!(header_of(&there[0], "x-trace").as_deref(), Some("1"));
    assert_eq!(header_of(&there[0], "referer"), Some(login));
    // A `Cookie` typed wins over the jar's for the host it is typed for, and stays there too.
    let cookie = header_of(&here[1], "cookie");
    assert_eq!(cookie.as_deref(), Some("typed=1"));
    assert_eq!(header_of(&there[1], "cookie"), None);
}

/// As its `Authorization`: with every hop on the host it was typed for, and no other.
#[test]
fn a_redirect_to_another_host_does_not_carry_the_api_key() {
    let session = Session::open();
    let (elsewhere, landed) = serve(1, |_, _| response("200 OK", &[], b"there"));
    let (port, seen) = serve(2, move |seen, _| {
        let to = if seen.head.starts_with("GET /first ") {
            "/second".to_owned()
        } else {
            format!("http://localhost:{elsewhere}/landing")
        };
        response("302 Found", &[("Location", to.as_str())], b"")
    });
    let mut sent = request(&format!("http://127.0.0.1:{port}/first"));
    sent.document.auth = RequestAuth::ApiKey {
        name: "X-Api-Key".to_string(),
        value: "s3cret".to_string(),
        place: KeyPlace::Header,
    };

    send(&session, sent).unwrap();

    for _ in ["first", "second"] {
        let here = seen.recv().unwrap();
        assert_eq!(header_of(&here, "x-api-key").as_deref(), Some("s3cret"));
    }
    assert_eq!(header_of(&landed.recv().unwrap(), "x-api-key"), None);
}

#[test]
fn the_delay_is_the_whole_chain_s() {
    let session = Session::open();
    // Each hop answers after 400 ms: within 600 ms a hop, not within 600 ms in all.
    let (port, _seen) = serve(2, |seen, _| {
        thread::sleep(Duration::from_millis(400));
        if seen.head.starts_with("GET /first ") {
            response("302 Found", &[("Location", "/second")], b"")
        } else {
            response("200 OK", &[], b"late")
        }
    });
    let mut slow = request(&format!("http://127.0.0.1:{port}/first"));
    slow.document.transport.timeout_ms = Some(600);

    assert_eq!(code(send(&session, slow)), ErrorCode::HttpTimeout);
}

/// A send under way: its answer once it ends.
fn sending(
    session: &Session,
    request: SendRequest,
) -> tokio::task::JoinHandle<Result<SentResponse, AppError>> {
    let sending = send_http_request(Arc::clone(&session.engine), request);
    session.runtime.spawn(sending)
}

/// Polled from the test's own thread: the send is under way once there is one to cancel.
fn cancel(session: &Session, id: &str) {
    while !session.call(|e| cancel_http_send(e, id)).unwrap() {
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_send_under_way_is_cancelled_by_its_id_and_leaves_no_history() {
    let session = Session::open();
    let slow = request(&format!("http://127.0.0.1:{}/slow", silent(1)));

    let under_way = sending(&session, slow);
    cancel(&session, "tab-1");
    let cancelled = session.runtime.block_on(under_way).unwrap();

    assert_eq!(code(cancelled), ErrorCode::HttpCancelled);
    assert!(history(&session).is_empty());
    assert!(!session.call(|e| cancel_http_send(e, "tab-1")).unwrap());
}

#[test]
fn a_cancel_ends_a_chain_of_redirects_on_the_way() {
    let session = Session::open();
    let (port, seen) = serve(2, |seen, _| {
        if seen.head.starts_with("GET /first ") {
            response("302 Found", &[("Location", "/second")], b"")
        } else {
            thread::sleep(Duration::from_secs(5));
            Vec::new()
        }
    });

    let under_way = sending(&session, request(&format!("http://127.0.0.1:{port}/first")));
    seen.recv().unwrap();
    cancel(&session, "tab-1");
    let cancelled = session.runtime.block_on(under_way).unwrap();

    assert_eq!(code(cancelled), ErrorCode::HttpCancelled);
}

#[test]
fn a_second_send_under_one_id_replaces_the_first() {
    let session = Session::open();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow = listener.local_addr().unwrap().port();
    let (asked, reached) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        asked.send(read_request(&mut stream)).unwrap();
        thread::sleep(Duration::from_secs(5));
    });
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"second"));

    let first = sending(&session, request(&format!("http://127.0.0.1:{slow}/")));
    reached.recv().unwrap();
    let second = fetched(&session, port, "/");
    let first = session.runtime.block_on(first).unwrap();

    assert_eq!(second.body, "second");
    assert_eq!(code(first), ErrorCode::HttpCancelled);
}

#[test]
fn a_send_that_replaced_another_is_still_cancelled_by_its_id() {
    let session = Session::open();
    let slow = request(&format!("http://127.0.0.1:{}/slow", silent(2)));

    let first = sending(&session, slow.clone());
    thread::sleep(Duration::from_millis(200));
    let second = sending(&session, slow);
    let first = session.runtime.block_on(first).unwrap();
    cancel(&session, "tab-1");
    let second = session.runtime.block_on(second).unwrap();

    assert_eq!(code(first), ErrorCode::HttpCancelled);
    assert_eq!(code(second), ErrorCode::HttpCancelled);
}

#[test]
fn a_send_that_left_is_recorded_masked_whether_or_not_it_was_answered() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[("Content-Type", "text/plain")], b"pong"));
    let mut keyed = request(&format!("http://127.0.0.1:{port}/ping?key=s3cret"));
    keyed.document.auth =
        RequestAuth::ApiKey { name: "key".to_string(), value: "s3cret".to_string(), place: KeyPlace::Query };
    keyed.document.headers = vec![row("Authorization", "Bearer t0ken")];
    let refused = request(&format!("http://127.0.0.1:{}/", closed_port()));

    send(&session, keyed).unwrap();
    send(&session, refused).unwrap_err();

    let items = history(&session);
    assert_eq!(items.len(), 2);
    let failed = (items[0].status, items[0].summary.failure);
    assert_eq!(failed, (None, Some(ErrorCode::HttpRefused)));
    let answered = (items[1].status, items[1].summary.name.as_str());
    assert_eq!(answered, (Some(200), "Ping"));
    let url = &items[1].summary.url;
    assert!(url.ends_with("/ping?key=••••••••&key=••••••••"), "{url}");
    let entry = session.call(|e| http_history_entry(e, &items[1].id)).unwrap();
    assert_eq!(entry.record.response.unwrap().body, "pong");
    let shown = row("Authorization", "Bearer ••••••••");
    assert!(entry.record.exchange.headers.contains(&shown));
}

#[test]
fn a_send_is_reopened_as_a_draft_without_what_was_masked() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b""));
    let mut sent = request(&format!("http://127.0.0.1:{port}/ping"));
    sent.document.headers = vec![row("Authorization", "Bearer t0ken")];
    send(&session, sent).unwrap();

    let id = history(&session)[0].id.clone();
    let draft = session.call(|e| http_history_draft(e, &id)).unwrap();

    assert!(draft.document.url.ends_with("/ping"));
    assert!(draft.document.headers.is_empty());
}

#[test]
fn the_history_is_counted_then_cleared() {
    let session = Session::open();
    let (port, _seen) = serve(2, |_, _| response("200 OK", &[], b""));
    fetched(&session, port, "/a");
    fetched(&session, port, "/b");

    assert_eq!(session.call(count_http_history).unwrap(), 2);
    assert_eq!(session.call(clear_http_history).unwrap(), 2);
    assert!(history(&session).is_empty());
}

/// Newest first, each URL in its two parts: the host, and what tells the two apart.
#[test]
fn one_send_is_removed_from_the_history_and_put_back_where_it_was() {
    let session = Session::open();
    let (port, _seen) = serve(2, |_, _| response("200 OK", &[], b"ok"));
    fetched(&session, port, "/first");
    fetched(&session, port, "/second?page=2");
    let before = history(&session);
    let host = format!("127.0.0.1:{port}");
    let parts = before.iter().map(|item| (item.url_head.as_str(), item.url_tail.as_str()));
    assert!(parts.eq([(host.as_str(), "/second?page=2"), (host.as_str(), "/first")]));

    let removed = session.call(|e| delete_http_history_entry(e, &before[0].id)).unwrap();
    assert_eq!(history(&session), before[1..]);

    session.call(|e| restore_http_history_entry(e, &removed)).unwrap();
    assert_eq!(history(&session), before);
}

/// The send's URL, and the request's own secret where the record holds a mask.
#[test]
fn a_send_goes_back_onto_the_request_it_came_from_until_it_is_deleted() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"ok"));
    let api = collection_with(&session, ContainerSettings::default());
    let token = row("Authorization", "Bearer t0ken");
    let draft = HttpRequestDraft {
        collection_id: api.clone(),
        folder_id: None,
        name: "ma req".to_string(),
        kind: RequestKind::Http,
        method: HttpMethod::Get,
        document: RequestDocument {
            url: format!("http://127.0.0.1:{port}/now"),
            headers: vec![token.clone()],
            ..RequestDocument::default()
        },
    };
    let held = session.call(|e| create_http_request(e, &draft)).unwrap();
    let mut sent = request(&format!("http://127.0.0.1:{port}/first"));
    sent.collection_id = Some(api);
    sent.request_id = Some(held.id.clone());
    sent.document.headers = vec![token.clone()];
    send(&session, sent).unwrap();
    let entry = history(&session)[0].id.clone();
    let onto = || session.call(|e| http_history_onto_request(e, &entry)).unwrap();

    let back = onto().unwrap();
    assert_eq!(back.name, "ma req");
    let first = format!("http://127.0.0.1:{port}/first");
    assert_eq!(back.document.url, first);
    assert_eq!(back.document.headers, [token]);

    let item = HttpItem { kind: HttpItemKind::Request, id: held.id };
    session.call(|e| delete_http_item(e, &item)).unwrap();
    assert_eq!(onto(), None);
}

#[test]
fn a_graphql_request_is_posted_as_json_and_its_errors_read_apart_from_its_data() {
    let session = Session::open();
    let (port, seen) = serve(1, |_, _| {
        response(
            "200 OK",
            &[("Content-Type", "application/json")],
            br#"{"data":{"me":null},"errors":[{"message":"Unauthorised","path":["me"]}]}"#,
        )
    });
    let mut sent = request(&format!("http://127.0.0.1:{port}/graphql"));
    sent.kind = RequestKind::Graphql;
    sent.document.graphql = GraphqlDocument {
        query: "query Me { me { id } } query Other { x }".to_string(),
        operation_name: Some("Me".to_string()),
        ..GraphqlDocument::default()
    };

    let answer = send(&session, sent).unwrap();

    let read = answer.graphql.unwrap();
    assert_eq!(read.data.as_deref(), Some("{\n  \"me\": null\n}"));
    assert_eq!(read.errors[0].message, "Unauthorised");
    assert_eq!(read.errors[0].path.as_deref(), Some("me"));
    let seen = seen.recv().unwrap();
    assert!(seen.head.starts_with("POST /graphql HTTP/1.1\r\n"));
    let body = String::from_utf8(seen.body).unwrap();
    assert!(body.contains("\"operationName\":\"Me\""), "{body}");
}

#[test]
fn an_answer_is_read_as_graphql_for_a_graphql_request_alone() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| response("200 OK", &[], b"{\"data\":{\"me\":1}}"));

    assert_eq!(fetched(&session, port, "/").graphql, None);
}

/// What the editor says before a send.
#[test]
fn a_graphql_document_is_described_and_its_missing_variables_added() {
    let open = GraphqlDocument {
        query: "query Country($code: ID!) { country(code: $code) { name }".to_string(),
        ..GraphqlDocument::default()
    };

    let described = describe_graphql(&open).unwrap();
    let added = add_graphql_variables(&open).unwrap();

    let problem = described.query_problem.unwrap();
    let at = (problem.fault, problem.line, problem.column);
    assert_eq!(at, (QueryFault::UnclosedBrace, 1, 27));
    assert_eq!(described.missing, ["code"]);
    assert_eq!(added, "{\n  \"code\": null\n}");
}

/// Headers are read lossily: an expiry of any letters is no date, and the send is answered.
#[test]
fn a_cookie_whose_expiry_is_accented_letters_lives_the_session() {
    let session = Session::open();
    let (port, _) = serve(1, |_, _| response("200 OK", &[("Set-Cookie", "a=1; Expires=éé")], b""));

    assert_eq!(fetched(&session, port, "/").status, 200);
    assert_eq!(jar(&session), ["a"]);
}

/// Two of one path length go back in the order they were set (#705).
#[test]
fn an_answer_fills_the_jar_and_the_next_request_carries_it() {
    let session = Session::open();
    let (port, seen) = serve(2, |seen, _| {
        if seen.head.starts_with("GET /login ") {
            let set = [("Set-Cookie", "session=abc; Path=/; HttpOnly"), ("Set-Cookie", "theme=dark; Path=/")];
            response("200 OK", &set, b"")
        } else {
            response("200 OK", &[], b"")
        }
    });

    fetched(&session, port, "/login");
    let answer = fetched(&session, port, "/me");

    assert_eq!(header_of(&seen.recv().unwrap(), "cookie"), None);
    let carried = header_of(&seen.recv().unwrap(), "cookie").unwrap();
    assert_eq!(carried, "session=abc; theme=dark");
    assert!(answer.exchange.headers.contains(&row("Cookie", &carried)));
    assert_eq!(jar(&session), ["session", "theme"]);
}

#[test]
fn a_request_without_cookies_sends_none_and_keeps_none_at_any_hop() {
    let session = Session::open();
    let (port, seen) = serve(2, |seen, _| {
        let set = ("Set-Cookie", "session=abc; Path=/");
        if seen.head.starts_with("GET /first ") {
            response("302 Found", &[("Location", "/second"), set], b"")
        } else {
            response("200 OK", &[set], b"")
        }
    });
    let mut alone = request(&format!("http://127.0.0.1:{port}/first"));
    alone.document.transport.use_cookies = Some(false);

    let answer = send(&session, alone).unwrap();

    for _ in 0..2 {
        assert_eq!(header_of(&seen.recv().unwrap(), "cookie"), None);
    }
    assert!(jar(&session).is_empty());
    // What the answers set is still read, as it always was.
    assert_eq!(answer.cookies.len(), 2);
}

/// Nearly every login: a 302 sets the cookie and leads to a page that reads it.
#[test]
fn a_cookie_set_on_a_redirect_is_sent_to_the_hop_that_follows_and_kept_in_the_jar() {
    let session = Session::open();
    let (port, _seen) = serve(2, |seen, _| {
        if seen.head.starts_with("GET /cookies/set ") {
            let set = ("Set-Cookie", "session=abc123; Path=/");
            response("302 Found", &[("Location", "/cookies"), set], b"")
        } else {
            let carried = header_of(seen, "cookie").unwrap_or_default();
            let set = [("Set-Cookie", "seen=1; Path=/")];
            response("200 OK", &set, carried.as_bytes())
        }
    });

    let answer = fetched(&session, port, "/cookies/set");

    assert_eq!(answer.body, "session=abc123");
    // The answer lists what was set along the chain, the redirect's first, with who set it.
    let set = format!("http://127.0.0.1:{port}/cookies/set");
    let listed = answer.cookies.iter().map(|cookie| (cookie.name.as_str(), cookie.from.clone()));
    assert!(listed.eq([("session", Some(set)), ("seen", None)]));
    assert_eq!(answer.redirects[0].cookies[0].name, "session");
    assert_eq!(jar(&session), ["seen", "session"]);
}

/// As a browser keeps the cookie of a login whose landing page did not load.
#[test]
fn a_cookie_set_on_a_redirect_is_kept_though_the_chain_failed() {
    let session = Session::open();
    let closed = closed_port();
    let (port, _seen) = serve(1, move |_, _| {
        let to = format!("http://127.0.0.1:{closed}/");
        let set = ("Set-Cookie", "session=abc; Path=/");
        response("302 Found", &[("Location", to.as_str()), set], b"")
    });

    let failed = send(&session, request(&format!("http://127.0.0.1:{port}/login")));

    assert_eq!(code(failed), ErrorCode::HttpRefused);
    assert_eq!(jar(&session), ["session"]);
}

#[test]
fn the_jar_s_manager_removes_a_cookie_then_a_domain() {
    let session = Session::open();
    let (port, _seen) = serve(1, |_, _| {
        let set = ["a=1", "b=2", "c=3"].map(|cookie| ("Set-Cookie", cookie));
        response("200 OK", &set, b"")
    });
    fetched(&session, port, "/");
    let domains = session.call(http_cookies).unwrap();
    let id = domains[0].cookies[0].id.clone();

    assert_eq!(session.call(|e| delete_http_cookie(e, &id)).unwrap(), 1);
    assert_eq!(session.call(count_http_cookies).unwrap(), 2);
    let removed = session.call(|e| delete_http_cookie_domain(e, "127.0.0.1"));
    assert_eq!(removed.unwrap(), 2);
    assert_eq!(session.call(clear_http_cookies).unwrap(), 0);
}
