//! A request sent by the core, the only part that reaches the network. What it inherits is read
//! under the lock; the request is composed and sent without it, so a slow server stalls nothing.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;
use url::Url;

use super::cookies::{self, Change, JarCookie};
use super::graphql::{self, GraphqlDocument, GraphqlResult};
use super::model::{
    HeaderFault, HttpMethod, KeyPlace, KeyValue, RequestAuth, RequestBody, RequestDocument,
    RequestKind, header_fault,
};
use super::response::{self, Cookie};
use super::scripts::model::ScriptsAnswer;
use super::scripts::process::Killer;
use super::settings::{HttpOrigin, Inherited, implied_content_type, switches_off};
use super::transport::{Limit, Limits, SetBy, Transport};
use super::{variables, websocket};
use crate::notes::language::Language;

/// What a request says it comes from when it says nothing: many APIs refuse one that is silent.
pub const USER_AGENT: &str = concat!("DevNotes/", env!("CARGO_PKG_VERSION"));
const ACCEPT_ANYTHING: &str = "*/*";

/// Whether a header that left is one the application writes by itself, whatever its version:
/// what is rebuilt from the history leaves it out, and it is written again when sent.
pub fn is_default(name: &str, value: &str) -> bool {
    (name.eq_ignore_ascii_case("user-agent") && value.starts_with("DevNotes/"))
        || (name.eq_ignore_ascii_case("accept") && value == ACCEPT_ANYTHING)
}

/// What crosses to be shown: past it the text is cut, and the whole is offered as a file.
pub const SHOWN_LIMIT: usize = 1024 * 1024;
/// What is read at all: past it the reading stops.
pub const KEPT_LIMIT: usize = 64 * 1024 * 1024;
/// What a file sent as a body or a part may weigh, in megabytes: checked before it is read.
pub const SENT_FILE_MEGABYTES: u64 = 64;

#[derive(Debug, Clone)]
pub struct SendRequest {
    /// Chosen by the front, so it can cancel the send it started and save what came back.
    pub id: String,
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub document: RequestDocument,
    /// Where the request sits, for what it inherits; `None` for a draft not placed yet.
    pub collection_id: Option<String>,
    pub folder_id: Option<String>,
    /// For the history: what the request is called, and which one it is once saved.
    pub name: String,
    pub request_id: Option<String>,
    /// The environment its `{{variables}}` resolve from, over the globals; `None` for the
    /// globals alone.
    pub environment_id: Option<String>,
    /// The user said yes to what a protected environment asks: a script may then change it.
    pub confirmed: bool,
    /// The files a script asked to send that the user said yes to, path by path.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Redirect {
    pub status: u16,
    /// Where it sends to.
    pub url: String,
    /// The URL that answered with it.
    #[serde(default)]
    pub from: String,
    /// What it set: a login's cookie is set here, not by the page it leads to.
    #[serde(default)]
    pub cookies: Vec<Cookie>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SentResponse {
    pub status: u16,
    /// The status's canonical words, « OK »; empty for a code with none.
    pub reason: String,
    pub millis: u32,
    /// Bytes received.
    pub size: u32,
    /// Where the answer came from, after the redirects.
    pub url: String,
    pub headers: Vec<KeyValue>,
    /// The body as text, up to `SHOWN_LIMIT`; empty when it is not text.
    pub body: String,
    pub binary: bool,
    /// The text shown is not the whole body.
    pub cut: bool,
    /// The reading stopped at `KEPT_LIMIT`: even the file is not the whole body.
    pub incomplete: bool,
    pub redirects: Vec<Redirect>,
    /// What the body is coloured and saved as.
    pub language: Language,
    /// A JSON body laid out; `None` for another, or one cut short.
    pub pretty: Option<String>,
    pub cookies: Vec<Cookie>,
    /// The request as it left, for the timeline.
    pub exchange: Exchange,
    /// A GraphQL answer read apart: its `data` and its `errors`.
    pub graphql: Option<GraphqlResult>,
    /// What the scripts after the answer left.
    #[serde(default)]
    pub scripts: ScriptsAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Exchange {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<KeyValue>,
    pub body: SentBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SentBody {
    None,
    /// Up to `SHOWN_LIMIT`.
    Text {
        text: String,
    },
    Bytes {
        size: u32,
    },
    Multipart {
        fields: Vec<String>,
    },
}

/// The image an answer's bytes make, inline: past this, it is saved rather than shown.
const IMAGE_LIMIT: usize = 10 * 1024 * 1024;

/// Why nothing came back, each a code the front translates.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SendError {
    /// Environments resolve them (v0.11); until then a request carrying one cannot leave.
    #[error("The variable {0} has no value")]
    Variable(String),
    #[error("The URL cannot be sent: {0}")]
    InvalidUrl(String),
    #[error("The host name does not resolve: {0}")]
    Unresolved(String),
    #[error("The connection was refused: {0}")]
    Refused(String),
    #[error("The secure connection failed: {0}")]
    Tls(String),
    #[error("No answer within {} ms", .0.value)]
    Timeout(Limit),
    #[error("More than {} redirects", .0.value)]
    TooManyRedirects(Limit),
    #[error("The file {0} cannot be read")]
    FileUnreadable(String),
    #[error("The file {0} is heavier than a send reads")]
    FileTooLarge(String),
    #[error("The send was cancelled")]
    Cancelled,
    /// The send's task panicked: never told as a cancel, and the history is still written.
    #[error("The send stopped on an internal error")]
    Fell,
    #[error("The GraphQL variables are not a JSON object: {0}")]
    GraphqlVariables(String),
    /// The server answered the WebSocket handshake with this status instead of 101.
    #[error("The server refused the WebSocket: {0}")]
    Handshake(u16),
    #[error("Network error: {0}")]
    Network(String),
    /// A socket's URL on a scheme that is not one a socket opens on; `twin` is the same URL on
    /// `ws://` or `wss://`, when it was typed on `http://` or `https://`.
    #[error("A WebSocket opens on ws:// or wss://")]
    SocketScheme { twin: Option<String> },
    /// A header that cannot be built: named, with who wrote it, rather than blamed on the URL.
    #[error("The header {name} cannot be sent: its {fault:?} is not valid")]
    Header {
        name: String,
        fault: HeaderFault,
        set_by: SetBy,
    },
}

/// Who put a header on a request that no row of its own wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImpliedSource {
    Body,
    /// A folder or the collection, named in `from`.
    Above,
    /// The application's own: `User-Agent`, `Accept`.
    Default,
    /// `Host`, which the client writes from the URL.
    Url,
}

/// A header sent without a row of the request's own: the editor lists them under its table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpliedHeader {
    pub name: String,
    pub value: String,
    pub source: ImpliedSource,
    pub from: Option<HttpOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Wrote {
    Request,
    Auth,
    Above(HttpOrigin),
    Body,
    Default,
}

struct Written {
    name: String,
    value: String,
    by: Wrote,
}

/// What will go on the wire, composed before anything is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub method: HttpMethod,
    pub url: Url,
    pub headers: Vec<(String, String)>,
    pub body: OutgoingBody,
    /// The API key's name, lowercased: a header or a query pair the history masks.
    pub secrets: Vec<String>,
    /// The secret variables in force, by name and value: the exchange shows their names.
    pub secret_values: Vec<(String, String)>,
    /// Its answer is read as GraphQL.
    pub graphql: bool,
    /// Its timeout, redirects and TLS: the defaults until the command sets what is inherited.
    pub transport: Transport,
    pub limits: Limits,
    /// The jar as the command read it under the lock, for the hops to read and fill. `None`
    /// sends no cookie and keeps none, at any hop.
    pub jar: Option<Vec<JarCookie>>,
}

impl Outgoing {
    pub fn timeout(&self) -> Limit {
        Limit {
            value: self.transport.timeout_ms,
            set_by: self.limits.timeout.clone(),
        }
    }

    pub fn redirects(&self) -> Limit {
        Limit {
            value: self.transport.max_redirects,
            set_by: self.limits.redirects.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutgoingBody {
    None,
    Bytes(Vec<u8>),
    /// Text fields, and files already read.
    Multipart(Vec<(String, Part)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    File { name: String, bytes: Vec<u8> },
}

fn sent(rows: &[KeyValue]) -> impl Iterator<Item = &KeyValue> {
    rows.iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
}

/// Its size is checked before it is read, and the read stops past it: the file may grow.
fn read(path: &str) -> Result<Vec<u8>, SendError> {
    let limit = SENT_FILE_MEGABYTES * 1024 * 1024;
    let unreadable = |_| SendError::FileUnreadable(path.to_string());
    let file = std::fs::File::open(path).map_err(unreadable)?;
    if file.metadata().map_err(unreadable)?.len() > limit {
        return Err(SendError::FileTooLarge(path.to_string()));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(SendError::FileTooLarge(path.to_string()));
    }
    Ok(bytes)
}

/// The first `{{variable}}` left in what will be sent, in reading order: one no level sets.
fn first_variable(
    kind: RequestKind,
    document: &RequestDocument,
    inherited: &Inherited,
) -> Option<String> {
    variables::texts(kind, document, inherited)
        .into_iter()
        .find_map(|text| variables::names_in(text).into_iter().next())
}

/// `api.example.com/users` is sent as `http://api.example.com/users`, as a browser would.
fn parse_url(typed: &str) -> Result<Url, SendError> {
    let typed = typed.trim();
    let url = if typed.contains("://") {
        Url::parse(typed)
    } else {
        Url::parse(&format!("http://{typed}"))
    };
    let url = url.map_err(|error| SendError::InvalidUrl(error.to_string()))?;
    // ⚠️ Why, never the URL itself: a detail is shown and logged, and a URL carries a key in
    // its query or a password before its host.
    if !matches!(url.scheme(), "http" | "https") {
        return Err(SendError::InvalidUrl(format!(
            "the scheme {}",
            url.scheme()
        )));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(SendError::InvalidUrl("no host".to_string()));
    }
    Ok(url)
}

/// The `Content-Type` its kind and its body imply: a socket has no body, nor a GraphQL `GET`.
fn content_type(kind: RequestKind, document: &RequestDocument) -> Option<&'static str> {
    match kind {
        RequestKind::Http => implied_content_type(&document.body),
        RequestKind::Graphql => (!document.graphql.as_get).then_some("application/json"),
        RequestKind::Websocket => None,
    }
}

/// Every header of a request and who wrote it: the inherited ones, its own over them by name,
/// then, each only where no row sets it, the auth's, the body's type and the application's own.
fn written(
    document: &RequestDocument,
    inherited: &Inherited,
    content_type: Option<&str>,
) -> Vec<Written> {
    let mut headers: Vec<Written> = Vec::new();
    let mut set = |name: &str, value: &str, by: Wrote| {
        headers.retain(|known| !known.name.eq_ignore_ascii_case(name));
        headers.push(Written {
            name: name.to_string(),
            value: value.to_string(),
            by,
        });
    };
    for known in &inherited.headers {
        set(
            known.header.key.trim(),
            &known.header.value,
            Wrote::Above(known.from.clone()),
        );
    }
    for row in sent(&document.headers) {
        set(row.key.trim(), &row.value, Wrote::Request);
    }

    let mut unless_set = |name: &str, value: String, by: Wrote| {
        if !headers
            .iter()
            .any(|known| known.name.eq_ignore_ascii_case(name))
        {
            headers.push(Written {
                name: name.to_string(),
                value,
                by,
            });
        }
    };
    match auth_of(document, inherited) {
        RequestAuth::Basic { username, password } => {
            let pair =
                base64::engine::general_purpose::STANDARD.encode(format!("{username}:{password}"));
            unless_set("Authorization", format!("Basic {pair}"), Wrote::Auth);
        }
        RequestAuth::Bearer { token } => {
            unless_set(
                "Authorization",
                format!("Bearer {}", token.trim()),
                Wrote::Auth,
            );
        }
        RequestAuth::ApiKey {
            name,
            value,
            place: KeyPlace::Header,
        } if !name.trim().is_empty() => unless_set(name.trim(), value.clone(), Wrote::Auth),
        _ => {}
    }
    if let Some(content_type) = content_type {
        unless_set("Content-Type", content_type.to_string(), Wrote::Body);
    }
    // Its row switched off, here or above, is how a request is sent without any.
    if !inherited.user_agent_off && !switches_off(&document.headers, "user-agent") {
        unless_set("User-Agent", USER_AGENT.to_string(), Wrote::Default);
    }
    // The client would add it by itself: written here, it is in what the history shows as sent.
    unless_set("Accept", ACCEPT_ANYTHING.to_string(), Wrote::Default);
    headers
}

/// The headers a generated program writes: what a send writes, but the application's own —
/// the program names itself —, a Basic auth, which each target writes its own way, and a
/// multipart form's type, which carries a boundary the tool alone chooses.
pub fn written_for_code(
    kind: RequestKind,
    document: &RequestDocument,
    inherited: &Inherited,
) -> Vec<(String, String)> {
    let basic = matches!(auth_of(document, inherited), RequestAuth::Basic { .. });
    let multipart =
        kind == RequestKind::Http && matches!(document.body, RequestBody::Multipart { .. });
    written(document, inherited, content_type(kind, document))
        .into_iter()
        .filter(|header| header.by != Wrote::Default)
        .filter(|header| !(basic && header.by == Wrote::Auth))
        .filter(|header| !(multipart && header.by == Wrote::Body))
        .map(|header| (header.name, header.value))
        .collect()
}

pub fn auth_of<'a>(document: &'a RequestDocument, inherited: &'a Inherited) -> &'a RequestAuth {
    match &document.auth {
        RequestAuth::Inherit => &inherited.auth,
        own => own,
    }
}

/// `api.example.com:8443`, the port only when it is not its scheme's own. A `{{variable}}`
/// reads as a host name, and is not one until it is filled.
fn host_of(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    if !variables::names_in(host).is_empty() {
        return None;
    }
    Some(
        url.port()
            .map_or_else(|| host.to_string(), |port| format!("{host}:{port}")),
    )
}

/// What a request sends without a row of its own, read from what `compose` writes: the two
/// cannot disagree. Nothing is refused here: a URL that does not read yet has no `Host`.
pub fn implied(
    kind: RequestKind,
    document: &RequestDocument,
    inherited: &Inherited,
) -> Vec<ImpliedHeader> {
    let headers = written(document, inherited, content_type(kind, document));
    let typed_host = headers
        .iter()
        .any(|known| known.name.eq_ignore_ascii_case("host"));
    let mut listed: Vec<ImpliedHeader> = headers
        .into_iter()
        .filter_map(|header| {
            let (source, from) = match header.by {
                Wrote::Request | Wrote::Auth => return None,
                Wrote::Above(origin) => (ImpliedSource::Above, Some(origin)),
                Wrote::Body => (ImpliedSource::Body, None),
                Wrote::Default => (ImpliedSource::Default, None),
            };
            Some(ImpliedHeader {
                name: header.name,
                value: header.value,
                source,
                from,
            })
        })
        .collect();
    let url = match kind {
        RequestKind::Websocket => websocket::socket_url(&document.url).unwrap_or_default(),
        RequestKind::Http | RequestKind::Graphql => document.url.clone(),
    };
    if !typed_host && let Some(host) = parse_url(&url).ok().as_ref().and_then(host_of) {
        listed.push(ImpliedHeader {
            name: "Host".to_string(),
            value: host,
            source: ImpliedSource::Url,
            from: None,
        });
    }
    listed.sort_by_key(|header| header.source);
    listed
}

/// The request as it will be sent: the headers inherited, then its own over them by name, the
/// auth resolved, the body built and its files read.
pub fn compose(
    kind: RequestKind,
    method: HttpMethod,
    document: &RequestDocument,
    inherited: &Inherited,
) -> Result<Outgoing, SendError> {
    if let Some(name) = first_variable(kind, document, inherited) {
        return Err(SendError::Variable(name));
    }
    let mut url = parse_url(&document.url)?;
    let graphql = (kind == RequestKind::Graphql).then_some(&document.graphql);
    let method = match graphql {
        Some(graphql) if graphql.as_get => HttpMethod::Get,
        Some(_) => HttpMethod::Post,
        None => method,
    };

    let auth = auth_of(document, inherited);
    if let RequestAuth::ApiKey {
        name,
        value,
        place: KeyPlace::Query,
    } = auth
        && !name.trim().is_empty()
    {
        url.query_pairs_mut().append_pair(name.trim(), value);
    }

    let body = match graphql {
        Some(graphql) => graphql_body(graphql, &mut url)?,
        None => body_of(&document.body)?,
    };
    // A multipart type carries its boundary, which reqwest alone knows.
    let implied =
        content_type(kind, document).filter(|_| !matches!(body, OutgoingBody::Multipart(_)));
    let headers = written(document, inherited, implied);
    // ⚠️ Before the client builds it: its builder says « invalid URL » for a header it refuses.
    if let Some((header, fault)) = headers
        .iter()
        .find_map(|header| Some((header, header_fault(&header.name, &header.value)?)))
    {
        return Err(SendError::Header {
            name: header.name.clone(),
            fault,
            set_by: match &header.by {
                Wrote::Above(origin) => SetBy::Above(origin.clone()),
                _ => SetBy::Request,
            },
        });
    }
    let headers = headers
        .into_iter()
        .map(|header| (header.name, header.value))
        .collect();

    let secrets = match auth {
        RequestAuth::ApiKey { name, .. } if !name.trim().is_empty() => {
            vec![name.trim().to_ascii_lowercase()]
        }
        _ => Vec::new(),
    };

    let set_by = |own: bool, above: &SetBy| {
        if own { SetBy::Request } else { above.clone() }
    };

    Ok(Outgoing {
        method,
        url,
        headers,
        body,
        secrets,
        secret_values: Vec::new(),
        graphql: graphql.is_some(),
        jar: None,
        transport: inherited.transport.over(&document.transport),
        limits: Limits {
            timeout: set_by(
                document.transport.timeout_ms.is_some(),
                &inherited.limits.timeout,
            ),
            redirects: set_by(
                document.transport.max_redirects.is_some(),
                &inherited.limits.redirects,
            ),
        },
    })
}

/// A GraphQL operation as a JSON body, or in the query of a `GET`.
fn graphql_body(graphql: &GraphqlDocument, url: &mut Url) -> Result<OutgoingBody, SendError> {
    let variables = graphql::variables(graphql).map_err(SendError::GraphqlVariables)?;
    if !graphql.as_get {
        let body = graphql::body(graphql, variables).into_bytes();
        return Ok(OutgoingBody::Bytes(body));
    }
    let mut pairs = url.query_pairs_mut();
    pairs.append_pair("query", &graphql.query);
    if let Some(variables) = variables {
        pairs.append_pair("variables", variables);
    }
    if let Some(name) = graphql
        .operation_name
        .as_deref()
        .filter(|name| !name.is_empty())
    {
        pairs.append_pair("operationName", name);
    }
    Ok(OutgoingBody::None)
}

fn body_of(body: &RequestBody) -> Result<OutgoingBody, SendError> {
    Ok(match body {
        RequestBody::None => OutgoingBody::None,
        RequestBody::Json { text } | RequestBody::Text { text } => {
            OutgoingBody::Bytes(text.clone().into_bytes())
        }
        RequestBody::Form { fields } => {
            let encoded = url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(sent(fields).map(|row| (row.key.trim(), row.value.as_str())))
                .finish();
            OutgoingBody::Bytes(encoded.into_bytes())
        }
        RequestBody::Multipart { parts } => {
            let mut fields = Vec::new();
            for part in parts
                .iter()
                .filter(|part| part.enabled && !part.key.trim().is_empty())
            {
                let value = if part.file {
                    Part::File {
                        name: Path::new(&part.value)
                            .file_name()
                            .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
                        bytes: read(&part.value)?,
                    }
                } else {
                    Part::Text(part.value.clone())
                };
                fields.push((part.key.trim().to_string(), value));
            }
            OutgoingBody::Multipart(fields)
        }
        RequestBody::Binary { path } => OutgoingBody::Bytes(read(path)?),
    })
}

/// Its type says so, or failing one, its bytes read as UTF-8.
fn is_text(content_type: Option<&str>, bytes: &[u8]) -> bool {
    let Some(kind) = content_type.map(str::to_ascii_lowercase) else {
        return std::str::from_utf8(bytes).is_ok();
    };
    let essence = kind.split(';').next().unwrap_or_default().trim();
    if essence.starts_with("text/")
        || [
            "json",
            "xml",
            "javascript",
            "x-www-form-urlencoded",
            "graphql",
            "yaml",
        ]
        .iter()
        .any(|word| essence.contains(word))
    {
        return true;
    }
    if ["image/", "audio/", "video/", "font/"]
        .iter()
        .any(|family| essence.starts_with(family))
        || essence == "application/octet-stream"
        || essence == "application/pdf"
        || essence == "application/zip"
    {
        return false;
    }
    std::str::from_utf8(bytes).is_ok()
}

/// What failed, read from the error and the chain under it: reqwest names neither DNS nor TLS.
/// Windows' own codes for a name that does not resolve: `WSAHOST_NOT_FOUND`, `WSATRY_AGAIN`,
/// `WSANO_RECOVERY`, `WSANO_DATA`.
const NAME_NOT_FOUND: std::ops::RangeInclusive<i32> = 11001..=11004;

/// What a connection that failed ran into, read off the chain of its causes: one reading for
/// a request and for a socket, so the same failure has the same name on both. `None` when the
/// chain names nothing known. `timeout` is the delay that was waited, when one was.
///
/// ⚠️ By its code before its words: Windows words its errors in the system's language, and
/// « Hôte inconnu » matches no wording — a socket said « Erreur réseau » where a request,
/// whose client prefixes the same failure with `dns error`, named it.
pub(crate) fn cause_of(
    error: &(dyn std::error::Error + 'static),
    timeout: Option<&Limit>,
) -> Option<SendError> {
    let mut cause = Some(error);
    while let Some(current) = cause {
        if current.downcast_ref::<rustls::Error>().is_some() {
            return Some(SendError::Tls(current.to_string()));
        }
        if let Some(io) = current.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::ConnectionRefused => {
                    return Some(SendError::Refused(io.to_string()));
                }
                std::io::ErrorKind::TimedOut => {
                    if let Some(limit) = timeout {
                        return Some(SendError::Timeout(limit.clone()));
                    }
                }
                _ => {}
            }
            if io
                .raw_os_error()
                .is_some_and(|code| cfg!(windows) && NAME_NOT_FOUND.contains(&code))
            {
                return Some(SendError::Unresolved(io.to_string()));
            }
            // ⚠️ `io::Error::source` skips the error it wraps, where rustls puts its own.
            if let Some(inner) = io.get_ref() {
                cause = Some(inner);
                continue;
            }
        }
        let text = current.to_string().to_ascii_lowercase();
        if text.contains("dns error")
            || text.contains("failed to lookup")
            || text.contains("no such host")
        {
            return Some(SendError::Unresolved(current.to_string()));
        }
        if text.contains("certificate") || text.contains("invalid peer") {
            return Some(SendError::Tls(current.to_string()));
        }
        cause = current.source();
    }
    None
}

fn failure(error: &reqwest::Error, timeout: &Limit) -> SendError {
    if error.is_timeout() {
        return SendError::Timeout(timeout.clone());
    }
    if error.is_builder() {
        // `reqwest` names the URL in its own message: the cause under it does not.
        return SendError::InvalidUrl(innermost(error));
    }
    cause_of(error, Some(timeout)).unwrap_or_else(|| SendError::Network(innermost(error)))
}

/// The last cause of a chain, in its own words: what « Erreur réseau » is followed by, when it
/// is all that can be said.
pub(crate) fn innermost(error: &(dyn std::error::Error + 'static)) -> String {
    let mut last = error;
    while let Some(next) = last.source() {
        last = next;
    }
    last.to_string()
}

fn wire_method(method: HttpMethod) -> reqwest::Method {
    match method {
        HttpMethod::Get => reqwest::Method::GET,
        HttpMethod::Post => reqwest::Method::POST,
        HttpMethod::Put => reqwest::Method::PUT,
        HttpMethod::Patch => reqwest::Method::PATCH,
        HttpMethod::Delete => reqwest::Method::DELETE,
        HttpMethod::Head => reqwest::Method::HEAD,
        HttpMethod::Options => reqwest::Method::OPTIONS,
    }
}

pub(crate) fn install_crypto() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // `Err` is another provider already installed: one is all a process needs.
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// The answer, and every byte of its body that was read.
struct Received {
    response: SentResponse,
    kept: Kept,
}

struct Kept {
    content_type: Option<String>,
    bytes: Vec<u8>,
    /// What a note made of the answer masks: the secret variables, and what the request sent
    /// as a secret (`history::sent_secrets`).
    secret_values: Vec<(String, String)>,
    echoed: Vec<String>,
}

/// An answer's text as a note keeps it, and whether a secret was masked in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteText {
    pub text: String,
    pub masked: bool,
}

/// The request as it left, a secret variable's value written as its `{{name}}`.
pub fn exchange(outgoing: &Outgoing) -> Exchange {
    let hide = |text: &str| variables::hide(text, &outgoing.secret_values);
    let body = match &outgoing.body {
        OutgoingBody::None => SentBody::None,
        OutgoingBody::Bytes(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => SentBody::Text {
                text: hide(&text.chars().take(SHOWN_LIMIT).collect::<String>()),
            },
            Err(_) => SentBody::Bytes {
                size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            },
        },
        OutgoingBody::Multipart(parts) => SentBody::Multipart {
            fields: parts.iter().map(|(key, _)| key.clone()).collect(),
        },
    };
    Exchange {
        method: outgoing.method,
        url: hide(outgoing.url.as_str()),
        headers: outgoing
            .headers
            .iter()
            .map(|(key, value)| KeyValue {
                key: key.clone(),
                value: hide(value),
                ..KeyValue::default()
            })
            .collect(),
        body,
    }
}

/// One request of a send: the first as composed, then one a redirect followed.
struct Hop {
    method: reqwest::Method,
    url: Url,
    /// Without the jar's `Cookie`, read again for each hop's own URL.
    headers: Vec<(String, String)>,
    body: OutgoingBody,
}

/// What a redirect to another host does not carry over, as a browser drops them.
const NOT_ACROSS_HOSTS: [&str; 5] = [
    "authorization",
    "cookie",
    "cookie2",
    "proxy-authorization",
    "www-authenticate",
];
/// What describes a body a 301, 302 or 303 leaves behind.
const OF_THE_BODY: [&str; 4] = [
    "content-type",
    "content-length",
    "content-encoding",
    "transfer-encoding",
];

fn without(headers: &mut Vec<(String, String)>, names: &[&str]) {
    headers.retain(|(name, _)| !names.iter().any(|gone| name.eq_ignore_ascii_case(gone)));
}

/// The page a redirect comes from, as the client said it when it followed them itself: never
/// from `https` to `http`, and without its credentials or its fragment.
fn referer(from: &Url, to: &Url) -> Option<String> {
    if from.scheme() == "https" && to.scheme() == "http" {
        return None;
    }
    let mut referer = from.clone();
    let _ = referer.set_username("");
    let _ = referer.set_password(None);
    referer.set_fragment(None);
    Some(referer.to_string())
}

impl Hop {
    /// The request a redirect asks for, or `None` when the answer is not one to follow. The
    /// client's own rules, kept: a 301, 302 or 303 becomes a `GET` without its body, a 307 or
    /// 308 keeps both; another host gets neither the `Authorization` nor a typed `Cookie`; a
    /// `Location` is read against the URL that answered.
    fn after(&self, status: u16, headers: &[KeyValue]) -> Option<Self> {
        let keeps_body = match status {
            301..=303 => false,
            307 | 308 => true,
            _ => return None,
        };
        let location = headers
            .iter()
            .find(|header| header.key.eq_ignore_ascii_case("location"))?;
        let url = self.url.join(location.value.trim()).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let mut next = Self {
            method: self.method.clone(),
            url,
            headers: self.headers.clone(),
            body: self.body.clone(),
        };
        if !keeps_body {
            next.body = OutgoingBody::None;
            without(&mut next.headers, &OF_THE_BODY);
            if !matches!(next.method, reqwest::Method::GET | reqwest::Method::HEAD) {
                next.method = reqwest::Method::GET;
            }
        }
        if next.url.host_str() != self.url.host_str()
            || next.url.port_or_known_default() != self.url.port_or_known_default()
        {
            without(&mut next.headers, &NOT_ACROSS_HOSTS);
        }
        without(&mut next.headers, &["referer"]);
        if let Some(referer) = referer(&self.url, &next.url) {
            next.headers.push(("Referer".to_string(), referer));
        }
        Some(next)
    }

    /// The jar's `Cookie` for this hop's URL, unless one is typed: what is typed wins, as for
    /// `Authorization`.
    fn cookie(&self, jar: Option<&[JarCookie]>) -> Option<String> {
        if self
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("cookie"))
        {
            return None;
        }
        cookies::header_for(jar?, &self.url, Utc::now())
    }
}

fn request(client: &reqwest::Client, hop: &Hop, cookie: Option<&str>) -> reqwest::RequestBuilder {
    let mut request = client.request(hop.method.clone(), hop.url.clone());
    for (key, value) in &hop.headers {
        request = request.header(key, value);
    }
    if let Some(cookie) = cookie {
        request = request.header("Cookie", cookie);
    }
    // Copied: a 307 sends the same body again.
    match &hop.body {
        OutgoingBody::None => request,
        OutgoingBody::Bytes(bytes) => request.body(bytes.clone()),
        OutgoingBody::Multipart(parts) => {
            let mut form = reqwest::multipart::Form::new();
            for (key, part) in parts {
                form = match part {
                    Part::Text(text) => form.text(key.clone(), text.clone()),
                    Part::File { name, bytes } => form.part(key.clone(), file_part(name, bytes)),
                };
            }
            request.multipart(form)
        }
    }
}

/// Sent with the type of its file, as a browser does: a server may sort an upload by it.
fn file_part(name: &str, bytes: &[u8]) -> reqwest::multipart::Part {
    let part = || reqwest::multipart::Part::bytes(bytes.to_vec()).file_name(name.to_string());
    // Every type of the table parses; a refusal would only leave reqwest's own default.
    part()
        .mime_str(&super::model::part_type(name))
        .unwrap_or_else(|_| part())
}

/// A client per send, for its TLS. It follows no redirect: `send` does, a hop at a time.
fn client(transport: Transport) -> Result<reqwest::Client, SendError> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .tls_danger_accept_invalid_certs(!transport.verify_tls)
        .build()
        .map_err(|error| SendError::Network(error.to_string()))
}

fn headers_of(response: &reqwest::Response) -> Vec<KeyValue> {
    response
        .headers()
        .iter()
        .map(|(key, value)| KeyValue {
            key: key.to_string(),
            value: String::from_utf8_lossy(value.as_bytes()).into_owned(),
            ..KeyValue::default()
        })
        .collect()
}

/// Where a chain of redirects ended, and what was met on the way.
struct Arrival {
    response: reqwest::Response,
    headers: Vec<KeyValue>,
    redirects: Vec<Redirect>,
    /// What the redirects set, each with the hop that set it.
    cookies: Vec<Cookie>,
}

/// What a chain is followed under: the request's own limits, and the jar its hops share.
struct Chain {
    client: reqwest::Client,
    follows: bool,
    timeout: Limit,
    most: Limit,
    deadline: Instant,
    jar: Option<Vec<JarCookie>>,
    changes: Arc<Mutex<Vec<Change>>>,
}

impl Chain {
    /// ⚠️ The redirects are followed here, one request a hop, and not by the client: it has no
    /// jar, so a cookie set on a 302 — nearly every login — was neither kept nor sent to the
    /// page it leads to. Each hop's `Set-Cookie` goes through the jar's rules as it arrives,
    /// and each hop is sent the line the jar gives for its own URL. The jar is a copy:
    /// `changes` is what the command merges under the lock once the send is over, however it
    /// ended. The delay is the whole chain's, and a cancel aborts it between two hops as
    /// anywhere else.
    async fn follow(mut self, mut hop: Hop) -> Result<Arrival, SendError> {
        let mut redirects: Vec<Redirect> = Vec::new();
        let mut cookies: Vec<Cookie> = Vec::new();
        loop {
            let left = self.deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(SendError::Timeout(self.timeout));
            }
            let cookie = hop.cookie(self.jar.as_deref());
            let response = request(&self.client, &hop, cookie.as_deref())
                .timeout(left)
                .send()
                .await
                .map_err(|error| failure(&error, &self.timeout))?;
            let headers = headers_of(&response);
            if let Some(jar) = self.jar.as_mut() {
                let set = cookies::received(&headers, &hop.url, Utc::now());
                cookies::apply(jar, &set);
                if let Ok(mut changes) = self.changes.lock() {
                    changes.extend(set);
                }
            }
            let status = response.status().as_u16();
            let Some(next) = self.follows.then(|| hop.after(status, &headers)).flatten() else {
                return Ok(Arrival {
                    response,
                    headers,
                    redirects,
                    cookies,
                });
            };
            if redirects.len() >= usize::try_from(self.most.value).unwrap_or(usize::MAX) {
                return Err(SendError::TooManyRedirects(self.most));
            }
            let set: Vec<Cookie> = response::cookies(&headers)
                .into_iter()
                .map(|cookie| Cookie {
                    from: Some(hop.url.to_string()),
                    ..cookie
                })
                .collect();
            redirects.push(Redirect {
                status,
                url: next.url.to_string(),
                from: hop.url.to_string(),
                cookies: set.clone(),
            });
            cookies.extend(set);
            hop = next;
        }
    }
}

async fn send(
    mut outgoing: Outgoing,
    changes: Arc<Mutex<Vec<Change>>>,
) -> Result<Received, SendError> {
    install_crypto();
    let jar = outgoing.jar.take();
    let mut exchange = exchange(&outgoing);
    let is_graphql = outgoing.graphql;
    let timeout = outgoing.timeout();
    let started = Instant::now();
    let chain = Chain {
        client: client(outgoing.transport)?,
        follows: outgoing.transport.follow_redirects,
        most: outgoing.redirects(),
        deadline: started + Duration::from_millis(u64::from(timeout.value)),
        timeout: timeout.clone(),
        jar,
        changes,
    };
    let hop = Hop {
        method: wire_method(outgoing.method),
        url: outgoing.url,
        headers: outgoing.headers,
        body: outgoing.body,
    };
    // The request as it left: with the line its first hop carries.
    with_cookie(&mut exchange, hop.cookie(chain.jar.as_deref()));
    let echoed = super::history::sent_secrets(&exchange, &outgoing.secrets);
    let secret_values = outgoing.secret_values.clone();

    let Arrival {
        mut response,
        headers,
        redirects,
        cookies: set_on_the_way,
    } = chain.follow(hop).await?;
    let failure = |error: reqwest::Error| failure(&error, &timeout);
    let status = response.status();
    let url = response.url().to_string();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);

    let mut bytes = Vec::new();
    let mut incomplete = false;
    while let Some(chunk) = response.chunk().await.map_err(failure)? {
        let room = KEPT_LIMIT - bytes.len();
        if chunk.len() > room {
            bytes.extend_from_slice(&chunk[..room]);
            incomplete = true;
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    let millis = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
    let binary = !is_text(content_type.as_deref(), &bytes);
    let shown = if binary {
        String::new()
    } else {
        // Cut on a character, never inside one.
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(SHOWN_LIMIT)]).into_owned();
        text.trim_end_matches('\u{FFFD}').to_string()
    };
    let cut = binary || bytes.len() > SHOWN_LIMIT || incomplete;
    let language = response::language(content_type.as_deref(), &shown);
    let pretty = (language == Language::Json && !cut)
        .then(|| response::pretty_json(&shown))
        .flatten();
    let graphql = (is_graphql && !cut)
        .then(|| graphql::result(&shown))
        .flatten();

    Ok(Received {
        response: SentResponse {
            status: status.as_u16(),
            reason: status.canonical_reason().unwrap_or_default().to_string(),
            millis,
            size: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            url,
            cookies: set_on_the_way
                .into_iter()
                .chain(response::cookies(&headers))
                .collect(),
            headers,
            cut,
            body: shown,
            binary,
            incomplete,
            redirects,
            language,
            pretty,
            exchange,
            graphql,
            scripts: ScriptsAnswer::default(),
        },
        kept: Kept {
            content_type,
            bytes,
            secret_values,
            echoed,
        },
    })
}

fn with_cookie(exchange: &mut Exchange, line: Option<String>) {
    if let Some(line) = line {
        exchange.headers.push(KeyValue {
            key: "Cookie".to_string(),
            value: line,
            ..KeyValue::default()
        });
    }
}

/// A send with no id and nothing kept: a script's `pm.sendRequest`. Beside the answer, what the
/// hops did to the jar.
pub(crate) async fn alone(outgoing: Outgoing) -> (Result<SentResponse, SendError>, Vec<Change>) {
    let changes: Arc<Mutex<Vec<Change>>> = Arc::default();
    let answer = send(outgoing, Arc::clone(&changes))
        .await
        .map(|received| received.response);
    let changes = changes
        .lock()
        .map(|mut set| std::mem::take(&mut *set))
        .unwrap_or_default();
    (answer, changes)
}

/// The sends under way and the last body of each, by the id the front gave: what « Annuler »
/// aborts, and what « Enregistrer dans un fichier » writes.
#[derive(Default)]
pub struct Sending {
    /// Numbered, so a send replaced under the same id does not clear its successor's entry.
    running: Mutex<HashMap<String, (u64, AbortHandle)>>,
    started: AtomicU64,
    bodies: Mutex<HashMap<String, Arc<Kept>>>,
    /// The script hosts at work, by the same id: a cancel reaches a script too.
    hosts: Mutex<HashMap<String, Killer>>,
}

/// A task aborted was cancelled; one that panicked fell, which a cancel must not hide.
fn ended(error: &tokio::task::JoinError) -> SendError {
    if error.is_panic() {
        SendError::Fell
    } else {
        SendError::Cancelled
    }
}

impl Sending {
    /// A task of its own, so cancelling aborts it wherever it waits. Beside the answer, what
    /// the hops did to the jar: kept even when the chain ended on a failure, as a browser keeps
    /// the cookie of a login whose landing page did not load.
    pub async fn run(
        &self,
        runtime: &tokio::runtime::Handle,
        id: &str,
        outgoing: Outgoing,
    ) -> (Result<SentResponse, SendError>, Vec<Change>) {
        let changes: Arc<Mutex<Vec<Change>>> = Arc::default();
        let task = runtime.spawn(send(outgoing, Arc::clone(&changes)));
        let number = self.started.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut running) = self.running.lock()
            && let Some((_, previous)) =
                running.insert(id.to_string(), (number, task.abort_handle()))
        {
            previous.abort();
        }
        let answer = task.await;
        if let Ok(mut running) = self.running.lock()
            && running
                .get(id)
                .is_some_and(|(current, _)| *current == number)
        {
            running.remove(id);
        }
        let answer = answer
            .map_err(|error| ended(&error))
            .flatten()
            .map(|received| {
                if let Ok(mut bodies) = self.bodies.lock() {
                    bodies.insert(id.to_string(), Arc::new(received.kept));
                }
                received.response
            });
        let changes = changes
            .lock()
            .map(|mut set| std::mem::take(&mut *set))
            .unwrap_or_default();
        (answer, changes)
    }

    /// `false` when nothing was under way under that id.
    pub fn cancel(&self, id: &str) -> bool {
        let script = self
            .hosts
            .lock()
            .ok()
            .and_then(|hosts| hosts.get(id).map(Killer::kill))
            .is_some();
        let send = self
            .running
            .lock()
            .ok()
            .and_then(|running| running.get(id).map(|(_, task)| task.abort()))
            .is_some();
        script || send
    }

    /// Every send and its scripts: another library is being opened.
    pub fn cancel_all(&self) {
        if let Ok(hosts) = self.hosts.lock() {
            hosts.values().for_each(Killer::kill);
        }
        if let Ok(running) = self.running.lock() {
            running.values().for_each(|(_, task)| task.abort());
        }
    }

    /// The host running a send's scripts, for as long as they run.
    pub fn watch(&self, id: &str, killer: Option<Killer>) {
        if let Ok(mut hosts) = self.hosts.lock() {
            match killer {
                Some(killer) => hosts.insert(id.to_string(), killer),
                None => hosts.remove(id),
            };
        }
    }

    /// Durable, and the staged file removed on failure: a body cut short by a full disk is a
    /// response left in the clear under a name nobody chose.
    pub fn save(&self, id: &str, path: &Path) -> Result<bool, std::io::Error> {
        let Some(kept) = self.kept(id) else {
            return Ok(false);
        };
        crate::durable::write(path, &kept.bytes)?;
        Ok(true)
    }

    /// An image answer as a `data:` URI, which the page shows; `None` for anything else.
    pub fn image(&self, id: &str) -> Option<String> {
        let kept = self.kept(id)?;
        let kind = kept.content_type.as_deref()?.split(';').next()?.trim();
        (kind.to_ascii_lowercase().starts_with("image/") && kept.bytes.len() <= IMAGE_LIMIT).then(
            || {
                let encoded = base64::engine::general_purpose::STANDARD.encode(&kept.bytes);
                format!("data:{kind};base64,{encoded}")
            },
        )
    }

    /// The text of an answer made a note: what the request sent as a secret masked wherever it
    /// is said back, as the history keeps it. The answer shown is left as it came. Without an
    /// answer kept under `id` (a run's), what its exchange shows: its auth and cookies.
    pub fn note_text(&self, id: Option<&str>, exchange: &Exchange, text: &str) -> NoteText {
        let mut echoed = super::history::sent_secrets(exchange, &[]);
        let mut hidden = text.to_string();
        if let Some(kept) = id.and_then(|id| self.kept(id)) {
            hidden = variables::hide(text, &kept.secret_values);
            echoed.extend(kept.echoed.iter().cloned());
            echoed.sort_by_key(|value| std::cmp::Reverse(value.len()));
        }
        let masked = super::history::masked_echo(&hidden, &echoed);
        NoteText {
            masked: masked != text,
            text: masked,
        }
    }

    fn kept(&self, id: &str) -> Option<Arc<Kept>> {
        self.bodies.lock().ok()?.get(id).cloned()
    }

    pub fn forget(&self, id: &str) {
        if let Ok(mut bodies) = self.bodies.lock() {
            bodies.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::{ContainerSettings, FormPart, HttpItemKind};
    use crate::http::settings::inherit;
    use crate::http::transport::TransportSettings;

    fn row(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn off(key: &str) -> KeyValue {
        KeyValue {
            enabled: false,
            ..row(key, "x")
        }
    }

    fn document(url: &str) -> RequestDocument {
        RequestDocument {
            url: url.to_string(),
            ..RequestDocument::default()
        }
    }

    fn origin(name: &str) -> HttpOrigin {
        HttpOrigin {
            kind: HttpItemKind::Collection,
            id: name.to_lowercase(),
            name: name.to_string(),
        }
    }

    fn above(settings: ContainerSettings) -> Inherited {
        inherit(&[(origin("Shop"), settings)])
    }

    fn headers_above(rows: Vec<KeyValue>) -> Inherited {
        above(ContainerSettings {
            headers: rows,
            ..ContainerSettings::default()
        })
    }

    fn post(document: &RequestDocument, inherited: &Inherited) -> Result<Outgoing, SendError> {
        compose(RequestKind::Http, HttpMethod::Post, document, inherited)
    }

    fn value<'a>(outgoing: &'a Outgoing, name: &str) -> Option<&'a str> {
        outgoing
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Without a scheme, sent over HTTP as a browser would; another scheme, or no host, refused
    /// by a reason that never repeats the URL — a key or a password may sit in it.
    #[test]
    fn a_url_is_sent_over_http_unless_it_says_https_and_anything_else_is_refused() {
        let bare = post(&document("  api.shop.test/a?x=1 "), &inherit(&[])).unwrap();
        let secure = post(&document("https://api.shop.test"), &inherit(&[])).unwrap();

        assert_eq!(bare.url.as_str(), "http://api.shop.test/a?x=1");
        assert_eq!(secure.url.scheme(), "https");
        for url in [
            "ftp://user:s3cret@shop.test/",
            "file:///etc/hosts",
            "https://",
            "http://:8080/",
            "not a url with spaces://",
        ] {
            match post(&document(url), &inherit(&[])) {
                Err(SendError::InvalidUrl(reason)) => assert!(
                    !reason.contains("s3cret") && !reason.contains("hosts"),
                    "{url}: {reason}"
                ),
                other => panic!("{url}: {other:?}"),
            }
        }
    }

    /// The first `{{name}}` no level set, in reading order: the request cannot leave with it.
    #[test]
    fn a_name_left_anywhere_stops_the_request_by_the_first_one() {
        let mut held = document("https://shop.test/{{path}}");
        held.headers = vec![row("X-Token", "{{token}}")];

        let in_url = post(&held, &inherit(&[]));
        held.url = "https://shop.test/".to_string();
        let in_header = post(&held, &inherit(&[]));
        let above = post(
            &document("https://shop.test/"),
            &headers_above(vec![row("X-Tenant", "{{tenant}}")]),
        );

        assert_eq!(in_url, Err(SendError::Variable("path".to_string())));
        assert_eq!(in_header, Err(SendError::Variable("token".to_string())));
        assert_eq!(above, Err(SendError::Variable("tenant".to_string())));
    }

    /// The inherited headers, its own over them by name whatever the case; a row switched off or
    /// unnamed sends nothing.
    #[test]
    fn its_own_headers_go_over_the_inherited_ones_by_name() {
        let mut held = document("https://shop.test/");
        held.headers = vec![
            row("x-tenant", "mine"),
            off("X-Debug"),
            row(" ", "unnamed"),
            row(" X-Own ", "1"),
        ];

        let sent = post(
            &held,
            &headers_above(vec![row("X-Tenant", "theirs"), row("X-Debug", "1")]),
        )
        .unwrap();

        assert_eq!(value(&sent, "X-Tenant"), Some("mine"));
        assert_eq!(value(&sent, "X-Debug"), Some("1"));
        assert_eq!(value(&sent, "X-Own"), Some("1"));
        assert!(sent.headers.iter().all(|(key, _)| !key.trim().is_empty()));
    }

    /// Each auth, its own or inherited, becomes its header or a query pair — unless a row of its
    /// own already writes it — and an API key's name is what the history masks.
    #[test]
    fn the_auth_becomes_a_header_or_a_query_pair_unless_a_row_writes_it() {
        let with = |auth: RequestAuth| RequestDocument {
            auth,
            ..document("https://shop.test/a?x=1")
        };
        let basic = post(
            &with(RequestAuth::Basic {
                username: "ada".to_string(),
                password: "pw".to_string(),
            }),
            &inherit(&[]),
        )
        .unwrap();
        let bearer = post(
            &with(RequestAuth::Bearer {
                token: " t0k3n ".to_string(),
            }),
            &inherit(&[]),
        )
        .unwrap();
        let header_key = post(
            &with(RequestAuth::ApiKey {
                name: " X-Api-Key ".to_string(),
                value: "k".to_string(),
                place: KeyPlace::Header,
            }),
            &inherit(&[]),
        )
        .unwrap();
        let query_key = post(
            &with(RequestAuth::ApiKey {
                name: "api key".to_string(),
                value: "k&1".to_string(),
                place: KeyPlace::Query,
            }),
            &inherit(&[]),
        )
        .unwrap();
        let unnamed_key = post(
            &with(RequestAuth::ApiKey {
                name: " ".to_string(),
                value: "k".to_string(),
                place: KeyPlace::Query,
            }),
            &inherit(&[]),
        )
        .unwrap();
        let inherited = post(
            &document("https://shop.test/"),
            &above(ContainerSettings {
                auth: RequestAuth::Bearer {
                    token: "above".to_string(),
                },
                ..ContainerSettings::default()
            }),
        )
        .unwrap();
        let mut typed = with(RequestAuth::Bearer {
            token: "t".to_string(),
        });
        typed.headers = vec![row("authorization", "Custom x")];
        let typed = post(&typed, &inherit(&[])).unwrap();

        assert_eq!(value(&basic, "Authorization"), Some("Basic YWRhOnB3"));
        assert_eq!(value(&bearer, "Authorization"), Some("Bearer t0k3n"));
        assert_eq!(
            (
                value(&header_key, "X-Api-Key"),
                header_key.secrets.as_slice()
            ),
            (Some("k"), ["x-api-key".to_string()].as_slice())
        );
        assert_eq!(
            query_key.url.as_str(),
            "https://shop.test/a?x=1&api+key=k%261"
        );
        assert_eq!(query_key.secrets, ["api key"]);
        assert_eq!(
            (unnamed_key.url.as_str(), unnamed_key.secrets.len()),
            ("https://shop.test/a?x=1", 0)
        );
        assert_eq!(value(&inherited, "Authorization"), Some("Bearer above"));
        assert_eq!(value(&typed, "Authorization"), Some("Custom x"));
    }

    #[test]
    fn an_api_key_without_a_name_sends_nothing() {
        let unnamed = RequestDocument {
            auth: RequestAuth::ApiKey {
                name: " ".to_string(),
                value: "k".to_string(),
                place: KeyPlace::Header,
            },
            ..document("https://shop.test/")
        };

        let sent = post(&unnamed, &inherit(&[])).unwrap();

        let names: Vec<&str> = sent.headers.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            (names, sent.secrets.len()),
            (vec!["User-Agent", "Accept"], 0)
        );
    }

    /// Its tool alone knows the boundary.
    #[test]
    fn a_program_is_not_handed_a_multipart_form_s_type() {
        let with = |body: RequestBody| RequestDocument {
            body,
            ..document("https://shop.test/")
        };
        let written =
            |body: RequestBody| written_for_code(RequestKind::Http, &with(body), &inherit(&[]));

        assert!(written(RequestBody::Multipart { parts: Vec::new() }).is_empty());
        assert_eq!(
            written(RequestBody::Json {
                text: String::new()
            }),
            [("Content-Type".to_string(), "application/json".to_string())]
        );
    }

    /// The application names itself and takes anything, unless a row says otherwise; a
    /// `User-Agent` switched off, here or above, sends none.
    #[test]
    fn the_application_names_itself_unless_a_row_says_otherwise() {
        let plain = post(&document("https://shop.test/"), &inherit(&[])).unwrap();
        let mut own = document("https://shop.test/");
        own.headers = vec![
            row("User-Agent", "curl/8"),
            row("accept", "application/json"),
        ];
        let own = post(&own, &inherit(&[])).unwrap();
        let mut silenced = document("https://shop.test/");
        silenced.headers = vec![off("user-agent")];
        let silenced = post(&silenced, &inherit(&[])).unwrap();
        let silenced_above = post(
            &document("https://shop.test/"),
            &headers_above(vec![off("User-Agent")]),
        )
        .unwrap();

        assert_eq!(
            (value(&plain, "User-Agent"), value(&plain, "Accept")),
            (Some(USER_AGENT), Some("*/*"))
        );
        assert_eq!(
            (value(&own, "User-Agent"), value(&own, "Accept")),
            (Some("curl/8"), Some("application/json"))
        );
        assert_eq!(value(&silenced, "User-Agent"), None);
        assert_eq!(value(&silenced_above, "User-Agent"), None);
        assert!(is_default("user-agent", "DevNotes/0.1.0") && is_default("Accept", "*/*"));
        assert!(!is_default("User-Agent", "curl/8") && !is_default("Accept", "text/html"));
    }

    /// Off here, set above: the inherited one still leaves, as any other header would.
    #[test]
    fn a_user_agent_switched_off_never_removes_one_set_above() {
        let mut silenced = document("https://shop.test/");
        silenced.headers = vec![off("user-agent")];

        let sent = post(&silenced, &headers_above(vec![row("User-Agent", "team/1")])).unwrap();

        assert_eq!(value(&sent, "User-Agent"), Some("team/1"));
    }

    /// Named, with who wrote it — the request or the level above — rather than blamed on the URL.
    #[test]
    fn a_header_that_cannot_be_built_stops_the_request_by_its_name_and_who_wrote_it() {
        let mut own = document("https://shop.test/");
        own.headers = vec![row("X Bad", "1")];

        let mine = post(&own, &inherit(&[]));
        let theirs = post(
            &document("https://shop.test/"),
            &headers_above(vec![row("X-Id", "a\nb")]),
        );

        assert_eq!(
            mine,
            Err(SendError::Header {
                name: "X Bad".to_string(),
                fault: HeaderFault::Name,
                set_by: SetBy::Request
            })
        );
        assert_eq!(
            theirs,
            Err(SendError::Header {
                name: "X-Id".to_string(),
                fault: HeaderFault::Value,
                set_by: SetBy::Above(origin("Shop"))
            })
        );
    }

    /// Its type unless one is typed; a form encoded from the fields switched on and named; a
    /// text as typed.
    #[test]
    fn a_body_carries_its_type_unless_one_is_typed() {
        let with = |body: RequestBody| RequestDocument {
            body,
            ..document("https://shop.test/")
        };
        let json = post(
            &with(RequestBody::Json {
                text: "{\"a\":1}".to_string(),
            }),
            &inherit(&[]),
        )
        .unwrap();
        let form = post(
            &with(RequestBody::Form {
                fields: vec![row(" a b ", "x&y"), off("c"), row("", "z")],
            }),
            &inherit(&[]),
        )
        .unwrap();
        let mut typed = with(RequestBody::Text {
            text: "t".to_string(),
        });
        typed.headers = vec![row("content-type", "text/csv")];
        let typed = post(&typed, &inherit(&[])).unwrap();
        let none = post(&with(RequestBody::None), &inherit(&[])).unwrap();

        assert_eq!(
            (value(&json, "Content-Type"), &json.body),
            (
                Some("application/json"),
                &OutgoingBody::Bytes(b"{\"a\":1}".to_vec())
            )
        );
        assert_eq!(
            (value(&form, "Content-Type"), &form.body),
            (
                Some("application/x-www-form-urlencoded"),
                &OutgoingBody::Bytes(b"a+b=x%26y".to_vec())
            )
        );
        assert_eq!(value(&typed, "Content-Type"), Some("text/csv"));
        assert_eq!(
            (value(&none, "Content-Type"), &none.body),
            (None, &OutgoingBody::None)
        );
    }

    /// A file is read when it is sent: a part keeps its file's name, a missing one is named, one
    /// past the limit refused before it is read; a multipart type is left to the client, which
    /// alone knows its boundary.
    #[test]
    fn a_file_is_read_when_sent_and_one_missing_or_too_heavy_is_named() {
        let scratch = tempfile::tempdir().unwrap();
        let file = scratch.path().join("scan.pdf");
        std::fs::write(&file, b"%PDF").unwrap();
        let heavy = scratch.path().join("heavy.bin");
        std::fs::File::create(&heavy)
            .unwrap()
            .set_len(SENT_FILE_MEGABYTES * 1024 * 1024 + 1)
            .unwrap();
        let path = file.to_str().unwrap().to_string();
        let part = |key: &str, value: &str, file: bool, enabled: bool| FormPart {
            enabled,
            key: key.to_string(),
            value: value.to_string(),
            file,
            ..FormPart::default()
        };
        let with = |body: RequestBody| RequestDocument {
            body,
            ..document("https://shop.test/")
        };

        let multipart = post(
            &with(RequestBody::Multipart {
                parts: vec![
                    part(" title ", "Facture", false, true),
                    part("scan", &path, true, true),
                    part("off", "x", false, false),
                    part(" ", "x", false, true),
                ],
            }),
            &inherit(&[]),
        )
        .unwrap();
        let binary = post(
            &with(RequestBody::Binary { path: path.clone() }),
            &inherit(&[]),
        )
        .unwrap();
        let missing = scratch
            .path()
            .join("missing.bin")
            .to_str()
            .unwrap()
            .to_string();

        assert_eq!(
            multipart.body,
            OutgoingBody::Multipart(vec![
                ("title".to_string(), Part::Text("Facture".to_string())),
                (
                    "scan".to_string(),
                    Part::File {
                        name: "scan.pdf".to_string(),
                        bytes: b"%PDF".to_vec()
                    }
                )
            ])
        );
        assert_eq!(value(&multipart, "Content-Type"), None);
        assert_eq!(binary.body, OutgoingBody::Bytes(b"%PDF".to_vec()));
        assert_eq!(
            post(
                &with(RequestBody::Binary {
                    path: missing.clone()
                }),
                &inherit(&[])
            ),
            Err(SendError::FileUnreadable(missing))
        );
        let heavy = heavy.to_str().unwrap().to_string();
        assert_eq!(
            post(
                &with(RequestBody::Binary {
                    path: heavy.clone()
                }),
                &inherit(&[])
            ),
            Err(SendError::FileTooLarge(heavy))
        );
    }

    /// A JSON `POST` of the query, or its parts in the query of a `GET` with no body nor type,
    /// whatever the method held; variables that are no object are refused.
    #[test]
    fn a_graphql_request_is_a_json_post_or_a_get_with_its_parts_in_the_query() {
        let mut held = document("https://shop.test/graphql?v=2");
        held.graphql.query = "{ me }".to_string();
        held.graphql.variables = "{\"a\":1}".to_string();
        held.graphql.operation_name = Some("Me".to_string());

        let posted = compose(
            RequestKind::Graphql,
            HttpMethod::Delete,
            &held,
            &inherit(&[]),
        )
        .unwrap();
        held.graphql.as_get = true;
        let got = compose(
            RequestKind::Graphql,
            HttpMethod::Delete,
            &held,
            &inherit(&[]),
        )
        .unwrap();
        held.graphql.variables = "[1]".to_string();
        let refused = compose(
            RequestKind::Graphql,
            HttpMethod::Delete,
            &held,
            &inherit(&[]),
        );

        assert_eq!(
            (
                posted.method,
                value(&posted, "Content-Type"),
                posted.graphql
            ),
            (HttpMethod::Post, Some("application/json"), true)
        );
        assert_eq!(
            posted.body,
            OutgoingBody::Bytes(
                br#"{"query":"{ me }","variables":{"a":1},"operationName":"Me"}"#.to_vec()
            )
        );
        assert_eq!(
            (got.method, value(&got, "Content-Type"), &got.body),
            (HttpMethod::Get, None, &OutgoingBody::None)
        );
        assert_eq!(
            got.url.as_str(),
            "https://shop.test/graphql?v=2&query=%7B+me+%7D&variables=%7B%22a%22%3A1%7D&operationName=Me"
        );
        assert!(matches!(refused, Err(SendError::GraphqlVariables(_))));
    }

    #[test]
    fn a_graphql_get_names_no_operation_when_none_is_chosen() {
        let mut held = document("https://shop.test/graphql");
        held.graphql.as_get = true;
        held.graphql.query = "{me}".to_string();
        held.graphql.operation_name = Some(String::new());

        let sent = compose(RequestKind::Graphql, HttpMethod::Get, &held, &inherit(&[])).unwrap();

        assert_eq!(
            sent.url.as_str(),
            "https://shop.test/graphql?query=%7Bme%7D"
        );
    }

    /// Its own transport over what it inherits, and who set the delay and the redirects a send
    /// can fail on.
    #[test]
    fn a_request_knows_its_transport_and_who_set_its_limits() {
        let inherited = above(ContainerSettings {
            transport: TransportSettings {
                timeout_ms: Some(5_000),
                max_redirects: Some(3),
                ..TransportSettings::default()
            },
            ..ContainerSettings::default()
        });
        let mut own = document("https://shop.test/");
        own.transport.timeout_ms = Some(1_000);

        let sent = post(&own, &inherited).unwrap();

        assert_eq!(
            sent.timeout(),
            Limit {
                value: 1_000,
                set_by: SetBy::Request
            }
        );
        assert_eq!(
            sent.redirects(),
            Limit {
                value: 3,
                set_by: SetBy::Above(origin("Shop"))
            }
        );
        assert_eq!(
            (sent.jar.is_none(), sent.secret_values.is_empty()),
            (true, true)
        );
    }

    fn implied_names(
        kind: RequestKind,
        held: &RequestDocument,
        inherited: &Inherited,
    ) -> Vec<(String, String, ImpliedSource)> {
        implied(kind, held, inherited)
            .into_iter()
            .map(|header| (header.name, header.value, header.source))
            .collect()
    }

    /// What leaves without a row of its own, with who put it there — the body, a level above,
    /// the application, the URL — never a row of the request's own or its auth.
    #[test]
    fn what_leaves_without_a_row_is_listed_with_who_put_it_there() {
        let mut held = document("https://shop.test:8443/a");
        held.body = RequestBody::Json {
            text: "{}".to_string(),
        };
        held.headers = vec![row("X-Own", "1")];
        held.auth = RequestAuth::Bearer {
            token: "t".to_string(),
        };

        let listed = implied(
            RequestKind::Http,
            &held,
            &headers_above(vec![row("X-Tenant", "acme")]),
        );

        let shown: Vec<(&str, ImpliedSource)> = listed
            .iter()
            .map(|header| (header.name.as_str(), header.source))
            .collect();
        assert_eq!(
            shown,
            [
                ("Content-Type", ImpliedSource::Body),
                ("X-Tenant", ImpliedSource::Above),
                ("User-Agent", ImpliedSource::Default),
                ("Accept", ImpliedSource::Default),
                ("Host", ImpliedSource::Url)
            ]
        );
        assert_eq!(listed[1].from, Some(origin("Shop")));
        assert_eq!(listed[4].value, "shop.test:8443");
    }

    /// A `Host` from the URL only when it reads — not yet typed, a `{{name}}` for host, a row of
    /// its own — the port only when not its scheme's; a socket read on its own scheme, and
    /// neither it nor a GraphQL `GET` has a type.
    #[test]
    fn the_host_is_listed_only_from_a_url_that_reads() {
        let host = |kind: RequestKind, held: &RequestDocument| {
            implied_names(kind, held, &inherit(&[]))
                .into_iter()
                .find(|(name, ..)| name == "Host")
                .map(|(_, value, _)| value)
        };
        let mut typed = document("https://shop.test/");
        typed.headers = vec![row("host", "other.test")];
        let mut graphql_get = document("https://shop.test/");
        graphql_get.graphql.as_get = true;

        assert_eq!(
            host(RequestKind::Http, &document("https://shop.test:443/")),
            Some("shop.test".to_string())
        );
        assert_eq!(host(RequestKind::Http, &document("")), None);
        assert_eq!(
            host(RequestKind::Http, &document("https://{{base}}/a")),
            None
        );
        assert_eq!(host(RequestKind::Http, &typed), None);
        assert_eq!(
            host(RequestKind::Websocket, &document("wss://live.test:9000/")),
            Some("live.test:9000".to_string())
        );
        assert!(
            !implied_names(
                RequestKind::Websocket,
                &document("wss://live.test/"),
                &inherit(&[])
            )
            .iter()
            .any(|(name, ..)| name == "Content-Type")
        );
        assert!(
            !implied_names(RequestKind::Graphql, &graphql_get, &inherit(&[]))
                .iter()
                .any(|(name, ..)| name == "Content-Type")
        );
    }

    /// The request as it left, a secret variable's value written as its name; a body as text
    /// up to what is shown, as its size when it is no text, as its fields' names for a form.
    #[test]
    fn the_exchange_shows_what_left_with_its_secrets_as_their_names() {
        let mut outgoing = post(&document("https://shop.test/?t=t0k3n"), &inherit(&[])).unwrap();
        outgoing.headers = vec![("X-Token".to_string(), "t0k3n".to_string())];
        outgoing.secret_values = vec![("token".to_string(), "t0k3n".to_string())];
        outgoing.body =
            OutgoingBody::Bytes(format!("{}{}", "t0k3n ", "a".repeat(SHOWN_LIMIT)).into_bytes());

        let text = exchange(&outgoing);
        outgoing.body = OutgoingBody::Bytes(vec![0xff, 0xfe, 0x00]);
        let bytes = exchange(&outgoing);
        outgoing.body =
            OutgoingBody::Multipart(vec![("title".to_string(), Part::Text("x".to_string()))]);
        let form = exchange(&outgoing);

        assert_eq!(text.url, "https://shop.test/?t={{token}}");
        assert_eq!(text.headers[0].value, "{{token}}");
        let SentBody::Text { text: shown } = &text.body else {
            panic!("no text")
        };
        assert!(shown.starts_with("{{token}} ") && shown.chars().count() < SHOWN_LIMIT + 10);
        assert_eq!(bytes.body, SentBody::Bytes { size: 3 });
        assert_eq!(
            form.body,
            SentBody::Multipart {
                fields: vec!["title".to_string()]
            }
        );
    }

    #[derive(Debug)]
    struct Wrapped(
        &'static str,
        Option<Box<dyn std::error::Error + Send + Sync>>,
    );

    impl std::fmt::Display for Wrapped {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(self.0)
        }
    }

    impl std::error::Error for Wrapped {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1
                .as_deref()
                .map(|inner| inner as &(dyn std::error::Error + 'static))
        }
    }

    /// One reading of a chain, for a request and a socket alike: refused, timed out when a delay
    /// was waited, a name that does not resolve or a certificate, whatever wraps it — an
    /// `io::Error` holding its cause where `source` does not look; nothing known, nothing said.
    #[test]
    fn a_failure_is_read_off_the_chain_of_its_causes() {
        use std::io::{Error, ErrorKind};
        let limit = Limit {
            value: 5_000,
            set_by: SetBy::Request,
        };
        let wrap = |inner: Box<dyn std::error::Error + Send + Sync>| {
            Wrapped("error sending request", Some(inner))
        };
        let kind_of = |error: &(dyn std::error::Error + 'static), limit: Option<&Limit>| {
            cause_of(error, limit).map(|found| std::mem::discriminant(&found))
        };
        let refused = SendError::Refused(String::new());
        let timeout = SendError::Timeout(limit.clone());
        let unresolved = SendError::Unresolved(String::new());
        let tls = SendError::Tls(String::new());

        assert_eq!(
            kind_of(
                &wrap(Box::new(Error::from(ErrorKind::ConnectionRefused))),
                None
            ),
            Some(std::mem::discriminant(&refused))
        );
        assert_eq!(
            kind_of(&Error::from(ErrorKind::TimedOut), Some(&limit)),
            Some(std::mem::discriminant(&timeout))
        );
        assert_eq!(kind_of(&Error::from(ErrorKind::TimedOut), None), None);
        for wording in [
            "dns error: failed to lookup address",
            "failed to lookup address information",
            "No such host is known.",
        ] {
            assert_eq!(
                kind_of(&wrap(Box::new(Wrapped(wording, None))), None),
                Some(std::mem::discriminant(&unresolved)),
                "{wording}"
            );
        }
        assert_eq!(
            kind_of(
                &Error::other(Wrapped("invalid peer certificate: UnknownIssuer", None)),
                None
            ),
            Some(std::mem::discriminant(&tls))
        );
        assert_eq!(
            kind_of(
                &Error::other(rustls::Error::General("handshake".to_string())),
                None
            ),
            Some(std::mem::discriminant(&tls))
        );
        assert_eq!(kind_of(&Wrapped("something else", None), None), None);
        assert_eq!(
            innermost(&wrap(Box::new(Wrapped("the root", None)))),
            "the root"
        );
    }

    /// Windows words its errors in the system's language: the code names the failure.
    #[cfg(windows)]
    #[test]
    fn a_name_that_does_not_resolve_is_read_by_its_code_on_windows() {
        for code in [11001, 11002, 11003, 11004] {
            let error = std::io::Error::from_raw_os_error(code);
            assert!(
                matches!(cause_of(&error, None), Some(SendError::Unresolved(_))),
                "{code}"
            );
        }
        for code in [11000, 11005, 10054] {
            let error = std::io::Error::from_raw_os_error(code);
            assert_eq!(cause_of(&error, None), None, "{code}");
        }
    }

    /// A panic is no cancel: the history is still written. Private: a send has no input that
    /// makes it panic.
    #[test]
    fn a_send_that_fell_is_not_told_as_cancelled() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (fell, aborted) = runtime.block_on(async {
            let fell = tokio::spawn(async { panic!("a send fell") }).await;
            let waiting = tokio::spawn(std::future::pending::<()>());
            waiting.abort();
            (fell.unwrap_err(), waiting.await.unwrap_err())
        });

        assert_eq!(ended(&fell), SendError::Fell);
        assert_eq!(ended(&aborted), SendError::Cancelled);
    }

    fn hop(method: reqwest::Method, url: &str, headers: &[(&str, &str)]) -> Hop {
        Hop {
            method,
            url: Url::parse(url).unwrap(),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
                .collect(),
            body: OutgoingBody::Bytes(b"{}".to_vec()),
        }
    }

    fn location(to: &str) -> Vec<KeyValue> {
        vec![row("Location", to)]
    }

    fn names(hop: &Hop) -> Vec<&str> {
        hop.headers.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// The client's own rules, kept now that a hop is ours: a 301, 302 or 303 becomes a `GET`
    /// without its body, a 307 or 308 keeps both; a `Location` read against what answered; any
    /// other status, or no `Location`, or one off HTTP, is no redirect. Private: reached only
    /// over the network.
    #[test]
    fn a_redirect_is_followed_by_its_status_and_its_location() {
        let first = hop(
            reqwest::Method::POST,
            "https://shop.test/a/b",
            &[("Content-Type", "application/json"), ("X-Keep", "1")],
        );

        let moved = first.after(303, &location("../c?x=1")).unwrap();
        let kept = first.after(307, &location("https://shop.test/d")).unwrap();
        let head = hop(reqwest::Method::HEAD, "https://shop.test/", &[])
            .after(301, &location("/e"))
            .unwrap();

        assert_eq!(
            (moved.method.clone(), moved.url.as_str(), &moved.body),
            (
                reqwest::Method::GET,
                "https://shop.test/c?x=1",
                &OutgoingBody::None
            )
        );
        assert_eq!(names(&moved), ["X-Keep", "Referer"]);
        assert_eq!(
            (kept.method.clone(), &kept.body),
            (reqwest::Method::POST, &OutgoingBody::Bytes(b"{}".to_vec()))
        );
        assert!(names(&kept).contains(&"Content-Type"));
        assert_eq!(head.method, reqwest::Method::HEAD);
        for status in [301, 302, 303, 307, 308] {
            assert!(first.after(status, &location("/x")).is_some(), "{status}");
        }
        for (status, headers) in [
            (200, location("/x")),
            (304, location("/x")),
            (302, Vec::new()),
            (302, location("ftp://shop.test/x")),
        ] {
            assert!(first.after(status, &headers).is_none(), "{status}");
        }
    }

    /// Another host or port gets neither an auth nor a typed cookie; the page it comes from is
    /// said without its credentials or fragment, never from a secure page to a plain one.
    #[test]
    fn another_host_gets_no_secret_and_a_plain_page_no_referer_from_a_secure_one() {
        let first = hop(
            reqwest::Method::GET,
            "https://ada:pw@shop.test/a#top",
            &[
                ("Authorization", "Bearer t"),
                ("Cookie", "sid=1"),
                ("Proxy-Authorization", "x"),
                ("Referer", "old"),
                ("X-Keep", "1"),
            ],
        );

        let same = first.after(302, &location("/b")).unwrap();
        let other_host = first.after(302, &location("https://cdn.test/b")).unwrap();
        let other_port = first
            .after(302, &location("https://shop.test:8443/b"))
            .unwrap();
        let plain = first.after(302, &location("http://shop.test/b")).unwrap();

        assert_eq!(
            names(&same),
            [
                "Authorization",
                "Cookie",
                "Proxy-Authorization",
                "X-Keep",
                "Referer"
            ]
        );
        assert_eq!(same.headers.last().unwrap().1, "https://shop.test/a");
        assert_eq!(names(&other_host), ["X-Keep", "Referer"]);
        assert_eq!(names(&other_port), ["X-Keep", "Referer"]);
        assert_eq!(names(&plain), ["X-Keep"]);
    }

    /// The jar's line for the hop's own URL, unless a cookie is typed: what is typed wins.
    #[test]
    fn a_hop_carries_the_jar_s_line_for_its_url_unless_a_cookie_is_typed() {
        let jar = [crate::http::cookies::JarCookie {
            name: "sid".to_string(),
            value: "1".to_string(),
            domain: "shop.test".to_string(),
            host_only: true,
            path: "/".to_string(),
            expires: None,
            secure: false,
            http_only: false,
            same_site: None,
            created: None,
        }];

        assert_eq!(
            hop(reqwest::Method::GET, "https://shop.test/", &[])
                .cookie(Some(&jar))
                .as_deref(),
            Some("sid=1")
        );
        assert_eq!(
            hop(reqwest::Method::GET, "https://other.test/", &[]).cookie(Some(&jar)),
            None
        );
        assert_eq!(
            hop(
                reqwest::Method::GET,
                "https://shop.test/",
                &[("cookie", "typed=1")]
            )
            .cookie(Some(&jar)),
            None
        );
        assert_eq!(
            hop(reqwest::Method::GET, "https://shop.test/", &[]).cookie(None),
            None
        );
    }

    /// Text by its type, or failing one by its bytes reading as UTF-8. Private: an answer's body
    /// is read over the network.
    #[test]
    fn a_body_is_text_by_its_type_or_failing_one_by_its_bytes() {
        let utf8 = "é".as_bytes();
        let binary = [0xff, 0x00];
        for (kind, bytes, text) in [
            (Some("TEXT/csv; charset=latin1"), &binary[..], true),
            (Some("application/vnd.api+json"), &binary[..], true),
            (Some("application/xml"), &binary[..], true),
            (Some("application/x-www-form-urlencoded"), &binary[..], true),
            (Some("image/png"), utf8, false),
            (Some("application/pdf"), utf8, false),
            (Some("application/zip"), utf8, false),
            (Some("application/octet-stream"), utf8, false),
            (Some("application/x-custom"), utf8, true),
            (Some("application/x-custom"), &binary[..], false),
            (None, utf8, true),
            (None, &binary[..], false),
        ] {
            assert_eq!(is_text(kind, bytes), text, "{kind:?}");
        }
    }
}
