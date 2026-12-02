//! A socket against an echo server on the loopback: opened, written, read and closed, every
//! step an event on the one topic.

use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use engine::EngineEvent;
use engine::error::ErrorCode;
use engine::http::model::RequestDocument;
use engine::http::websocket::{SocketEvent, WebsocketDocument};
use engine::http::{WebsocketRequest, close_websocket, connect_websocket, send_websocket};
use tokio_tungstenite::tungstenite::{self, Message};

use super::{Session, code};

/// Answers a client asking for a subprotocol with `chat`.
#[allow(clippy::result_large_err, clippy::unnecessary_wraps)] // tungstenite's callback signature
fn take_chat(
    request: &tungstenite::handshake::server::Request,
    mut response: tungstenite::handshake::server::Response,
) -> Result<tungstenite::handshake::server::Response, tungstenite::handshake::server::ErrorResponse>
{
    if request.headers().contains_key("sec-websocket-protocol") {
        response
            .headers_mut()
            .insert("sec-websocket-protocol", "chat".parse().unwrap());
    }
    Ok(response)
}

/// Echoes each text as `echo: …`, says which subprotocol it took, and what the handshake
/// named as its agent.
#[allow(clippy::result_large_err)] // tungstenite's callback signature
fn echo() -> (u16, mpsc::Receiver<Option<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (named, agent) = mpsc::channel();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept_hdr(
            stream,
            |request: &tungstenite::handshake::server::Request, response| {
                let agent = request.headers().get("user-agent");
                let _ = named.send(
                    agent
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_string),
                );
                take_chat(request, response)
            },
        )
        .unwrap();
        while let Ok(message) = socket.read() {
            match message {
                Message::Text(text) => socket.send(Message::text(format!("echo: {text}"))).unwrap(),
                Message::Close(_) => break,
                _ => {}
            }
        }
    });
    (port, agent)
}

fn request(url: &str) -> WebsocketRequest {
    WebsocketRequest {
        environment_id: None,
        id: "socket-1".to_string(),
        document: RequestDocument {
            url: url.to_string(),
            websocket: WebsocketDocument {
                protocols: vec!["chat".to_string()],
                messages: Vec::new(),
            },
            ..RequestDocument::default()
        },
        collection_id: None,
        folder_id: None,
    }
}

/// Opens sockets over TLS with a certificate nobody signed, for 127.0.0.1.
fn self_signed_echo() -> u16 {
    let certified = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(certified.signing_key.serialize_der().into());
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key)
        .unwrap();
    let config = std::sync::Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let connection = rustls::ServerConnection::new(std::sync::Arc::clone(&config)).unwrap();
            let tls = rustls::StreamOwned::new(connection, stream);
            thread::spawn(move || {
                if let Ok(mut socket) = tungstenite::accept_hdr(tls, take_chat) {
                    while socket.read().is_ok() {}
                }
            });
        }
    });
    port
}

/// Accepts one socket and closes it at once with `code` and `reason`.
fn closer(code: u16, reason: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept_hdr(stream, take_chat).unwrap();
        let frame = tungstenite::protocol::CloseFrame {
            code: code.into(),
            reason: reason.into(),
        };
        let _ = socket.close(Some(frame));
        while socket.read().is_ok() {}
    });
    port
}

/// The socket events said so far, read one after the other as they come.
struct Heard<'a> {
    session: &'a Session,
    seen: usize,
}

impl Heard<'_> {
    fn next(&mut self) -> SocketEvent {
        let waited = std::time::Instant::now();
        loop {
            let said: Vec<SocketEvent> = self
                .session
                .heard
                .events()
                .into_iter()
                .filter_map(|event| match event {
                    EngineEvent::Socket(event) => Some(event.event),
                    _ => None,
                })
                .collect();
            if let Some(event) = said.get(self.seen) {
                self.seen += 1;
                return event.clone();
            }
            assert!(
                waited.elapsed() < Duration::from_secs(5),
                "no socket event came"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn opened_on_echo(session: &Session) -> (Heard<'_>, u16) {
    let (port, _) = echo();
    session
        .wait(|e| connect_websocket(e, request(&format!("ws://127.0.0.1:{port}/"))))
        .unwrap();
    let mut heard = Heard { session, seen: 0 };
    assert!(matches!(heard.next(), SocketEvent::Opened { .. }));
    (heard, port)
}

#[test]
fn a_socket_answers_locked_before_a_library_is_open() {
    let session = Session::locked();

    assert_eq!(
        code(session.wait(|e| connect_websocket(e, request("ws://127.0.0.1:1/")))),
        ErrorCode::Locked
    );
}

/// The handshake is composed like a request — it names the application — and asks for the
/// subprotocols in order: the one the server took is said as it opens, on the socket's scheme.
#[test]
fn a_socket_opens_naming_the_application_and_the_protocol_taken() {
    let session = Session::open();
    let (port, agent) = echo();

    session
        .wait(|e| connect_websocket(e, request(&format!("127.0.0.1:{port}/live"))))
        .unwrap();

    let named = agent.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(named.as_deref(), Some(engine::http::send::USER_AGENT));
    let opened = Heard {
        session: &session,
        seen: 0,
    }
    .next();
    assert_eq!(
        opened,
        SocketEvent::Opened {
            url: format!("ws://127.0.0.1:{port}/live"),
            protocol: Some("chat".to_string())
        }
    );
}

/// Each text written and each read is an event, with its size.
#[test]
fn a_text_sent_and_its_answer_are_each_an_event() {
    let session = Session::open();
    let (mut heard, _) = opened_on_echo(&session);

    let sent = session.call(|e| send_websocket(e, "socket-1", "hello".to_string()));

    assert!(sent.unwrap());
    assert_eq!(
        heard.next(),
        SocketEvent::Sent {
            text: "hello".to_string(),
            size: 5
        }
    );
    assert_eq!(
        heard.next(),
        SocketEvent::Received {
            text: "echo: hello".to_string(),
            size: 11,
            binary: false,
            cut: false
        }
    );
}

/// Closed, a socket is gone: closing it says so, and what is written after goes nowhere.
#[test]
fn a_socket_closed_takes_nothing_more() {
    let session = Session::open();
    let (mut heard, _) = opened_on_echo(&session);

    assert!(session.call(|e| close_websocket(e, "socket-1")).unwrap());

    assert!(matches!(heard.next(), SocketEvent::Closed { .. }));
    assert!(!session.call(|e| close_websocket(e, "socket-1")).unwrap());
    assert!(
        !session
            .call(|e| send_websocket(e, "socket-1", "late".to_string()))
            .unwrap()
    );
}

/// The log shows, it does not archive: a long message crosses cut on a character's edge, its
/// size whole.
#[test]
fn a_long_message_crosses_cut_its_size_whole() {
    let session = Session::open();
    let (mut heard, _) = opened_on_echo(&session);
    let long = "é".repeat(40_000);

    session
        .call(|e| send_websocket(e, "socket-1", long.clone()))
        .unwrap();

    let SocketEvent::Sent { text, size } = heard.next() else {
        panic!("not sent")
    };
    assert_eq!(size, 80_000);
    assert!(text.len() <= engine::http::websocket::MESSAGE_SHOWN && long.starts_with(&text));
    let SocketEvent::Received {
        text, size, cut, ..
    } = heard.next()
    else {
        panic!("not received")
    };
    assert!(cut);
    assert_eq!(size, 80_006);
    assert!(text.len() <= engine::http::websocket::MESSAGE_SHOWN && text.starts_with("echo: é"));
}

/// The server closing says its code and its reason.
#[test]
fn a_server_closing_says_its_code_and_reason() {
    let session = Session::open();
    let port = closer(4001, "bye");

    session
        .wait(|e| connect_websocket(e, request(&format!("ws://127.0.0.1:{port}/"))))
        .unwrap();

    let mut heard = Heard {
        session: &session,
        seen: 0,
    };
    assert!(matches!(heard.next(), SocketEvent::Opened { .. }));
    assert_eq!(
        heard.next(),
        SocketEvent::Closed {
            code: Some(4001),
            reason: "bye".to_string()
        }
    );
}

/// `https://` in a socket was dialled without a word, and failed « Erreur réseau »: a scheme
/// not its own is refused before anything is tried, with its twin when it has one.
#[test]
fn a_scheme_that_is_not_a_socket_s_is_refused_with_its_twin() {
    let session = Session::open();

    for (url, twin) in [
        (
            "https://echo.exemple.fr/live?x=1",
            Some("wss://echo.exemple.fr/live?x=1"),
        ),
        ("HTTP://echo.exemple.fr/", Some("ws://echo.exemple.fr/")),
        ("ftp://exemple.fr", None),
    ] {
        let refused = session
            .wait(|e| connect_websocket(e, request(url)))
            .unwrap_err();

        assert_eq!(refused.code, ErrorCode::HttpWebsocketScheme, "{url}");
        assert_eq!(
            refused.params.get("twin").map(String::as_str),
            twin,
            "{url}"
        );
    }
}

/// Named as a request's failure is: a host that does not resolve (`.invalid` never does) once
/// answered « Erreur réseau ».
#[test]
fn a_host_that_does_not_resolve_is_named_as_such() {
    let session = Session::open();

    let answer = session.wait(|e| connect_websocket(e, request("wss://devnotes.invalid/")));

    assert_eq!(code(answer), ErrorCode::HttpUnresolved);
}

#[test]
fn a_closed_port_is_refused() {
    let session = Session::open();
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);

    let answer =
        session.wait(|e| connect_websocket(e, request(&format!("ws://127.0.0.1:{port}/"))));

    assert_eq!(code(answer), ErrorCode::HttpRefused);
}

/// A server that answers the handshake with a status is named by it.
#[test]
fn a_handshake_answered_by_a_status_is_named_by_it() {
    let session = Session::open();
    let plain = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = plain.local_addr().unwrap().port();
    thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut stream, _) = plain.accept().unwrap();
        let _ = stream.read(&mut [0; 4096]);
        let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
        thread::sleep(Duration::from_secs(1));
    });

    let refused = session
        .wait(|e| connect_websocket(e, request(&format!("ws://127.0.0.1:{port}/"))))
        .unwrap_err();

    assert_eq!(refused.code, ErrorCode::HttpWebsocketRefused);
    assert_eq!(
        refused.params.get("status").map(String::as_str),
        Some("401")
    );
}

/// A certificate nobody signed is refused while TLS is checked, and taken once it is not.
#[test]
fn a_self_signed_server_opens_only_with_the_check_off() {
    let session = Session::open();
    let port = self_signed_echo();
    let url = format!("wss://127.0.0.1:{port}/");
    let mut unchecked = request(&url);
    unchecked.id = "socket-2".to_string();
    unchecked.document.transport.verify_tls = Some(false);

    let checked = session.wait(|e| connect_websocket(e, request(&url)));
    let opened = session.wait(|e| connect_websocket(e, unchecked));

    assert_eq!(code(checked), ErrorCode::HttpTls);
    assert!(opened.is_ok(), "{opened:?}");
}
