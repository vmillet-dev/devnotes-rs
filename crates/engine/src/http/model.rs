//! The HTTP collections as the interface sees them: a tree of collections, folders and
//! requests, a request's sealed document, and where an item can be moved to.

use super::environments::Variable;
use super::graphql::GraphqlDocument;
use super::transport::TransportSettings;
use super::websocket::WebsocketDocument;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::closed_enum::closed_enum;
use crate::error::ValidationError;

closed_enum! {
    pub enum HttpMethod {
        #[default]
        Get = "GET",
        Post = "POST",
        Put = "PUT",
        Patch = "PATCH",
        Delete = "DELETE",
        Head = "HEAD",
        Options = "OPTIONS",
    }
}

impl HttpMethod {
    /// `GET` and `HEAD` seldom carry a body: many servers ignore one, and some refuse it. A
    /// `DELETE` with one is in real use, and an `OPTIONS` may have one by its own definition.
    #[must_use]
    pub fn seldom_carries_a_body(self) -> bool {
        matches!(self, Self::Get | Self::Head)
    }

    /// What a protected environment lets leave without asking.
    #[must_use]
    pub fn changes_nothing(self) -> bool {
        matches!(self, Self::Get | Self::Head | Self::Options)
    }
}

closed_enum! {
    /// Chosen when the request is created, and its own for good: a request is not turned into
    /// a socket. The rail writes the method before its name, or `GQL` and `WS`.
    pub enum RequestKind {
        #[default]
        Http = "http",
        Graphql = "graphql",
        Websocket = "websocket",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpItemKind {
    Collection,
    Folder,
    Request,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpItem {
    pub kind: HttpItemKind,
    pub id: String,
}

/// What a collection or a folder hands its requests (#478, #484). Each field is
/// `#[serde(default)]`: one added later needs no migration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContainerSettings {
    /// `Inherit` on a collection is no auth at all: nothing is above it.
    pub auth: RequestAuth,
    pub headers: Vec<KeyValue>,
    pub transport: TransportSettings,
    /// Over the environment's and the globals', under a folder's and a request's own.
    pub variables: Vec<Variable>,
    /// Run around each request under it: before the request's own, and after it.
    pub scripts: RequestScripts,
    /// The order the runner last left: the runner's to write, never the settings dialog's.
    pub run_order: Vec<RunEntry>,
}

/// A request in a run's order, and whether it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunEntry {
    pub id: String,
    pub enabled: bool,
}

/// A value of a JSON answer written into the active environment — the globals with « Aucun » —
/// after each send: `body.access_token` into `accessToken`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Extraction {
    pub path: String,
    pub variable: String,
    pub secret: bool,
}

/// The JavaScript a request, a folder or a collection runs around a send; a blank one runs
/// nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestScripts {
    /// Before it leaves: it can change the request.
    pub before: String,
    /// Once it is answered: it reads the response.
    pub after: String,
    /// Its named tests, run after the scripts after the answer.
    pub tests: String,
}

/// What a request sends as its body. A file is a path, read by Rust when the request is sent:
/// its bytes never enter the library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RequestBody {
    #[default]
    None,
    Json {
        text: String,
    },
    Text {
        text: String,
    },
    /// `application/x-www-form-urlencoded`.
    Form {
        fields: Vec<KeyValue>,
    },
    /// `multipart/form-data`: a text field, or a file by its path.
    Multipart {
        parts: Vec<FormPart>,
    },
    Binary {
        path: String,
    },
}

impl RequestBody {
    /// The files the send reads: a binary body's, and every file part that leaves.
    #[must_use]
    pub fn files(&self) -> Vec<&str> {
        match self {
            Self::Binary { path } => vec![path.as_str()],
            Self::Multipart { parts } => parts
                .iter()
                .filter(|part| part.enabled && part.file && !part.key.trim().is_empty())
                .map(|part| part.value.as_str())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Whether anything leaves as the body: a kind chosen and left empty sends none.
    #[must_use]
    pub fn carries_something(&self) -> bool {
        match self {
            Self::None => false,
            Self::Json { text } | Self::Text { text } => !text.is_empty(),
            Self::Form { fields } => fields
                .iter()
                .any(|row| row.enabled && !row.key.trim().is_empty()),
            Self::Multipart { parts } => parts
                .iter()
                .any(|part| part.enabled && !part.key.trim().is_empty()),
            Self::Binary { path } => !path.trim().is_empty(),
        }
    }

    /// A body is sent as typed whatever the method — some APIs read one on a `GET` — and this
    /// is what the editor says it by.
    #[must_use]
    pub fn is_unusual_on(&self, method: HttpMethod) -> bool {
        method.seldom_carries_a_body() && self.carries_something()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FormPart {
    pub enabled: bool,
    pub key: String,
    /// The text sent, or the path of the file sent.
    pub value: String,
    pub file: bool,
    pub description: String,
}

impl Default for FormPart {
    fn default() -> Self {
        Self {
            enabled: true,
            key: String::new(),
            value: String::new(),
            file: false,
            description: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyPlace {
    #[default]
    Header,
    Query,
}

/// `Inherit` takes the auth of the nearest folder, then the collection, that sets one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RequestAuth {
    #[default]
    Inherit,
    None,
    Basic {
        username: String,
        password: String,
    },
    Bearer {
        token: String,
    },
    ApiKey {
        name: String,
        value: String,
        place: KeyPlace,
    },
}

/// A request's parts, sealed as one document. Each field is `#[serde(default)]`: one added
/// later needs no migration, and a document written by an older version still opens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RequestDocument {
    pub url: String,
    /// In step with the URL's query: an enabled row is in it, a disabled one is kept aside.
    pub params: Vec<KeyValue>,
    pub headers: Vec<KeyValue>,
    pub body: RequestBody,
    pub auth: RequestAuth,
    pub description: String,
    /// Read only for a GraphQL request, which sends it in place of the body.
    pub graphql: GraphqlDocument,
    /// Read only for a WebSocket.
    pub websocket: WebsocketDocument,
    /// Over what the folders and the collection set.
    pub transport: TransportSettings,
    /// The nearest level a `{{name}}` resolves from.
    pub variables: Vec<Variable>,
    pub scripts: RequestScripts,
    /// Values of the answer kept in variables after each send, after the scripts.
    pub extractions: Vec<Extraction>,
}

/// A row of a request's parameters or headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KeyValue {
    pub enabled: bool,
    pub key: String,
    pub value: String,
    pub description: String,
}

/// Enabled: a row is typed to be sent.
impl Default for KeyValue {
    fn default() -> Self {
        Self {
            enabled: true,
            key: String::new(),
            value: String::new(),
            description: String::new(),
        }
    }
}

/// What stops a header from being sent: the editor marks its row by it, a send names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderFault {
    Name,
    Value,
}

/// What an HTTP token holds beside letters and digits (RFC 9110, 5.6.2).
const TOKEN_MARKS: &[u8] = b"!#$%&'*+-.^_`|~";

/// What stops a header from being sent, if anything: its name is an HTTP token — no space, no
/// colon, no accent —, its value holds no line break nor any other control character. Nothing
/// checked a name, and one typed with its value in it failed every request under its folder.
#[must_use]
pub fn header_fault(name: &str, value: &str) -> Option<HeaderFault> {
    // A `{{variable}}` stands for a letter: what it resolves to is the send's to judge.
    let name = super::variables::as_letters(name.trim());
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || TOKEN_MARKS.contains(&byte))
    {
        return Some(HeaderFault::Name);
    }
    value
        .chars()
        .any(|character| character.is_control() && character != '\t')
        .then_some(HeaderFault::Value)
}

/// Each row's fault, by its rank. A row switched off or left without a name is not sent, and
/// not judged.
#[must_use]
pub fn header_faults(rows: &[KeyValue]) -> Vec<Option<HeaderFault>> {
    rows.iter()
        .map(|row| {
            (row.enabled && !row.key.trim().is_empty())
                .then(|| header_fault(&row.key, &row.value))
                .flatten()
        })
        .collect()
}

/// `Nom: valeur` lines as rows, what follows the first colon the value: a line copied from a
/// browser's network tab, or a header typed whole in the name's field. A line without a colon
/// is no header, and an HTTP/2 pseudo-header (`:authority`) is the client's to write.
#[must_use]
pub fn headers_from_text(text: &str) -> Vec<KeyValue> {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.trim().split_once(':')?;
            (!name.trim().is_empty()).then(|| KeyValue {
                key: name.trim().to_string(),
                value: value.trim().to_string(),
                ..KeyValue::default()
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpCollection {
    pub id: String,
    pub name: String,
    pub position: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpFolder {
    pub id: String,
    pub collection_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub position: u32,
}

/// A request as the tree lists it: no document, which is read by id when it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequestSummary {
    pub id: String,
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub name: String,
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub position: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub id: String,
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub name: String,
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub document: RequestDocument,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct HttpRequestDraft {
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub name: String,
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub document: RequestDocument,
}

/// What a request's first save creates on its way: the collection to put it in, a folder
/// under the place it names, or both — the folder then goes in the new collection.
#[derive(Debug, Clone, Default)]
pub struct NewPlace {
    pub collection: Option<String>,
    pub folder: Option<String>,
}

/// A field left out is untouched. ⚠️ No `kind`: it is chosen when a request is created, so
/// there is nothing here to refuse.
#[derive(Debug, Clone, Default)]
pub struct HttpRequestPatch {
    pub name: Option<String>,
    pub method: Option<HttpMethod>,
    pub document: Option<RequestDocument>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpNode {
    Folder {
        folder: HttpFolder,
        children: Vec<HttpNode>,
    },
    Request {
        request: HttpRequestSummary,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpCollectionNode {
    pub collection: HttpCollection,
    pub children: Vec<HttpNode>,
}

/// Built by Rust: the front draws it and never joins a request to its folder itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HttpTree {
    pub collections: Vec<HttpCollectionNode>,
}

/// What a deletion takes with it, said before it happens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HttpContents {
    pub folders: u32,
    pub requests: u32,
}

/// Under which parent, and at which rank among its folders and requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpPlace {
    pub collection_id: String,
    pub folder_id: Option<String>,
    pub index: u32,
}

/// The type a multipart file part is sent with, read off its name: what an attachment knows,
/// and the web's own files besides; `application/octet-stream` for the rest.
pub fn part_type(file_name: &str) -> String {
    let extension = file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let web = match extension.as_deref() {
        Some("html" | "htm") => "text/html",
        Some("xml") => "application/xml",
        Some("css") => "text/css",
        Some("js" | "mjs") => "text/javascript",
        Some("yaml" | "yml") => "application/yaml",
        Some("avif") => "image/avif",
        Some("ico") => "image/vnd.microsoft.icon",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("gz") => "application/gzip",
        Some("tar") => "application/x-tar",
        _ => return crate::attachments::model::mime_of(file_name),
    };
    web.to_string()
}

pub fn validated_name(raw: &str) -> Result<String, ValidationError> {
    crate::name::readable(raw, "collection, folder or request")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn part(key: &str, value: &str, file: bool, enabled: bool) -> FormPart {
        FormPart {
            enabled,
            key: key.to_string(),
            value: value.to_string(),
            file,
            ..FormPart::default()
        }
    }

    fn json(text: &str) -> RequestBody {
        RequestBody::Json {
            text: text.to_string(),
        }
    }

    /// Stored as written: a method or a kind reads back from its spelling.
    #[test]
    fn every_method_and_kind_reads_back_from_its_spelling() {
        for method in HttpMethod::ALL {
            assert_eq!(method.as_str().parse::<HttpMethod>(), Ok(method));
        }
        for kind in RequestKind::ALL {
            assert_eq!(kind.as_str().parse::<RequestKind>(), Ok(kind));
        }
    }

    /// `GET` and `HEAD` seldom carry a body; what changes nothing is what a protected
    /// environment lets leave without asking.
    #[test]
    fn each_method_says_whether_it_carries_a_body_and_changes_anything() {
        use HttpMethod::{Delete, Get, Head, Options, Patch, Post, Put};
        for (method, seldom_a_body, changes_nothing) in [
            (Get, true, true),
            (Head, true, true),
            (Options, false, true),
            (Post, false, false),
            (Put, false, false),
            (Patch, false, false),
            (Delete, false, false),
        ] {
            assert_eq!(method.seldom_carries_a_body(), seldom_a_body, "{method:?}");
            assert_eq!(method.changes_nothing(), changes_nothing, "{method:?}");
        }
    }

    /// The files a send reads: a binary body's, and each file part that leaves.
    #[test]
    fn a_body_names_the_files_the_send_reads() {
        let multipart = RequestBody::Multipart {
            parts: vec![
                part("avatar", "/a.png", true, true),
                part("off", "/off.png", true, false),
                part(" ", "/unnamed.png", true, true),
                part("name", "Ada", false, true),
            ],
        };
        let binary = RequestBody::Binary {
            path: "/dump.bin".to_string(),
        };

        assert_eq!(multipart.files(), ["/a.png"]);
        assert_eq!(binary.files(), ["/dump.bin"]);
        assert!(json("{}").files().is_empty());
    }

    /// A kind chosen and left empty sends none.
    #[test]
    fn a_body_carries_something_only_once_filled() {
        let named = || vec![row("q", "1")];
        let off = || {
            vec![KeyValue {
                enabled: false,
                ..row("q", "1")
            }]
        };
        for (body, carries) in [
            (RequestBody::None, false),
            (json(""), false),
            (json("{}"), true),
            (
                RequestBody::Text {
                    text: "t".to_string(),
                },
                true,
            ),
            (RequestBody::Form { fields: named() }, true),
            (RequestBody::Form { fields: off() }, false),
            (
                RequestBody::Form {
                    fields: vec![row(" ", "1")],
                },
                false,
            ),
            (
                RequestBody::Multipart {
                    parts: vec![part("a", "", false, true)],
                },
                true,
            ),
            (
                RequestBody::Multipart {
                    parts: vec![part("a", "", false, false)],
                },
                false,
            ),
            (
                RequestBody::Binary {
                    path: " ".to_string(),
                },
                false,
            ),
            (
                RequestBody::Binary {
                    path: "/f".to_string(),
                },
                true,
            ),
        ] {
            assert_eq!(body.carries_something(), carries, "{body:?}");
        }
    }

    /// Sent as typed whatever the method; the editor only says it.
    #[test]
    fn a_body_is_unusual_only_when_filled_on_a_get_or_a_head() {
        assert!(json("{}").is_unusual_on(HttpMethod::Get));
        assert!(json("{}").is_unusual_on(HttpMethod::Head));
        assert!(!json("{}").is_unusual_on(HttpMethod::Post));
        assert!(!json("").is_unusual_on(HttpMethod::Get));
    }

    /// A name is an HTTP token — no space, no colon, no accent —, a `{{name}}` standing for a
    /// letter; a value holds no line break nor control character but a tab.
    #[test]
    fn a_header_is_sent_only_with_a_token_for_a_name_and_a_value_without_a_break() {
        for (name, value, fault) in [
            ("X-Request-Id", "abc", None),
            ("  Accept  ", "a\tb", None),
            ("X-{{tenant}}-Id", "x", None),
            ("!#$%&'*+-.^_`|~", "x", None),
            ("", "x", Some(HeaderFault::Name)),
            ("X Id", "x", Some(HeaderFault::Name)),
            ("Accept: json", "", Some(HeaderFault::Name)),
            ("Clé", "x", Some(HeaderFault::Name)),
            ("{{user.name}}", "x", Some(HeaderFault::Name)),
            ("X-Id", "a\nb", Some(HeaderFault::Value)),
            ("X-Id", "a\u{7}b", Some(HeaderFault::Value)),
        ] {
            assert_eq!(header_fault(name, value), fault, "{name:?}: {value:?}");
        }
    }

    /// Key `X-Recette: 1` was accepted, then every request failed on it: the rule is what the
    /// client can build, refusing no more and letting through no more.
    #[test]
    fn the_rule_agrees_with_what_the_client_builds() {
        use reqwest::header::{HeaderName, HeaderValue};

        for name in [
            "X-Recette",
            "X Recette",
            "X:1",
            "Clé",
            "a(b)",
            "x_y",
            "a`b",
            "",
        ] {
            assert_eq!(
                header_fault(name, "").is_none(),
                HeaderName::from_bytes(name.as_bytes()).is_ok(),
                "{name}"
            );
        }
        for value in [
            "plain",
            "tab\there",
            "Équipe",
            "line\nbreak",
            "nul\u{0}",
            "del\u{7f}",
        ] {
            assert_eq!(
                header_fault("X-A", value).is_none(),
                HeaderValue::from_str(value).is_ok(),
                "{value:?}"
            );
        }
    }

    /// Every field defaults: one added later needs no migration, and a document written by an
    /// older version still opens.
    #[test]
    fn a_document_written_before_a_field_existed_still_opens() {
        let document: RequestDocument =
            serde_json::from_str(r#"{"url":"https://exemple.fr"}"#).unwrap();

        assert_eq!(document.url, "https://exemple.fr");
        assert_eq!(document.description, "");
        assert_eq!(
            serde_json::from_str::<RequestDocument>(r#"{"later":1}"#).unwrap(),
            RequestDocument::default()
        );
    }

    /// Not sent, not judged.
    #[test]
    fn a_header_switched_off_or_unnamed_is_not_judged() {
        let rows = [
            row("X Id", "x"),
            KeyValue {
                enabled: false,
                ..row("X Id", "x")
            },
            row(" ", "a\nb"),
        ];

        assert_eq!(header_faults(&rows), [Some(HeaderFault::Name), None, None]);
    }

    /// A line copied from a network tab: what follows the first colon is the value; a line
    /// without one is no header, and a pseudo-header is the client's to write.
    #[test]
    fn header_lines_become_rows_split_at_their_first_colon() {
        let rows = headers_from_text(
            "Accept: application/json\n  Referer : https://shop.test/a \nno colon\n:authority: shop.test\n",
        );

        assert_eq!(
            rows,
            [
                row("Accept", "application/json"),
                row("Referer", "https://shop.test/a"),
            ]
        );
    }

    /// The web's own files by their extension, whatever its case; what an attachment knows
    /// otherwise; a stream of bytes for the rest.
    #[test]
    fn a_file_part_is_typed_by_its_extension() {
        for (name, typed) in [
            ("index.HTML", "text/html"),
            ("page.htm", "text/html"),
            ("feed.xml", "application/xml"),
            ("site.css", "text/css"),
            ("app.mjs", "text/javascript"),
            ("app.js", "text/javascript"),
            ("ci.yml", "application/yaml"),
            ("ci.yaml", "application/yaml"),
            ("photo.avif", "image/avif"),
            ("favicon.ico", "image/vnd.microsoft.icon"),
            ("song.mp3", "audio/mpeg"),
            ("ring.wav", "audio/wav"),
            ("clip.mp4", "video/mp4"),
            ("clip.webm", "video/webm"),
            ("dump.gz", "application/gzip"),
            ("dump.tar", "application/x-tar"),
            ("photo.png", "image/png"),
            ("data.unknown", "application/octet-stream"),
            ("Makefile", "application/octet-stream"),
        ] {
            assert_eq!(part_type(name), typed, "{name}");
        }
    }

    #[test]
    fn a_collection_folder_or_request_is_named_readably() {
        assert_eq!(validated_name("  Orders ").unwrap(), "Orders");
        assert!(validated_name("   ").is_err());
    }
}
