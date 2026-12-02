//! A WebSocket lives in Rust, a task a socket: the front composes, Rust connects, writes and
//! reads, and every event reaches the front on one topic. Closing a tab closes its socket;
//! switching library closes them all.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::{SinkExt, StreamExt};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use rustls_platform_verifier::ConfigVerifierExt;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{self, Message};
use tokio_tungstenite::{Connector, connect_async_tls_with_config};
use url::Url;

use super::send::{Outgoing, SendError, cause_of, innermost, install_crypto};
use super::transport::Limit;
use crate::error::{AppError, ErrorCode};
use crate::{EngineEvent, EventSink};

/// A message longer than this crosses cut: the log shows, it does not archive.
pub const MESSAGE_SHOWN: usize = 64 * 1024;
const CLOSE_GRACE: Duration = Duration::from_secs(3);

/// A request's own WebSocket part: what it asks the server, and what it keeps to send again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WebsocketDocument {
    /// `Sec-WebSocket-Protocol`, in the order of preference.
    pub protocols: Vec<String>,
    pub messages: Vec<SavedMessage>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SavedMessage {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebsocketEvent {
    /// The id the front connected under.
    pub id: String,
    pub at: DateTime<Utc>,
    pub event: SocketEvent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocketEvent {
    Opened {
        url: String,
        /// The subprotocol the server chose.
        protocol: Option<String>,
    },
    Sent {
        text: String,
        size: u32,
    },
    Received {
        /// Empty for a binary message.
        text: String,
        size: u32,
        binary: bool,
        cut: bool,
    },
    Closed {
        code: Option<u16>,
        reason: String,
    },
    /// The connection broke after it opened.
    Failed {
        code: ErrorCode,
        /// What its sentence interpolates, as an error answered by a command carries them.
        params: std::collections::BTreeMap<String, String>,
        detail: String,
    },
}

enum Outbound {
    Text(String),
    Close,
}

struct Socket {
    outbound: mpsc::UnboundedSender<Outbound>,
    task: AbortHandle,
}

/// The sockets open, by the id the front gave each.
#[derive(Default)]
pub struct Sockets {
    open: Mutex<HashMap<String, Socket>>,
}

/// The URL `compose` checks, as `http(s)://`: `ws://` and `wss://` as typed, no scheme is
/// `ws://`. Any other scheme is refused before anything is tried — `https://` in a socket
/// was dialled as `wss://` without a word, and failed « Erreur réseau » — and its twin on a
/// socket's scheme is offered when it has one.
pub fn socket_url(typed: &str) -> Result<String, SendError> {
    let typed = typed.trim();
    let Some((scheme, rest)) = typed.split_once("://") else {
        return Ok(typed.to_string());
    };
    match scheme.to_ascii_lowercase().as_str() {
        "wss" => Ok(format!("https://{rest}")),
        "ws" => Ok(format!("http://{rest}")),
        "https" => Err(SendError::SocketScheme {
            twin: Some(format!("wss://{rest}")),
        }),
        "http" => Err(SendError::SocketScheme {
            twin: Some(format!("ws://{rest}")),
        }),
        _ => Err(SendError::SocketScheme { twin: None }),
    }
}

/// The URL `compose` checked, back on the socket's scheme.
fn as_socket(url: &Url) -> String {
    let text = url.as_str();
    text.strip_prefix("https://").map_or_else(
        || {
            text.strip_prefix("http://")
                .map_or_else(|| text.to_string(), |rest| format!("ws://{rest}"))
        },
        |rest| format!("wss://{rest}"),
    )
}

fn cut(text: &str) -> (String, bool) {
    if text.len() <= MESSAGE_SHOWN {
        return (text.to_string(), false);
    }
    let mut end = MESSAGE_SHOWN;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

/// `timeout` is the handshake's: once open, a socket that times out is the network's doing,
/// not a delay the request sets.
fn failure(error: &tungstenite::Error, timeout: Option<&Limit>) -> SendError {
    match error {
        tungstenite::Error::Http(response) => SendError::Handshake(response.status().as_u16()),
        tungstenite::Error::Url(error) => SendError::InvalidUrl(error.to_string()),
        tungstenite::Error::Tls(error) => SendError::Tls(error.to_string()),
        // Read as a request's failure is, by the one function: the same cause, the same name.
        other => cause_of(other, timeout).unwrap_or_else(|| SendError::Network(innermost(other))),
    }
}

/// The system's verifier, or with « verify TLS » off any certificate, as a request takes it.
fn tls_config(verify: bool) -> Result<ClientConfig, SendError> {
    if verify {
        return ClientConfig::with_platform_verifier()
            .map_err(|error| SendError::Tls(error.to_string()));
    }
    let provider = CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| Arc::new(rustls::crypto::ring::default_provider()));
    Ok(ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(|error| SendError::Tls(error.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
        .with_no_client_auth())
}

/// Takes any certificate, and still checks the handshake's signatures against it.
#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            signed,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            signed,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn emit(events: &dyn EventSink, id: &str, event: SocketEvent) {
    events.emit(EngineEvent::Socket(WebsocketEvent {
        id: id.to_string(),
        at: Utc::now(),
        event,
    }));
}

impl Sockets {
    /// Connects, then hands the socket to a task of its own: the command answers once the
    /// handshake did, its failure a code like a send's.
    pub async fn connect(
        &self,
        runtime: &tokio::runtime::Handle,
        events: Arc<dyn EventSink>,
        id: String,
        outgoing: Outgoing,
        protocols: &[String],
    ) -> Result<(), SendError> {
        install_crypto();
        let url = as_socket(&outgoing.url);
        let timeout = outgoing.timeout();
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|error| failure(&error, Some(&timeout)))?;
        for (key, value) in &outgoing.headers {
            let name = tungstenite::http::HeaderName::from_bytes(key.as_bytes())
                .map_err(|error| SendError::Network(error.to_string()))?;
            let value = HeaderValue::from_str(value)
                .map_err(|error| SendError::Network(error.to_string()))?;
            request.headers_mut().insert(name, value);
        }
        let protocols: Vec<&str> = protocols
            .iter()
            .map(|protocol| protocol.trim())
            .filter(|protocol| !protocol.is_empty())
            .collect();
        if !protocols.is_empty() {
            let value = HeaderValue::from_str(&protocols.join(", "))
                .map_err(|error| SendError::Network(error.to_string()))?;
            request
                .headers_mut()
                .insert("Sec-WebSocket-Protocol", value);
        }
        let tls = tls_config(outgoing.transport.verify_tls)?;
        let (stream, response) = tokio::time::timeout(
            Duration::from_millis(u64::from(timeout.value)),
            connect_async_tls_with_config(
                request,
                None,
                false,
                Some(Connector::Rustls(Arc::new(tls))),
            ),
        )
        .await
        .map_err(|_| SendError::Timeout(timeout.clone()))?
        .map_err(|error| failure(&error, Some(&timeout)))?;

        let protocol = response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        emit(events.as_ref(), &id, SocketEvent::Opened { url, protocol });

        let (outbound, inbound) = mpsc::unbounded_channel();
        let task = runtime.spawn(run(events, id.clone(), stream, inbound));
        if let Ok(mut open) = self.open.lock()
            && let Some(previous) = open.insert(
                id,
                Socket {
                    outbound,
                    task: task.abort_handle(),
                },
            )
        {
            previous.task.abort();
        }
        Ok(())
    }

    /// `false` when no socket is open under that id.
    pub fn send(&self, id: &str, text: String) -> bool {
        self.open
            .lock()
            .ok()
            .and_then(|open| {
                open.get(id)
                    .map(|socket| socket.outbound.send(Outbound::Text(text)).is_ok())
            })
            .unwrap_or(false)
    }

    /// Asks the server to close; the task lets go after `CLOSE_GRACE` whatever it answers.
    pub fn close(&self, id: &str) -> bool {
        self.open
            .lock()
            .ok()
            .and_then(|mut open| open.remove(id))
            .is_some_and(|socket| {
                let asked = socket.outbound.send(Outbound::Close).is_ok();
                if !asked {
                    socket.task.abort();
                }
                true
            })
    }

    /// Another library opens: no socket of the one before outlives it.
    pub fn close_all(&self) {
        if let Ok(mut open) = self.open.lock() {
            for (_, socket) in open.drain() {
                socket.task.abort();
            }
        }
    }
}

type Stream =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn run(
    events: Arc<dyn EventSink>,
    id: String,
    stream: Stream,
    mut outbound: mpsc::UnboundedReceiver<Outbound>,
) {
    let (mut write, mut read) = stream.split();
    let mut closing: Option<tokio::time::Instant> = None;
    loop {
        let deadline = closing.map_or_else(
            || tokio::time::Instant::now() + Duration::from_hours(24),
            |since| since + CLOSE_GRACE,
        );
        tokio::select! {
            message = read.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    let size = u32::try_from(text.len()).unwrap_or(u32::MAX);
                    let (text, cut) = cut(text.as_str());
                    emit(events.as_ref(), &id, SocketEvent::Received { text, size, binary: false, cut });
                }
                Some(Ok(Message::Binary(bytes))) => {
                    let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
                    emit(events.as_ref(), &id, SocketEvent::Received { text: String::new(), size, binary: true, cut: false });
                }
                Some(Ok(Message::Close(frame))) => {
                    emit(events.as_ref(), &id, closed(frame.as_ref()));
                    break;
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                // A close we asked for that the server cut short is still a close.
                Some(Err(_)) if closing.is_some() => {
                    emit(events.as_ref(), &id, SocketEvent::Closed { code: Some(1000), reason: String::new() });
                    break;
                }
                Some(Err(error)) => {
                    let failed = AppError::from(failure(&error, None));
                    emit(events.as_ref(), &id, SocketEvent::Failed { code: failed.code, params: failed.params, detail: failed.detail });
                    break;
                }
                None => {
                    emit(events.as_ref(), &id, SocketEvent::Closed { code: None, reason: String::new() });
                    break;
                }
            },
            next = outbound.recv(), if closing.is_none() => match next {
                Some(Outbound::Text(text)) => {
                    let size = u32::try_from(text.len()).unwrap_or(u32::MAX);
                    let (shown, _) = cut(&text);
                    match write.send(Message::text(text)).await {
                        Ok(()) => emit(events.as_ref(), &id, SocketEvent::Sent { text: shown, size }),
                        Err(error) => {
                            let failed = AppError::from(failure(&error, None));
                            emit(events.as_ref(), &id, SocketEvent::Failed { code: failed.code, params: failed.params, detail: failed.detail });
                            break;
                        }
                    }
                }
                Some(Outbound::Close) | None => {
                    let _ = write
                        .send(Message::Close(Some(CloseFrame { code: CloseCode::Normal, reason: "".into() })))
                        .await;
                    closing = Some(tokio::time::Instant::now());
                }
            },
            () = tokio::time::sleep_until(deadline), if closing.is_some() => {
                emit(events.as_ref(), &id, SocketEvent::Closed { code: Some(1000), reason: String::new() });
                break;
            }
        }
    }
}

fn closed(frame: Option<&CloseFrame>) -> SocketEvent {
    SocketEvent::Closed {
        code: frame.map(|frame| u16::from(frame.code)),
        reason: frame
            .map(|frame| frame.reason.to_string())
            .unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checked as HTTP: `ws://` and `wss://` as typed, no scheme being `ws://`, a scheme read in
    /// any case; `https://` in a socket was dialled as `wss://` without a word, so another
    /// scheme is refused, with its twin when it has one.
    #[test]
    fn a_socket_url_is_checked_as_http_or_refused_with_its_twin() {
        for (typed, checked) in [
            (
                "  wss://echo.test/live?x=1 ",
                Ok("https://echo.test/live?x=1".to_string()),
            ),
            ("WS://echo.test", Ok("http://echo.test".to_string())),
            ("echo.test:8080/", Ok("echo.test:8080/".to_string())),
            (
                "https://echo.test/a",
                Err(SendError::SocketScheme {
                    twin: Some("wss://echo.test/a".to_string()),
                }),
            ),
            (
                "Http://echo.test",
                Err(SendError::SocketScheme {
                    twin: Some("ws://echo.test".to_string()),
                }),
            ),
            (
                "ftp://echo.test",
                Err(SendError::SocketScheme { twin: None }),
            ),
        ] {
            assert_eq!(socket_url(typed), checked, "{typed}");
        }
    }

    /// Stored with the request: a document written before a field existed still opens.
    #[test]
    fn a_websocket_document_written_before_its_fields_still_opens() {
        let document: WebsocketDocument =
            serde_json::from_str(r#"{"protocols":["chat"]}"#).unwrap();

        assert_eq!(document.protocols, ["chat"]);
        assert!(document.messages.is_empty());
    }
}
