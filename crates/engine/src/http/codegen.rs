//! A request written as code for another tool: one shape every target reads (`CodeRequest`),
//! built from what a send would write, and one module a target. The variables are resolved
//! here, a secret left as its `{{name}}` unless it is asked for in clear.

pub mod angular;
pub mod axios;
pub mod csharp;
pub mod curl;
pub mod dart;
pub mod fetch;
pub mod go;
pub mod guzzle;
pub mod httpie;
pub mod java;
pub mod javascript;
pub mod okhttp;
pub mod powershell;
pub mod python;
pub mod req;
pub mod reqwest;
pub mod ruby;
pub mod source;
pub mod swift;
pub mod undici;
pub mod wget;

use super::environments::VariableKind;
use super::graphql;
use super::model::{HttpMethod, KeyPlace, RequestAuth, RequestBody, RequestDocument, RequestKind};
use super::send;
use super::settings::Inherited;
use super::variables::{self, Resolver, VariableLayer};
use crate::closed_enum::closed_enum;
use crate::notes::language::Language;

closed_enum! {
    /// What the code is written for; the front lists them and names them.
    pub enum CodeTarget {
        #[default]
        Curl = "curl",
        Httpie = "httpie",
        Wget = "wget",
        Powershell = "powershell",
        Fetch = "fetch",
        Axios = "axios",
        Undici = "undici",
        Angular = "angular",
        Requests = "requests",
        Httpx = "httpx",
        Go = "go",
        Reqwest = "reqwest",
        Java = "java",
        Okhttp = "okhttp",
        Csharp = "csharp",
        Guzzle = "guzzle",
        Ruby = "ruby",
        Swift = "swift",
        Dart = "dart",
        Elixir = "elixir",
    }
}

impl CodeTarget {
    /// What a snippet of it is saved as.
    #[must_use]
    pub fn language(self) -> Language {
        match self {
            Self::Curl | Self::Httpie | Self::Wget => Language::Sh,
            Self::Powershell => Language::Ps1,
            Self::Fetch | Self::Axios | Self::Undici => Language::Js,
            Self::Angular => Language::Ts,
            Self::Requests | Self::Httpx => Language::Py,
            Self::Go => Language::Go,
            Self::Reqwest => Language::Rs,
            Self::Java => Language::Java,
            Self::Okhttp => Language::Kt,
            Self::Csharp => Language::Cs,
            Self::Guzzle => Language::Php,
            Self::Ruby => Language::Rb,
            Self::Swift => Language::Swift,
            Self::Dart => Language::Dart,
            Self::Elixir => Language::Ex,
        }
    }

    /// wget, Java's client and `URLSession` build no multipart body: the code leaves it out.
    #[must_use]
    pub fn sends_multipart(self) -> bool {
        !matches!(self, Self::Wget | Self::Java | Self::Swift)
    }
}

/// The dialog's four switches, each its own.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CodeOptions {
    /// Off, every `{{name}}` is written as typed.
    pub resolve_variables: bool,
    /// A secret written in clear: the front asks first, every time.
    pub include_secrets: bool,
    /// A command line's arguments one a line: a program is laid out whatever it says.
    pub multiline: bool,
    pub follow_redirects: bool,
}

/// What a target could not write, said by the front: wget, Java's client and `URLSession`
/// build no multipart body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeNotice {
    MultipartUnsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedCode {
    pub code: String,
    pub language: Language,
    /// The secrets left as their `{{name}}`, in the order the request names them.
    pub secrets: Vec<String>,
    /// The names nothing sets, written as typed.
    pub unresolved: Vec<String>,
    pub notice: Option<CodeNotice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodePart {
    pub name: String,
    /// The text, or the path of the file.
    pub value: String,
    pub file: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeBody {
    None,
    Text(String),
    Form(Vec<(String, String)>),
    Multipart(Vec<CodePart>),
    /// A file sent as the body, by its path.
    File(String),
}

/// The request as every target reads it: what a send would write, the application's own
/// headers left out — the program names itself — and a Basic auth apart, each target having
/// its own way to write one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub basic: Option<(String, String)>,
    pub body: CodeBody,
    pub follow_redirects: bool,
}

impl CodeRequest {
    /// The `Content-Type` the headers set, if any: a target that takes it apart reads it here.
    #[must_use]
    pub fn content_type(&self) -> Option<&str> {
        self.headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.as_str())
    }
}

/// `api.example.com/users` is written as `http://api.example.com/users`, as it is sent. A URL
/// starting on a variable left unresolved is written as typed: `{{base}}` holds its own scheme.
fn with_scheme(url: &str) -> String {
    let url = url.trim();
    if url.contains("://") || url.starts_with("{{") {
        url.to_string()
    } else {
        format!("http://{url}")
    }
}

fn append_query(url: &mut String, pairs: &[(&str, &str)]) {
    for (name, value) in pairs {
        url.push(if url.contains('?') { '&' } else { '?' });
        let encoded: String = url::form_urlencoded::Serializer::new(String::new())
            .append_pair(name, value)
            .finish();
        url.push_str(&encoded);
    }
}

/// What a send would write, as a target reads it.
#[must_use]
pub fn request_of(
    kind: RequestKind,
    method: HttpMethod,
    document: &RequestDocument,
    inherited: &Inherited,
    follow_redirects: bool,
) -> CodeRequest {
    let mut url = with_scheme(&document.url);
    let auth = send::auth_of(document, inherited);
    if let RequestAuth::ApiKey {
        name,
        value,
        place: KeyPlace::Query,
    } = auth
        && !name.trim().is_empty()
    {
        append_query(&mut url, &[(name.trim(), value)]);
    }
    let basic = match auth {
        RequestAuth::Basic { username, password } => Some((username.clone(), password.clone())),
        _ => None,
    };
    let (method, body) = match kind {
        RequestKind::Graphql if document.graphql.as_get => {
            let variables = graphql::variables(&document.graphql).ok().flatten();
            let mut pairs = vec![("query", document.graphql.query.as_str())];
            if let Some(variables) = variables {
                pairs.push(("variables", variables));
            }
            if let Some(name) = document
                .graphql
                .operation_name
                .as_deref()
                .filter(|name| !name.is_empty())
            {
                pairs.push(("operationName", name));
            }
            append_query(&mut url, &pairs);
            (HttpMethod::Get, CodeBody::None)
        }
        RequestKind::Graphql => {
            let variables = graphql::variables(&document.graphql).ok().flatten();
            (
                HttpMethod::Post,
                CodeBody::Text(graphql::body(&document.graphql, variables)),
            )
        }
        RequestKind::Http | RequestKind::Websocket => (method, body_of(&document.body)),
    };
    CodeRequest {
        method,
        url,
        headers: send::written_for_code(kind, document, inherited),
        basic,
        body,
        follow_redirects,
    }
}

fn body_of(body: &RequestBody) -> CodeBody {
    match body {
        RequestBody::None => CodeBody::None,
        RequestBody::Json { text } | RequestBody::Text { text } if text.is_empty() => {
            CodeBody::None
        }
        RequestBody::Json { text } | RequestBody::Text { text } => CodeBody::Text(text.clone()),
        RequestBody::Form { fields } => CodeBody::Form(
            fields
                .iter()
                .filter(|row| row.enabled && !row.key.trim().is_empty())
                .map(|row| (row.key.trim().to_string(), row.value.clone()))
                .collect(),
        ),
        RequestBody::Multipart { parts } => CodeBody::Multipart(
            parts
                .iter()
                .filter(|part| part.enabled && !part.key.trim().is_empty())
                .map(|part| CodePart {
                    name: part.key.trim().to_string(),
                    value: part.value.clone(),
                    file: part.file,
                })
                .collect(),
        ),
        RequestBody::Binary { path } if path.trim().is_empty() => CodeBody::None,
        RequestBody::Binary { path } => CodeBody::File(path.trim().to_string()),
    }
}

/// The layers a send resolves from, the secrets taken out unless they are asked for: a secret
/// left out is written as its `{{name}}`.
fn without_secrets(layers: &[VariableLayer]) -> Vec<VariableLayer> {
    layers
        .iter()
        .map(|layer| VariableLayer {
            variables: layer
                .variables
                .iter()
                .filter(|variable| variable.kind != VariableKind::Secret)
                .cloned()
                .collect(),
            ..layer.clone()
        })
        .collect()
}

/// The code of a request for `target`, from the layers its variables resolve from.
#[must_use]
pub fn generate(
    target: CodeTarget,
    options: CodeOptions,
    kind: RequestKind,
    method: HttpMethod,
    document: &RequestDocument,
    inherited: &Inherited,
    layers: &[VariableLayer],
) -> GeneratedCode {
    let everything = Resolver::new(layers);
    let mut secrets = Vec::new();
    let mut unresolved = Vec::new();
    for used in everything.used(&variables::texts(kind, document, inherited)) {
        match used.resolved {
            None => unresolved.push(used.name),
            Some(found) if found.kind == VariableKind::Secret && !options.include_secrets => {
                secrets.push(used.name);
            }
            Some(_) => {}
        }
    }
    let (document, inherited) = if options.resolve_variables {
        let resolver = if options.include_secrets {
            everything
        } else {
            Resolver::new(&without_secrets(layers))
        };
        variables::resolve(document, inherited, &resolver)
    } else {
        (document.clone(), inherited.clone())
    };
    let request = request_of(
        kind,
        method,
        &document,
        &inherited,
        options.follow_redirects,
    );
    let notice = (!target.sends_multipart() && matches!(request.body, CodeBody::Multipart(_)))
        .then_some(CodeNotice::MultipartUnsupported);
    let code = match target {
        CodeTarget::Curl => curl::write(&request, options.multiline),
        CodeTarget::Httpie => httpie::write(&request, options.multiline),
        CodeTarget::Wget => wget::write(&request, options.multiline),
        CodeTarget::Powershell => powershell::write(&request, options.multiline),
        CodeTarget::Fetch => fetch::write(&request),
        CodeTarget::Axios => axios::write(&request),
        CodeTarget::Undici => undici::write(&request),
        CodeTarget::Angular => angular::write(&request),
        CodeTarget::Requests => python::requests(&request),
        CodeTarget::Httpx => python::httpx(&request),
        CodeTarget::Go => go::write(&request),
        CodeTarget::Reqwest => reqwest::write(&request),
        CodeTarget::Java => java::write(&request),
        CodeTarget::Okhttp => okhttp::write(&request),
        CodeTarget::Csharp => csharp::write(&request),
        CodeTarget::Guzzle => guzzle::write(&request),
        CodeTarget::Ruby => ruby::write(&request),
        CodeTarget::Swift => swift::write(&request),
        CodeTarget::Dart => dart::write(&request),
        CodeTarget::Elixir => req::write(&request),
    };
    GeneratedCode {
        code,
        language: target.language(),
        secrets,
        unresolved,
        notice,
    }
}

/// `'…'` for a POSIX shell: a quote inside closes, escapes and reopens.
#[must_use]
pub fn shell_quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Arguments on one line, or one a line under the first, each but the last ending on `\`.
#[must_use]
pub fn shell_lines(first: &str, arguments: &[String], multiline: bool) -> String {
    if !multiline {
        let mut line = first.to_string();
        for argument in arguments {
            line.push(' ');
            line.push_str(argument);
        }
        return line;
    }
    let mut lines = vec![first.to_string()];
    lines.extend(arguments.iter().map(|argument| format!("  {argument}")));
    let last = lines.len() - 1;
    lines
        .iter()
        .enumerate()
        .map(|(at, line)| {
            if at == last {
                line.clone()
            } else {
                format!("{line} \\")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `a=1&b=x%20y`, as a form is sent.
#[must_use]
pub fn form_encoded(fields: &[(String, String)]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (name, value) in fields {
        serializer.append_pair(name, value);
    }
    serializer.finish()
}

#[cfg(test)]
pub(crate) mod golden {
    //! The cases every target is held to, and the files that hold what each writes. Run with
    //! `GOLDEN_WRITE=1` to write them again, then read the diff before keeping it.

    use super::{CodeBody, CodePart, CodeRequest};
    use crate::http::model::HttpMethod;

    pub(crate) fn cases() -> Vec<(&'static str, CodeRequest)> {
        let get = CodeRequest {
            method: HttpMethod::Get,
            url: "https://api.exemple.fr/customers/cus_42/invoices?page=1&limit=50".to_string(),
            headers: vec![
                ("Accept".to_string(), "application/json".to_string()),
                (
                    "Authorization".to_string(),
                    "Bearer {{accessToken}}".to_string(),
                ),
            ],
            basic: None,
            body: CodeBody::None,
            follow_redirects: false,
        };
        let json = CodeRequest {
            method: HttpMethod::Post,
            url: "https://api.exemple.fr/customers".to_string(),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            basic: None,
            body: CodeBody::Text("{\n  \"name\": \"O'Brien\",\n  \"plan\": \"pro\"\n}".to_string()),
            follow_redirects: true,
        };
        let form = CodeRequest {
            method: HttpMethod::Post,
            url: "https://auth.exemple.fr/token".to_string(),
            headers: vec![(
                "Content-Type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            )],
            basic: Some(("billing-web".to_string(), "{{clientSecret}}".to_string())),
            body: CodeBody::Form(vec![
                ("grant_type".to_string(), "client_credentials".to_string()),
                ("scope".to_string(), "invoices read".to_string()),
            ]),
            follow_redirects: false,
        };
        let multipart = CodeRequest {
            method: HttpMethod::Put,
            url: "https://api.exemple.fr/documents/7".to_string(),
            headers: Vec::new(),
            basic: None,
            body: CodeBody::Multipart(vec![
                CodePart {
                    name: "title".to_string(),
                    value: "Facture".to_string(),
                    file: false,
                },
                CodePart {
                    name: "scan".to_string(),
                    value: "C:/Users/ada/facture.pdf".to_string(),
                    file: true,
                },
            ]),
            follow_redirects: false,
        };
        let file = CodeRequest {
            method: HttpMethod::Post,
            url: "https://api.exemple.fr/upload".to_string(),
            headers: vec![(
                "Content-Type".to_string(),
                "application/octet-stream".to_string(),
            )],
            basic: None,
            body: CodeBody::File("/tmp/archive.zip".to_string()),
            follow_redirects: false,
        };
        vec![
            ("get", get),
            ("json", json),
            ("form", form),
            ("multipart", multipart),
            ("file", file),
        ]
    }

    /// The file under `golden/`, or written there when `GOLDEN_WRITE` is set.
    pub(crate) fn check(target: &str, case: &str, written: &str) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/http/codegen/golden")
            .join(format!("{target}-{case}.txt"));
        if std::env::var_os("GOLDEN_WRITE").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, written).unwrap();
            return;
        }
        let expected = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("no golden file {}", path.display()))
            .replace("\r\n", "\n");
        assert_eq!(written, expected, "{target}-{case}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::environments::Variable;
    use crate::http::model::{FormPart, KeyValue};
    use crate::http::settings::inherit;
    use crate::http::variables::VariableScope;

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

    fn part(key: &str, value: &str, file: bool, enabled: bool) -> FormPart {
        FormPart {
            enabled,
            key: key.to_string(),
            value: value.to_string(),
            file,
            ..FormPart::default()
        }
    }

    fn http(document: &RequestDocument) -> CodeRequest {
        request_of(
            RequestKind::Http,
            HttpMethod::Post,
            document,
            &inherit(&[]),
            false,
        )
    }

    fn layer(variables: Vec<Variable>) -> VariableLayer {
        VariableLayer {
            scope: VariableScope::Environment,
            from: "Prod".to_string(),
            variables,
        }
    }

    fn variable(name: &str, value: &str, kind: VariableKind) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            kind,
            ..Variable::default()
        }
    }

    /// What a snippet of each target is saved as; the three that build no multipart body say so.
    #[test]
    fn each_target_is_saved_in_its_language_and_says_what_it_cannot_send() {
        for target in CodeTarget::ALL {
            assert_eq!(target.as_str().parse::<CodeTarget>(), Ok(target));
            assert_eq!(
                target.sends_multipart(),
                !matches!(
                    target,
                    CodeTarget::Wget | CodeTarget::Java | CodeTarget::Swift
                ),
                "{target:?}"
            );
        }
        for (target, language) in [
            (CodeTarget::Curl, Language::Sh),
            (CodeTarget::Powershell, Language::Ps1),
            (CodeTarget::Undici, Language::Js),
            (CodeTarget::Angular, Language::Ts),
            (CodeTarget::Httpx, Language::Py),
            (CodeTarget::Reqwest, Language::Rs),
            (CodeTarget::Okhttp, Language::Kt),
            (CodeTarget::Csharp, Language::Cs),
            (CodeTarget::Guzzle, Language::Php),
            (CodeTarget::Elixir, Language::Ex),
        ] {
            assert_eq!(target.language(), language, "{target:?}");
        }
    }

    /// As it is sent: a URL without a scheme over plain HTTP, one starting on a variable as
    /// typed; an API key in the query added to it, encoded.
    #[test]
    fn the_url_is_written_as_it_is_sent() {
        let bare = RequestDocument {
            url: "  api.shop.test/a?x=1 ".to_string(),
            auth: RequestAuth::ApiKey {
                name: " api key ".to_string(),
                value: "k&1".to_string(),
                place: KeyPlace::Query,
            },
            ..RequestDocument::default()
        };
        let variable = RequestDocument {
            url: "{{base}}/a".to_string(),
            ..RequestDocument::default()
        };
        let unnamed_key = RequestDocument {
            url: "https://shop.test/".to_string(),
            auth: RequestAuth::ApiKey {
                name: " ".to_string(),
                value: "k".to_string(),
                place: KeyPlace::Query,
            },
            ..RequestDocument::default()
        };

        assert_eq!(http(&bare).url, "http://api.shop.test/a?x=1&api+key=k%261");
        assert_eq!(http(&variable).url, "{{base}}/a");
        assert_eq!(http(&unnamed_key).url, "https://shop.test/");
    }

    /// A Basic auth apart, each target writing it its own way, and not as a header; the
    /// application's own headers left out — the program names itself.
    #[test]
    fn a_basic_auth_is_handed_apart_and_the_application_s_headers_left_out() {
        let document = RequestDocument {
            url: "https://shop.test/".to_string(),
            headers: vec![row("X-Trace", "1")],
            auth: RequestAuth::Basic {
                username: "ada".to_string(),
                password: "pw".to_string(),
            },
            ..RequestDocument::default()
        };

        let request = http(&document);

        assert_eq!(request.basic, Some(("ada".to_string(), "pw".to_string())));
        assert_eq!(request.headers, [("X-Trace".to_string(), "1".to_string())]);
        assert!(!request.follow_redirects);
    }

    /// What leaves as the body: a text, the fields and parts switched on and named, a file by
    /// its path; an empty one none.
    #[test]
    fn the_body_is_what_a_send_would_write() {
        for (body, expected) in [
            (RequestBody::None, CodeBody::None),
            (
                RequestBody::Json {
                    text: String::new(),
                },
                CodeBody::None,
            ),
            (
                RequestBody::Text {
                    text: "t".to_string(),
                },
                CodeBody::Text("t".to_string()),
            ),
            (
                RequestBody::Form {
                    fields: vec![row(" a ", "1"), off("b"), row(" ", "x")],
                },
                CodeBody::Form(vec![("a".to_string(), "1".to_string())]),
            ),
            (
                RequestBody::Multipart {
                    parts: vec![
                        part(" f ", "/a.png", true, true),
                        part("off", "x", false, false),
                        part(" ", "x", false, true),
                    ],
                },
                CodeBody::Multipart(vec![CodePart {
                    name: "f".to_string(),
                    value: "/a.png".to_string(),
                    file: true,
                }]),
            ),
            (
                RequestBody::Binary {
                    path: "  ".to_string(),
                },
                CodeBody::None,
            ),
            (
                RequestBody::Binary {
                    path: " /dump.bin ".to_string(),
                },
                CodeBody::File("/dump.bin".to_string()),
            ),
        ] {
            let document = RequestDocument {
                body,
                ..RequestDocument::default()
            };

            assert_eq!(http(&document).body, expected);
        }
    }

    /// A GraphQL request is a `POST` of its JSON body, or a `GET` carrying its parts in the
    /// query, whatever method the document holds.
    #[test]
    fn a_graphql_request_is_written_as_it_is_sent() {
        let mut document = RequestDocument {
            url: "https://shop.test/graphql".to_string(),
            ..RequestDocument::default()
        };
        document.graphql.query = "{ me }".to_string();
        document.graphql.variables = "{\"a\":1}".to_string();
        document.graphql.operation_name = Some("Me".to_string());

        let posted = request_of(
            RequestKind::Graphql,
            HttpMethod::Delete,
            &document,
            &inherit(&[]),
            true,
        );
        document.graphql.as_get = true;
        let got = request_of(
            RequestKind::Graphql,
            HttpMethod::Delete,
            &document,
            &inherit(&[]),
            true,
        );
        document.graphql.operation_name = Some(String::new());
        document.graphql.variables = "[not an object]".to_string();
        let bare = request_of(
            RequestKind::Graphql,
            HttpMethod::Delete,
            &document,
            &inherit(&[]),
            true,
        );

        assert_eq!(posted.method, HttpMethod::Post);
        assert_eq!(
            posted.body,
            CodeBody::Text(
                r#"{"query":"{ me }","variables":{"a":1},"operationName":"Me"}"#.to_string()
            )
        );
        assert!(posted.follow_redirects);
        assert_eq!((got.method, &got.body), (HttpMethod::Get, &CodeBody::None));
        assert_eq!(
            got.url,
            "https://shop.test/graphql?query=%7B+me+%7D&variables=%7B%22a%22%3A1%7D&operationName=Me"
        );
        assert_eq!(bare.url, "https://shop.test/graphql?query=%7B+me+%7D");
    }

    /// The type the headers set, case aside.
    #[test]
    fn the_content_type_is_read_from_the_headers() {
        let request = CodeRequest {
            headers: vec![("content-TYPE".to_string(), "text/csv".to_string())],
            ..http(&RequestDocument::default())
        };

        assert_eq!(request.content_type(), Some("text/csv"));
        assert_eq!(http(&RequestDocument::default()).content_type(), None);
    }

    fn document_using(names: &str) -> RequestDocument {
        RequestDocument {
            url: format!("https://shop.test/{names}"),
            ..RequestDocument::default()
        }
    }

    /// A secret stays its `{{name}}` and is named, unless asked for in clear; a name nothing
    /// sets is written as typed and named; off, nothing is resolved.
    #[test]
    fn variables_are_resolved_secrets_aside_unless_asked_for() {
        let layers = [layer(vec![
            variable("host", "h", VariableKind::Text),
            variable("token", "t0k3n", VariableKind::Secret),
        ])];
        let document = document_using("{{host}}/{{token}}/{{nowhere}}");
        let resolve = CodeOptions {
            resolve_variables: true,
            ..CodeOptions::default()
        };
        let in_clear = CodeOptions {
            include_secrets: true,
            ..resolve
        };
        let generate_with = |options| {
            generate(
                CodeTarget::Curl,
                options,
                RequestKind::Http,
                HttpMethod::Get,
                &document,
                &inherit(&[]),
                &layers,
            )
        };

        let masked = generate_with(resolve);
        let clear = generate_with(in_clear);
        let typed = generate_with(CodeOptions::default());

        assert!(
            masked
                .code
                .contains("https://shop.test/h/{{token}}/{{nowhere}}"),
            "{}",
            masked.code
        );
        assert_eq!(
            (masked.secrets, masked.unresolved),
            (vec!["token".to_string()], vec!["nowhere".to_string()])
        );
        assert!(
            clear.code.contains("https://shop.test/h/t0k3n/{{nowhere}}"),
            "{}",
            clear.code
        );
        assert!(clear.secrets.is_empty());
        assert!(
            typed
                .code
                .contains("https://shop.test/{{host}}/{{token}}/{{nowhere}}"),
            "{}",
            typed.code
        );
        assert_eq!(masked.language, Language::Sh);
    }

    /// Wget, Java's client and `URLSession` build no multipart body: the interface says it.
    #[test]
    fn a_target_that_cannot_send_a_multipart_body_says_so() {
        let document = RequestDocument {
            body: RequestBody::Multipart {
                parts: vec![part("a", "1", false, true)],
            },
            ..document_using("")
        };
        let notice = |target| {
            generate(
                target,
                CodeOptions::default(),
                RequestKind::Http,
                HttpMethod::Post,
                &document,
                &inherit(&[]),
                &[],
            )
            .notice
        };

        for target in CodeTarget::ALL {
            let expected = (!target.sends_multipart()).then_some(CodeNotice::MultipartUnsupported);

            assert_eq!(notice(target), expected, "{target:?}");
        }
        let text = generate(
            CodeTarget::Wget,
            CodeOptions::default(),
            RequestKind::Http,
            HttpMethod::Get,
            &document_using(""),
            &inherit(&[]),
            &[],
        );
        assert_eq!(text.notice, None);
    }

    /// Every target writes something for the same request, each in its own language.
    #[test]
    fn every_target_writes_the_request() {
        let document = document_using("orders");

        for target in CodeTarget::ALL {
            let code = generate(
                target,
                CodeOptions::default(),
                RequestKind::Http,
                HttpMethod::Get,
                &document,
                &inherit(&[]),
                &[],
            );

            assert!(
                code.code.contains("shop.test/orders"),
                "{target:?}: {}",
                code.code
            );
            assert_eq!(code.language, target.language());
        }
    }

    /// A quote inside closes, escapes and reopens.
    #[test]
    fn a_shell_argument_is_quoted_whatever_it_holds() {
        assert_eq!(shell_quoted("O'Brien $HOME"), r"'O'\''Brien $HOME'");
        assert_eq!(shell_quoted(""), "''");
    }

    /// On one line, or one argument a line under the first, each but the last ending on `\`.
    #[test]
    fn arguments_are_written_on_one_line_or_one_a_line() {
        let arguments = ["-X POST".to_string(), "'https://shop.test/'".to_string()];

        assert_eq!(
            shell_lines("curl", &arguments, false),
            "curl -X POST 'https://shop.test/'"
        );
        assert_eq!(
            shell_lines("curl", &arguments, true),
            "curl \\\n  -X POST \\\n  'https://shop.test/'"
        );
        assert_eq!(shell_lines("curl", &[], true), "curl");
    }

    #[test]
    fn a_form_is_encoded_as_it_is_sent() {
        let fields = [
            ("a b".to_string(), "x&y=z".to_string()),
            ("c".to_string(), String::new()),
        ];

        assert_eq!(form_encoded(&fields), "a+b=x%26y%3Dz&c=");
    }
}
