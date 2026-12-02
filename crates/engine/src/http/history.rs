//! What was sent, kept sealed: the request as it left with its secrets masked, and what came
//! back, its body up to `BODY_KEPT`. Listed by local day, kept `RETENTION_DAYS` and
//! `KEPT_AT_MOST` entries.

pub mod store;

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use serde_json::value::RawValue;
use url::Url;

use super::graphql::{GraphqlDocument, GraphqlError, GraphqlResult};
use super::model::{HttpMethod, HttpRequest, KeyValue, RequestBody, RequestDocument, RequestKind};
use super::query::{self, QuerySide};
use super::response::{Cookie, pretty_json};
use super::send::{self, Exchange, Redirect, SentBody, SentResponse};
use super::settings::InheritedHeader;
use super::variables;
use crate::error::ErrorCode;
use crate::notes::view::offset_from_minutes;

pub const RETENTION_DAYS: i64 = 30;
pub const KEPT_AT_MOST: i64 = 500;
pub const BODY_KEPT: usize = 256 * 1024;
const MASK: &str = "••••••••";

/// What a list shows, sealed apart from the record so a list opens no body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySummary {
    pub name: String,
    pub url: String,
    pub millis: Option<u32>,
    pub size: Option<u32>,
    pub failure: Option<ErrorCode>,
    /// What the failure's sentence states: the delay that ran out, and who set it.
    #[serde(default)]
    pub failure_params: BTreeMap<String, String>,
    /// What was sent, for a send reopened as a draft to be of the same kind.
    #[serde(default)]
    pub kind: RequestKind,
    /// ⚠️ Here and not in a column of their own: no query filters or sorts on them, and in
    /// the clear they told a reader of the raw file « a DELETE answered 401 at 14:02 ».
    #[serde(default)]
    pub method: HttpMethod,
    #[serde(default)]
    pub status: Option<u16>,
    /// The environment it was sent with, as it was named then.
    #[serde(default)]
    pub environment: Option<SentEnvironment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SentEnvironment {
    pub name: String,
    pub colour: crate::folders::model::FolderColour,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub exchange: Exchange,
    pub response: Option<SentResponse>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryItem {
    pub id: String,
    pub sent_at: DateTime<Utc>,
    pub method: HttpMethod,
    pub status: Option<u16>,
    pub request_id: Option<String>,
    pub summary: HistorySummary,
    /// The URL in two parts for a list (`url_parts`): the host, which a narrow row cuts, and
    /// what follows it, which it keeps.
    pub url_head: String,
    pub url_tail: String,
}

/// A URL as a list reads it. Fourteen sends to one host looked alike, cut at their end: what
/// repeats is the host, what tells them apart is the path and the query. No scheme: the whole
/// URL is one hover away. A text that is no URL is all tail.
pub fn url_parts(url: &str) -> (String, String) {
    let Some((_, rest)) = url.split_once("://") else {
        return (String::new(), url.to_string());
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    // Its credentials are nothing a list has to show.
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    (host.to_string(), tail.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryDay {
    /// `2026-10-07`, the local day.
    pub day: String,
    pub items: Vec<HistoryItem>,
}

/// Read to be shown; and handed back as it was read to undo its deletion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub item: HistoryItem,
    pub record: HistoryRecord,
}

/// What a send leaves to be recorded.
#[derive(Debug, Clone)]
pub struct Sent {
    pub kind: RequestKind,
    pub name: String,
    pub request_id: Option<String>,
    pub exchange: Exchange,
    /// The API key's name, as `Outgoing::secrets` holds it.
    pub secrets: Vec<String>,
    /// The secret variables in force, by name and value: kept as their names, never in clear.
    pub secret_values: Vec<(String, String)>,
    pub environment: Option<SentEnvironment>,
    /// A failure as its code and the values its sentence states.
    pub outcome: Result<SentResponse, (ErrorCode, BTreeMap<String, String>)>,
}

fn is_secret(name: &str, secrets: &[String]) -> bool {
    let name = name.trim().to_ascii_lowercase();
    matches!(
        name.as_str(),
        "authorization" | "proxy-authorization" | "cookie"
    ) || secrets.contains(&name)
}

/// `Bearer abc` keeps its scheme: what kind of auth left is worth knowing, the token is not.
fn masked_value(name: &str, value: &str) -> String {
    match value.split_once(' ') {
        Some((scheme, _)) if name.eq_ignore_ascii_case("authorization") => {
            format!("{scheme} {MASK}")
        }
        _ => MASK.to_string(),
    }
}

/// `https://user:secret@host` keeps who it was sent as, not the secret.
fn without_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    match authority
        .rsplit_once('@')
        .and_then(|(who, host)| Some((who.split_once(':')?.0, host)))
    {
        Some((user, host)) => format!("{scheme}://{user}:{MASK}@{host}{tail}"),
        None => url.to_string(),
    }
}

/// The password of the URL's user and the query's secret values replaced as they are written,
/// the rest of the URL untouched.
fn masked_url(url: &str, secrets: &[String]) -> String {
    let url = without_password(url);
    let Some((head, rest)) = url.split_once('?') else {
        return url;
    };
    let (query, fragment) = rest
        .split_once('#')
        .map_or((rest, None), |(query, fragment)| (query, Some(fragment)));
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if secrets.contains(&key.to_ascii_lowercase()) => {
                format!("{key}={MASK}")
            }
            _ => pair.to_string(),
        })
        .collect();
    let mut masked = format!("{head}?{}", pairs.join("&"));
    if let Some(fragment) = fragment {
        masked.push('#');
        masked.push_str(fragment);
    }
    masked
}

pub fn mask(exchange: &Exchange, secrets: &[String]) -> Exchange {
    Exchange {
        method: exchange.method,
        url: masked_url(&exchange.url, secrets),
        headers: exchange
            .headers
            .iter()
            .map(|header| KeyValue {
                value: if is_secret(&header.key, secrets) {
                    masked_value(&header.key, &header.value)
                } else {
                    header.value.clone()
                },
                ..header.clone()
            })
            .collect(),
        body: exchange.body.clone(),
    }
}

/// `session=abc; Path=/; HttpOnly` keeps its name and what it is set for.
fn masked_set_cookie(value: &str) -> String {
    let (pair, attributes) = value
        .split_once(';')
        .map_or((value, None), |(pair, rest)| (pair, Some(rest)));
    let name = pair.split_once('=').map_or(pair, |(name, _)| name);
    match attributes {
        Some(rest) => format!("{name}={MASK};{rest}"),
        None => format!("{name}={MASK}"),
    }
}

fn masked_cookie(cookie: &Cookie, secrets: &[String]) -> Cookie {
    Cookie {
        value: MASK.to_string(),
        from: cookie.from.as_deref().map(|url| masked_url(url, secrets)),
        ..cookie.clone()
    }
}

/// The answer as the history keeps it. ⚠️ What an answer sets is what the next request sends:
/// a `Set-Cookie` kept whole would be the `Cookie` the request side masks. And every URL it
/// names is the request's own again — where it came from, each hop of its redirects — with the
/// key its query carried.
fn masked_answer(response: &SentResponse, secrets: &[String]) -> SentResponse {
    SentResponse {
        url: masked_url(&response.url, secrets),
        headers: response
            .headers
            .iter()
            .map(|header| KeyValue {
                value: if header.key.eq_ignore_ascii_case("set-cookie") {
                    masked_set_cookie(&header.value)
                } else if header.key.eq_ignore_ascii_case("location") {
                    masked_url(&header.value, secrets)
                } else {
                    header.value.clone()
                },
                ..header.clone()
            })
            .collect(),
        cookies: response
            .cookies
            .iter()
            .map(|cookie| masked_cookie(cookie, secrets))
            .collect(),
        redirects: response
            .redirects
            .iter()
            .map(|hop| Redirect {
                url: masked_url(&hop.url, secrets),
                from: masked_url(&hop.from, secrets),
                cookies: hop
                    .cookies
                    .iter()
                    .map(|cookie| masked_cookie(cookie, secrets))
                    .collect(),
                ..hop.clone()
            })
            .collect(),
        ..response.clone()
    }
}

fn cut(text: &str) -> (String, bool) {
    if text.len() <= BODY_KEPT {
        return (text.to_string(), false);
    }
    let mut end = BODY_KEPT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

/// What the request sent as a secret, as it was written: the token of its auth, a cookie's value,
/// an API key in a header or the query. An answer may say it back, as an echo service does.
#[must_use]
pub fn sent_secrets(exchange: &Exchange, secrets: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for header in &exchange.headers {
        if !is_secret(&header.key, secrets) {
            continue;
        }
        let name = header.key.trim().to_ascii_lowercase();
        if name == "cookie" {
            found.extend(header.value.split(';').filter_map(|pair| {
                pair.split_once('=')
                    .map(|(_, value)| value.trim().to_string())
            }));
        } else {
            if let Some((_, token)) = header.value.split_once(' ') {
                found.push(token.trim().to_string());
            }
            found.push(header.value.trim().to_string());
        }
    }
    if let Some((_, query)) = exchange.url.split_once('?') {
        let query = query.split_once('#').map_or(query, |(query, _)| query);
        found.extend(query.split('&').filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            secrets
                .contains(&key.to_ascii_lowercase())
                .then(|| value.to_string())
        }));
    }
    // A secret variable is already written as its `{{name}}`, which stays readable.
    found.retain(|value| value.chars().count() >= variables::HIDDEN_FROM && !value.contains("{{"));
    found.sort_by_key(|value| std::cmp::Reverse(value.len()));
    found.dedup();
    found
}

/// Each value the request sent as a secret, masked wherever the text says it back.
#[must_use]
pub fn masked_echo(text: &str, sent: &[String]) -> String {
    sent.iter().fold(text.to_string(), |text, value| {
        text.replace(value.as_str(), MASK)
    })
}

/// A secret variable's value, wherever the answer repeats it — a server echoing a token in its
/// body, a URL that carried it —, written as its `{{name}}`.
fn hidden_answer(response: &SentResponse, secrets: &[(String, String)]) -> SentResponse {
    if secrets.is_empty() {
        return response.clone();
    }
    rewritten(response, |text| variables::hide(text, secrets))
}

/// What the answer says back of the auth, cookies and API key sent, masked.
fn echo_masked(response: &SentResponse, sent: &[String]) -> SentResponse {
    if sent.is_empty() {
        return response.clone();
    }
    rewritten(response, |text| masked_echo(text, sent))
}

/// Every text of the answer, rewritten: its URL, headers, body, redirects and GraphQL reading.
fn rewritten(response: &SentResponse, hide: impl Fn(&str) -> String) -> SentResponse {
    SentResponse {
        url: hide(&response.url),
        headers: response
            .headers
            .iter()
            .map(|header| KeyValue {
                value: hide(&header.value),
                ..header.clone()
            })
            .collect(),
        body: hide(&response.body),
        pretty: response.pretty.as_deref().map(&hide),
        redirects: response
            .redirects
            .iter()
            .map(|hop| Redirect {
                url: hide(&hop.url),
                from: hide(&hop.from),
                ..hop.clone()
            })
            .collect(),
        graphql: response.graphql.as_ref().map(|graphql| GraphqlResult {
            data: graphql.data.as_deref().map(&hide),
            errors: graphql
                .errors
                .iter()
                .map(|error| GraphqlError {
                    message: hide(&error.message),
                    ..error.clone()
                })
                .collect(),
        }),
        ..response.clone()
    }
}

/// The request with a secret variable's value written as its name: `send::exchange` already
/// does so, and what is sealed does not count on it.
fn hidden_exchange(exchange: &Exchange, secrets: &[(String, String)]) -> Exchange {
    let hide = |text: &str| variables::hide(text, secrets);
    Exchange {
        url: hide(&exchange.url),
        headers: exchange
            .headers
            .iter()
            .map(|header| KeyValue {
                value: hide(&header.value),
                ..header.clone()
            })
            .collect(),
        body: match &exchange.body {
            SentBody::Text { text } => SentBody::Text { text: hide(text) },
            other => other.clone(),
        },
        ..exchange.clone()
    }
}

/// A request as the console shows it: each secret in force written as its name, an auth or a
/// cookie header masked.
#[must_use]
pub fn shown(exchange: &Exchange, secrets: &[(String, String)]) -> Exchange {
    mask(&hidden_exchange(exchange, secrets), &[])
}

/// What is sealed: the request masked, its body and the answer's cut to `BODY_KEPT`.
pub fn record_of(sent: &Sent) -> (HistorySummary, HistoryRecord) {
    let mut exchange = mask(
        &hidden_exchange(&sent.exchange, &sent.secret_values),
        &sent.secrets,
    );
    if let SentBody::Text { text } = &exchange.body {
        exchange.body = SentBody::Text { text: cut(text).0 };
    }
    let echoed = sent_secrets(&sent.exchange, &sent.secrets);
    let response = sent.outcome.as_ref().ok().map(|response| {
        let response = &echo_masked(&hidden_answer(response, &sent.secret_values), &echoed);
        let (body, shortened) = cut(&response.body);
        SentResponse {
            pretty: if shortened {
                None
            } else {
                response.pretty.clone()
            },
            cut: response.cut || shortened,
            body,
            exchange: exchange.clone(),
            ..masked_answer(response, &sent.secrets)
        }
    });
    let summary = HistorySummary {
        kind: sent.kind,
        method: sent.exchange.method,
        status: response.as_ref().map(|response| response.status),
        name: sent.name.clone(),
        url: exchange.url.clone(),
        millis: response.as_ref().map(|response| response.millis),
        size: response.as_ref().map(|response| response.size),
        environment: sent.environment.clone(),
        failure: sent.outcome.as_ref().err().map(|(code, _)| *code),
        failure_params: sent
            .outcome
            .as_ref()
            .err()
            .map(|(_, params)| params.clone())
            .unwrap_or_default(),
    };
    (summary, HistoryRecord { exchange, response })
}

/// An entry sent again: what it was called, and the request it rebuilds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryDraft {
    pub name: String,
    /// The kind of what was sent: a draft is created of it, as any request is of its own.
    pub kind: RequestKind,
    pub method: HttpMethod,
    pub document: RequestDocument,
}

/// A recorded URL without what it holds masked: the query pairs, and its user's password —
/// the user stays, the secret is typed again.
fn draft_url(url: &str) -> String {
    let url = url.replacen(&format!(":{MASK}@"), "@", 1);
    match url.split_once('?') {
        Some((head, query)) => {
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| {
                    !pair
                        .split_once('=')
                        .is_some_and(|(_, value)| value.starts_with(MASK))
                })
                .collect();
            if kept.is_empty() {
                head.to_string()
            } else {
                format!("{head}?{}", kept.join("&"))
            }
        }
        None => url,
    }
}

/// The request as it left, minus what was masked — a secret is typed again, never replayed as
/// dots — and minus what is written again by itself: the `Content-Type` the body implies, and
/// the application's own headers, which would otherwise name this version for ever.
pub fn draft_of(entry: &HistoryEntry) -> HistoryDraft {
    let exchange = &entry.record.exchange;
    let url = draft_url(&exchange.url);
    let typed = exchange
        .headers
        .iter()
        .find(|header| header.key.eq_ignore_ascii_case("content-type"))
        .map(|header| header.value.to_ascii_lowercase());
    let headers = exchange
        .headers
        .iter()
        .filter(|header| {
            !header.value.contains(MASK)
                && !header.key.eq_ignore_ascii_case("content-type")
                && !send::is_default(&header.key, &header.value)
        })
        .map(|header| KeyValue {
            enabled: true,
            ..header.clone()
        })
        .collect();
    let body = match &exchange.body {
        SentBody::Text { text } if typed.as_deref().is_some_and(|kind| kind.contains("json")) => {
            RequestBody::Json { text: text.clone() }
        }
        SentBody::Text { text } => RequestBody::Text { text: text.clone() },
        SentBody::None | SentBody::Bytes { .. } | SentBody::Multipart { .. } => RequestBody::None,
    };
    let params = query::sync(&url, &[], QuerySide::Url).params;
    let mut draft = HistoryDraft {
        name: entry.item.summary.name.clone(),
        kind: RequestKind::Http,
        method: exchange.method,
        document: RequestDocument {
            url,
            params,
            headers,
            body,
            ..RequestDocument::default()
        },
    };
    // A GraphQL send back in its two boxes, when it still reads as one.
    if entry.item.summary.kind == RequestKind::Graphql
        && let Some((graphql, url)) = graphql_of(exchange)
    {
        draft.kind = RequestKind::Graphql;
        draft.document.url = draft_url(&url);
        draft.document.params = query::sync(&draft.document.url, &[], QuerySide::Url).params;
        draft.document.body = RequestBody::None;
        draft.document.graphql = graphql;
    }
    draft
}

#[derive(Deserialize)]
struct Posted<'a> {
    query: String,
    #[serde(borrow, default)]
    variables: Option<&'a RawValue>,
    #[serde(rename = "operationName", default)]
    operation_name: Option<String>,
}

/// A GraphQL send read back into its parts, and the URL without what it carried of them: the
/// JSON body of a `POST`, or the query pairs of a `GET`. `None` when it does not read as one.
fn graphql_of(exchange: &Exchange) -> Option<(GraphqlDocument, String)> {
    let laid_out = |raw: &str| pretty_json(raw).unwrap_or_else(|| raw.to_string());
    if let SentBody::Text { text } = &exchange.body {
        let posted: Posted<'_> = serde_json::from_str(text).ok()?;
        return Some((
            GraphqlDocument {
                query: posted.query,
                variables: posted
                    .variables
                    .filter(|raw| raw.get() != "null")
                    .map(|raw| laid_out(raw.get()))
                    .unwrap_or_default(),
                operation_name: posted.operation_name,
                as_get: false,
            },
            exchange.url.clone(),
        ));
    }
    let mut url = Url::parse(&exchange.url).ok()?;
    let mut document = GraphqlDocument {
        as_get: true,
        ..GraphqlDocument::default()
    };
    let mut kept: Vec<(String, String)> = Vec::new();
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "query" => document.query = value.into_owned(),
            "variables" => document.variables = laid_out(&value),
            "operationName" => document.operation_name = Some(value.into_owned()),
            _ => kept.push((key.into_owned(), value.into_owned())),
        }
    }
    if document.query.is_empty() {
        return None;
    }
    if kept.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(kept);
    }
    Some((document, url.to_string()))
}

/// A send put back onto the request it came from, as changes to save or not: what was sent —
/// method, URL, parameters, headers, body — over what the request holds, which keeps its auth,
/// its settings and every secret.
///
/// ⚠️ A header the record holds masked takes the request's **own** row of that name back, when
/// it has one: never the dots as a value. Set by the auth or handed down, it has no row here,
/// and what set it is still there. A header its folder or collection hands down today, with
/// the value that was sent, is no change of the request's either.
pub fn onto(
    entry: &HistoryEntry,
    current: &HttpRequest,
    above: &[InheritedHeader],
) -> HistoryDraft {
    let sent = draft_of(entry);
    let exchange = &entry.record.exchange;
    let mut document = current.document.clone();
    let own = |name: &str| {
        current
            .document
            .headers
            .iter()
            .find(|row| row.key.trim().eq_ignore_ascii_case(name))
    };
    let handed_down = |header: &KeyValue| {
        above.iter().any(|known| {
            known.header.key.trim().eq_ignore_ascii_case(&header.key)
                && known.header.value == header.value
        })
    };
    document.headers = exchange
        .headers
        .iter()
        .filter_map(|header| {
            if header.value.contains(MASK) {
                return own(&header.key).cloned();
            }
            sent.document
                .headers
                .iter()
                .find(|kept| kept.key == header.key && !handed_down(kept))
                // Its description is the request's, which the record never held.
                .map(|kept| KeyValue {
                    description: own(&kept.key)
                        .map(|row| row.description.clone())
                        .unwrap_or_default(),
                    ..kept.clone()
                })
        })
        .collect();

    let mut method = current.method;
    match current.kind {
        RequestKind::Graphql => {
            if let Some((graphql, url)) = graphql_of(exchange) {
                document.graphql = graphql;
                document.url = draft_url(&url);
                document.params = query::sync(&document.url, &[], QuerySide::Url).params;
            }
        }
        RequestKind::Http | RequestKind::Websocket => {
            method = exchange.method;
            document.url = sent.document.url;
            document.params = sent.document.params;
            // A file or a multipart was not kept: the request's own stays.
            if matches!(exchange.body, SentBody::Text { .. } | SentBody::None) {
                document.body = sent.document.body;
            }
        }
    }
    HistoryDraft {
        name: current.name.clone(),
        kind: current.kind,
        method,
        document,
    }
}

/// Retention holds even when the history is never opened. Never fatal.
pub fn sweep_at_startup(db: &crate::db::Db) {
    let purged = crate::db::lock(db)
        .and_then(|mut connection| store::purge_expired(&mut connection, Utc::now()));
    if let Err(error) = purged {
        log::warn!("Expired HTTP history not purged: {error}");
    }
}

/// Newest first, a group a local day.
pub fn by_day(items: Vec<HistoryItem>, tz_offset_minutes: i32) -> Vec<HistoryDay> {
    let offset = offset_from_minutes(tz_offset_minutes);
    let mut days: Vec<HistoryDay> = Vec::new();
    for item in items {
        let day = item
            .sent_at
            .with_timezone(&offset)
            .format("%Y-%m-%d")
            .to_string();
        match days.last_mut() {
            Some(last) if last.day == day => last.items.push(item),
            _ => days.push(HistoryDay {
                day,
                items: vec![item],
            }),
        }
    }
    days
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::RequestAuth;
    use crate::http::scripts::model::ScriptsAnswer;
    use crate::notes::language::Language;

    fn header(key: &str, value: &str) -> KeyValue {
        KeyValue {
            key: key.to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    fn text(body: &str) -> SentBody {
        SentBody::Text {
            text: body.to_string(),
        }
    }

    fn exchange(url: &str, headers: Vec<KeyValue>, body: SentBody) -> Exchange {
        Exchange {
            method: HttpMethod::Post,
            url: url.to_string(),
            headers,
            body,
        }
    }

    fn response(body: &str) -> SentResponse {
        SentResponse {
            status: 200,
            reason: "OK".to_string(),
            millis: 12,
            size: 34,
            url: "https://shop.test/".to_string(),
            headers: Vec::new(),
            body: body.to_string(),
            binary: false,
            cut: false,
            incomplete: false,
            redirects: Vec::new(),
            language: Language::Txt,
            pretty: None,
            cookies: Vec::new(),
            exchange: exchange("https://shop.test/", Vec::new(), SentBody::None),
            graphql: None,
            scripts: ScriptsAnswer::default(),
        }
    }

    fn sent(
        exchange: Exchange,
        outcome: Result<SentResponse, (ErrorCode, BTreeMap<String, String>)>,
    ) -> Sent {
        Sent {
            kind: RequestKind::Http,
            name: "Login".to_string(),
            request_id: None,
            exchange,
            secrets: Vec::new(),
            secret_values: Vec::new(),
            environment: None,
            outcome,
        }
    }

    fn entry(kind: RequestKind, exchange: Exchange) -> HistoryEntry {
        let summary = HistorySummary {
            name: "Login".to_string(),
            url: exchange.url.clone(),
            millis: None,
            size: None,
            failure: None,
            failure_params: BTreeMap::new(),
            kind,
            method: exchange.method,
            status: None,
            environment: None,
        };
        HistoryEntry {
            item: HistoryItem {
                id: "h-1".to_string(),
                sent_at: crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap(),
                method: exchange.method,
                status: None,
                request_id: None,
                summary,
                url_head: String::new(),
                url_tail: String::new(),
            },
            record: HistoryRecord {
                exchange,
                response: None,
            },
        }
    }

    fn value_of<'a>(headers: &'a [KeyValue], key: &str) -> &'a str {
        &headers
            .iter()
            .find(|header| header.key == key)
            .unwrap()
            .value
    }

    /// What repeats is the host, what tells sends apart follows it; its credentials are not
    /// shown, and a text that is no URL is all tail.
    #[test]
    fn a_url_is_listed_as_its_host_and_what_follows() {
        for (url, parts) in [
            (
                "https://shop.test/orders?page=2",
                ("shop.test", "/orders?page=2"),
            ),
            (
                "https://ada:pw@shop.test:8443#top",
                ("shop.test:8443", "#top"),
            ),
            ("https://shop.test", ("shop.test", "")),
            ("{{base}}/orders", ("", "{{base}}/orders")),
        ] {
            let (head, tail) = url_parts(url);

            assert_eq!((head.as_str(), tail.as_str()), parts, "{url}");
        }
    }

    /// An auth keeps its scheme, a cookie and the proxy's auth go whole, an API key's header too;
    /// the URL keeps its user but not the password, and a key in its query is masked as written.
    #[test]
    fn a_request_is_kept_without_its_credentials() {
        let leaving = exchange(
            "https://ada:s3cret@shop.test/a?api_key=k3y&page=2#top",
            vec![
                header("Authorization", "Bearer t0k3n"),
                header("authorization", "opaque"),
                header("Proxy-Authorization", "Basic abc"),
                header("Cookie", "sid=abc"),
                header("X-Api-Key", "k3y"),
                header("Accept", "application/json"),
            ],
            text("{}"),
        );

        let kept = mask(&leaving, &["x-api-key".to_string(), "api_key".to_string()]);

        assert_eq!(
            kept.url,
            format!("https://ada:{MASK}@shop.test/a?api_key={MASK}&page=2#top")
        );
        let values: Vec<&str> = kept
            .headers
            .iter()
            .map(|header| header.value.as_str())
            .collect();
        assert_eq!(
            values,
            [
                format!("Bearer {MASK}").as_str(),
                MASK,
                MASK,
                MASK,
                MASK,
                "application/json"
            ]
        );
        assert_eq!(kept.body, text("{}"));
        assert_eq!(
            mask(
                &exchange("https://shop.test/a", Vec::new(), SentBody::None),
                &[]
            )
            .url,
            "https://shop.test/a"
        );
    }

    /// What the console shows: each secret in force as its name, an auth or a cookie masked,
    /// an API key's header left, the console knowing no key list.
    #[test]
    fn a_request_is_shown_with_its_secrets_as_their_names() {
        let leaving = exchange(
            "https://shop.test/?t=t0k3n",
            vec![
                header("X-Token", "t0k3n"),
                header("Authorization", "Bearer t0k3n"),
            ],
            text("{\"token\":\"t0k3n\"}"),
        );

        let shown = shown(&leaving, &[("token".to_string(), "t0k3n".to_string())]);

        assert_eq!(shown.url, "https://shop.test/?t={{token}}");
        assert_eq!(value_of(&shown.headers, "X-Token"), "{{token}}");
        assert_eq!(
            value_of(&shown.headers, "Authorization"),
            format!("Bearer {MASK}")
        );
        assert_eq!(shown.body, text("{\"token\":\"{{token}}\"}"));
    }

    /// What the request sent as a secret, as written, the longest first and once: an auth's
    /// token and its whole value, each cookie's value, an API key in a header or the query; a
    /// value too short, or already written as its name, is no secret to look for.
    #[test]
    fn the_secrets_a_request_sent_are_gathered_to_be_masked_in_the_answer() {
        let leaving = exchange(
            "https://shop.test/?api_key=k3y-in-url&x=1#api_key=frag",
            vec![
                header("Authorization", "Bearer t0k3n"),
                header("Cookie", "sid=s1d-value; tiny=ab"),
                header("X-Api-Key", "k3y-in-header"),
                header("X-Other", "not secret"),
                header("Proxy-Authorization", "{{proxy}}"),
            ],
            SentBody::None,
        );

        let found = sent_secrets(&leaving, &["x-api-key".to_string(), "api_key".to_string()]);

        assert_eq!(
            found,
            [
                "k3y-in-header",
                "Bearer t0k3n",
                "k3y-in-url",
                "s1d-value",
                "t0k3n"
            ]
        );
        assert_eq!(
            masked_echo("echo t0k3n and s1d-value", &found),
            format!("echo {MASK} and {MASK}")
        );
    }

    /// ⚠️ What an answer sets is what the next request sends: a `Set-Cookie` keeps its name and
    /// what it is set for, a cookie read from it its name; every URL the answer names is the
    /// request's own again, a key in its query masked.
    #[test]
    fn an_answer_is_kept_without_the_cookies_it_sets_or_the_keys_its_urls_carry() {
        let mut answer = response("ok");
        answer.url = "https://shop.test/done?api_key=k3y".to_string();
        answer.headers = vec![
            header("Set-Cookie", "sid=abc; Path=/; HttpOnly"),
            header("set-cookie", "bare=1"),
            header("Location", "https://shop.test/next?api_key=k3y"),
            header("Server", "test"),
        ];
        let set = Cookie {
            name: "sid".to_string(),
            value: "abc".to_string(),
            from: Some("https://shop.test/login?api_key=k3y".to_string()),
            ..Cookie::default()
        };
        answer.cookies = vec![set.clone()];
        answer.redirects = vec![Redirect {
            status: 302,
            url: "https://shop.test/done?api_key=k3y".to_string(),
            from: "https://shop.test/login?api_key=k3y".to_string(),
            cookies: vec![set],
        }];
        let mut leaving = sent(
            exchange("https://shop.test/login", Vec::new(), SentBody::None),
            Ok(answer),
        );
        leaving.secrets = vec!["api_key".to_string()];

        let (_, record) = record_of(&leaving);

        let kept = record.response.unwrap();
        let masked = format!("api_key={MASK}");
        assert!(kept.url.ends_with(&masked));
        assert_eq!(
            value_of(&kept.headers, "Set-Cookie"),
            format!("sid={MASK}; Path=/; HttpOnly")
        );
        assert_eq!(
            value_of(&kept.headers, "set-cookie"),
            format!("bare={MASK}")
        );
        assert!(value_of(&kept.headers, "Location").ends_with(&masked));
        assert_eq!(value_of(&kept.headers, "Server"), "test");
        assert_eq!(
            (
                kept.cookies[0].name.as_str(),
                kept.cookies[0].value.as_str()
            ),
            ("sid", MASK)
        );
        assert!(kept.cookies[0].from.as_deref().unwrap().ends_with(&masked));
        let hop = &kept.redirects[0];
        assert!(hop.url.ends_with(&masked) && hop.from.ends_with(&masked));
        assert_eq!(hop.cookies[0].value, MASK);
    }

    /// A secret variable's value as its name, wherever the answer repeats it; what the request
    /// sent as a secret masked wherever the answer says it back — an echo service does.
    #[test]
    fn an_answer_repeating_a_secret_is_kept_without_it() {
        let mut answer = response("{\"token\":\"t0k3n\",\"auth\":\"Bearer abc-123\"}");
        answer.pretty = Some("t0k3n abc-123".to_string());
        answer.headers = vec![header("X-Echo", "abc-123")];
        answer.url = "https://shop.test/?t=t0k3n".to_string();
        answer.redirects = vec![Redirect {
            status: 301,
            url: "https://shop.test/abc-123".to_string(),
            from: "https://shop.test/t0k3n".to_string(),
            cookies: Vec::new(),
        }];
        answer.graphql = Some(GraphqlResult {
            data: Some("{\"me\":\"abc-123\"}".to_string()),
            errors: vec![GraphqlError {
                message: "bad token t0k3n".to_string(),
                path: None,
                location: None,
            }],
        });
        let mut leaving = sent(
            exchange(
                "https://shop.test/",
                vec![header("Authorization", "Bearer abc-123")],
                SentBody::None,
            ),
            Ok(answer),
        );
        leaving.secret_values = vec![("token".to_string(), "t0k3n".to_string())];

        let (_, record) = record_of(&leaving);

        let kept = record.response.unwrap();
        assert_eq!(
            kept.body,
            format!("{{\"token\":\"{{{{token}}}}\",\"auth\":\"{MASK}\"}}")
        );
        assert_eq!(
            kept.pretty.as_deref(),
            Some(format!("{{{{token}}}} {MASK}").as_str())
        );
        assert_eq!(value_of(&kept.headers, "X-Echo"), MASK);
        assert_eq!(kept.url, "https://shop.test/?t={{token}}");
        assert_eq!(
            (
                kept.redirects[0].url.as_str(),
                kept.redirects[0].from.as_str()
            ),
            (
                format!("https://shop.test/{MASK}").as_str(),
                "https://shop.test/{{token}}"
            )
        );
        let graphql = kept.graphql.unwrap();
        assert_eq!(
            graphql.data.as_deref(),
            Some(format!("{{\"me\":\"{MASK}\"}}").as_str())
        );
        assert_eq!(graphql.errors[0].message, "bad token {{token}}");
    }

    /// What is sealed: the request masked, a secret variable as its name, both bodies cut at
    /// `BODY_KEPT` on a character's edge, a body cut no longer laid out; the answer's timeline
    /// is the masked request.
    #[test]
    fn a_send_is_recorded_masked_and_cut() {
        let long = format!("{}é", "a".repeat(BODY_KEPT - 1));
        let mut answer = response(&long);
        answer.pretty = Some("laid out".to_string());
        let mut leaving = sent(
            exchange(
                "https://shop.test/?q=t0k3n",
                vec![header("Authorization", "Bearer t0k3n")],
                text(&long),
            ),
            Ok(answer),
        );
        leaving.secret_values = vec![("token".to_string(), "t0k3n".to_string())];

        let (summary, record) = record_of(&leaving);

        assert_eq!(record.exchange.url, "https://shop.test/?q={{token}}");
        assert_eq!(
            value_of(&record.exchange.headers, "Authorization"),
            format!("Bearer {MASK}")
        );
        assert_eq!(record.exchange.body, text(&"a".repeat(BODY_KEPT - 1)));
        let kept = record.response.unwrap();
        assert_eq!(kept.body.len(), BODY_KEPT - 1);
        assert!(kept.cut);
        assert_eq!(kept.pretty, None);
        assert_eq!(kept.exchange, record.exchange);
        assert_eq!(summary.url, "https://shop.test/?q={{token}}");
    }

    /// What a list shows: what was sent, how it went, with what environment; a failure as its
    /// code and what its sentence states, and no answer.
    #[test]
    fn a_send_s_summary_says_how_it_went() {
        let environment = SentEnvironment {
            name: "Prod".to_string(),
            colour: crate::folders::model::FolderColour::Red,
        };
        let mut answered = sent(
            exchange("https://shop.test/", Vec::new(), SentBody::None),
            Ok(response("ok")),
        );
        answered.kind = RequestKind::Graphql;
        answered.environment = Some(environment.clone());
        let params = BTreeMap::from([("delay".to_string(), "30 s".to_string())]);
        let failed = sent(
            exchange("https://shop.test/", Vec::new(), SentBody::None),
            Err((ErrorCode::HttpTimeout, params.clone())),
        );

        let (summary, _) = record_of(&answered);
        let (failure, record) = record_of(&failed);

        assert_eq!(
            summary,
            HistorySummary {
                name: "Login".to_string(),
                url: "https://shop.test/".to_string(),
                millis: Some(12),
                size: Some(34),
                failure: None,
                failure_params: BTreeMap::new(),
                kind: RequestKind::Graphql,
                method: HttpMethod::Post,
                status: Some(200),
                environment: Some(environment),
            }
        );
        assert_eq!(
            (failure.failure, failure.failure_params, failure.status),
            (Some(ErrorCode::HttpTimeout), params, None)
        );
        assert_eq!(record.response, None);
    }

    /// Its method and its status were columns the migration dropped, and nothing moved them
    /// under the key: it opens all the same, as a `GET` with no status.
    #[test]
    fn a_summary_sealed_before_its_method_and_status_were_still_opens() {
        let summary: HistorySummary = serde_json::from_str(
            r#"{"name":"Ping","url":"https://api.exemple.fr","millis":12,"size":2,"failure":null}"#,
        )
        .unwrap();

        assert_eq!(summary.method, HttpMethod::Get);
        assert_eq!(summary.status, None);
        assert_eq!(summary.name, "Ping");
    }

    /// The limit, asserted rather than left to be discovered: the mask knows the secrets a
    /// request declares — its auth, its cookies, its key — not one typed by hand in a parameter
    /// or a body. Those are kept, sealed like the rest of the record.
    #[test]
    fn a_secret_typed_by_hand_in_a_parameter_or_a_body_is_kept_as_it_was_sent() {
        let by_hand = exchange(
            "https://api.exemple.fr/x?token=typed-by-hand",
            Vec::new(),
            text(r#"{"password":"in-the-body"}"#),
        );

        let (summary, record) = record_of(&sent(by_hand, Ok(response(""))));

        assert_eq!(summary.url, "https://api.exemple.fr/x?token=typed-by-hand");
        assert_eq!(record.exchange.body, text(r#"{"password":"in-the-body"}"#));
    }

    /// A secret is typed again, never replayed as dots: a masked header or query pair goes, the
    /// URL's user stays without its password; what is written again by itself goes too — the
    /// `Content-Type` the body implies, the application's own headers.
    #[test]
    fn a_send_reopened_is_a_draft_without_what_was_masked() {
        let recorded = exchange(
            &format!("https://ada:{MASK}@shop.test/a?api_key={MASK}&page=2"),
            vec![
                header("Authorization", &format!("Bearer {MASK}")),
                header("Content-Type", "application/json; charset=utf-8"),
                header("User-Agent", "DevNotes/1.3.0"),
                header("Accept", "*/*"),
                header("X-Trace", "1"),
            ],
            text("{\"a\":1}"),
        );

        let draft = draft_of(&entry(RequestKind::Http, recorded));

        assert_eq!(
            (draft.name.as_str(), draft.kind, draft.method),
            ("Login", RequestKind::Http, HttpMethod::Post)
        );
        assert_eq!(draft.document.url, "https://ada@shop.test/a?page=2");
        let params: Vec<(&str, &str)> = draft
            .document
            .params
            .iter()
            .map(|row| (row.key.as_str(), row.value.as_str()))
            .collect();
        assert_eq!(params, [("page", "2")]);
        assert_eq!(draft.document.headers, [header("X-Trace", "1")]);
        assert_eq!(
            draft.document.body,
            RequestBody::Json {
                text: "{\"a\":1}".to_string()
            }
        );
    }

    /// A text without a JSON type is text; a file or a multipart was not kept; a query of
    /// masked pairs alone leaves no `?`.
    #[test]
    fn a_draft_s_body_is_what_could_be_kept() {
        let body = |sent: SentBody, headers: Vec<KeyValue>| {
            draft_of(&entry(
                RequestKind::Http,
                exchange(&format!("https://shop.test/?k={MASK}"), headers, sent),
            ))
            .document
        };

        let plain = body(text("hello"), vec![header("Content-Type", "text/plain")]);

        assert_eq!(
            plain.body,
            RequestBody::Text {
                text: "hello".to_string()
            }
        );
        assert_eq!(plain.url, "https://shop.test/");
        assert_eq!(
            body(text("{}"), Vec::new()).body,
            RequestBody::Text {
                text: "{}".to_string()
            }
        );
        assert_eq!(
            body(SentBody::Bytes { size: 3 }, Vec::new()).body,
            RequestBody::None
        );
        assert_eq!(
            body(
                SentBody::Multipart {
                    fields: vec!["a".to_string()]
                },
                Vec::new()
            )
            .body,
            RequestBody::None
        );
    }

    /// Back in its two boxes: a `POST`'s JSON body, its variables laid out; a `GET`'s query
    /// pairs, leaving the URL the others. One that no longer reads as GraphQL stays HTTP.
    #[test]
    fn a_graphql_send_reopens_as_graphql() {
        let posted = exchange(
            "https://shop.test/graphql",
            Vec::new(),
            text(r#"{"query":"{ me { id } }","variables":{"id":7},"operationName":"Me"}"#),
        );
        let got = Exchange {
            method: HttpMethod::Get,
            ..exchange(
                "https://shop.test/graphql?query=%7B+me+%7D&variables=%7B%22a%22%3A1%7D&v=2",
                Vec::new(),
                SentBody::None,
            )
        };
        let unreadable = exchange("https://shop.test/graphql", Vec::new(), text("not json"));

        let from_post = draft_of(&entry(RequestKind::Graphql, posted));
        let from_get = draft_of(&entry(RequestKind::Graphql, got));
        let not_graphql = draft_of(&entry(RequestKind::Graphql, unreadable));

        assert_eq!(from_post.kind, RequestKind::Graphql);
        assert_eq!(from_post.document.graphql.query, "{ me { id } }");
        assert_eq!(from_post.document.graphql.variables, "{\n  \"id\": 7\n}");
        assert_eq!(
            from_post.document.graphql.operation_name.as_deref(),
            Some("Me")
        );
        assert!(!from_post.document.graphql.as_get && from_post.document.body == RequestBody::None);
        assert_eq!(
            (
                from_get.document.graphql.query.as_str(),
                from_get.document.graphql.as_get
            ),
            ("{ me }", true)
        );
        assert_eq!(from_get.document.graphql.variables, "{\n  \"a\": 1\n}");
        assert_eq!(from_get.document.url, "https://shop.test/graphql?v=2");
        assert_eq!(not_graphql.kind, RequestKind::Http);
    }

    fn current(kind: RequestKind, document: RequestDocument) -> HttpRequest {
        let at = crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap();
        HttpRequest {
            id: "r-1".to_string(),
            collection_id: "c-1".to_string(),
            folder_id: None,
            name: "Saved name".to_string(),
            kind,
            method: HttpMethod::Get,
            document,
            created_at: at,
            updated_at: at,
        }
    }

    /// ⚠️ A header kept masked takes the request's own row of that name back — never the dots —
    /// or none; one handed down today with the value sent is no change of the request's; a row
    /// keeps the request's description. What was sent goes over the request, which keeps its
    /// name, its auth and the body a file or a multipart was not kept for.
    #[test]
    fn a_send_put_back_onto_its_request_keeps_the_request_s_secrets() {
        let recorded = Exchange {
            method: HttpMethod::Put,
            ..exchange(
                "https://shop.test/b?page=3",
                vec![
                    header("X-Api-Key", MASK),
                    header("Authorization", &format!("Bearer {MASK}")),
                    header("X-Tenant", "acme"),
                    header("X-Trace", "2"),
                ],
                SentBody::Bytes { size: 4 },
            )
        };
        let mine = RequestDocument {
            url: "https://shop.test/a".to_string(),
            headers: vec![
                KeyValue {
                    description: "the key".to_string(),
                    ..header("x-api-key", "{{key}}")
                },
                KeyValue {
                    description: "which trace".to_string(),
                    ..header("X-Trace", "1")
                },
            ],
            body: RequestBody::Binary {
                path: "/dump.bin".to_string(),
            },
            auth: RequestAuth::Bearer {
                token: "{{token}}".to_string(),
            },
            ..RequestDocument::default()
        };
        let above = [InheritedHeader {
            header: header("X-Tenant", "acme"),
            from: crate::http::settings::HttpOrigin {
                kind: crate::http::model::HttpItemKind::Collection,
                id: "c-1".to_string(),
                name: "Shop".to_string(),
            },
        }];

        let put_back = onto(
            &entry(RequestKind::Http, recorded),
            &current(RequestKind::Http, mine.clone()),
            &above,
        );

        assert_eq!(
            (put_back.name.as_str(), put_back.kind, put_back.method),
            ("Saved name", RequestKind::Http, HttpMethod::Put)
        );
        assert_eq!(put_back.document.url, "https://shop.test/b?page=3");
        assert_eq!(put_back.document.params.len(), 1);
        assert_eq!(
            put_back.document.headers,
            [
                mine.headers[0].clone(),
                KeyValue {
                    description: "which trace".to_string(),
                    ..header("X-Trace", "2")
                },
            ]
        );
        assert_eq!(
            (&put_back.document.body, &put_back.document.auth),
            (&mine.body, &mine.auth)
        );
    }

    /// A text body or none goes over the request's; a GraphQL request takes its query back and
    /// keeps its method.
    #[test]
    fn a_send_put_back_takes_its_body_or_its_graphql() {
        let mine = RequestDocument {
            body: RequestBody::Json {
                text: "{\"old\":1}".to_string(),
            },
            ..RequestDocument::default()
        };
        let texted = exchange("https://shop.test/", Vec::new(), text("new"));
        let posted = exchange(
            "https://shop.test/graphql?x=1",
            Vec::new(),
            text(r#"{"query":"{ me }"}"#),
        );

        let http = onto(
            &entry(RequestKind::Http, texted),
            &current(RequestKind::Http, mine.clone()),
            &[],
        );
        let graphql = onto(
            &entry(RequestKind::Graphql, posted),
            &current(RequestKind::Graphql, mine.clone()),
            &[],
        );

        assert_eq!(
            http.document.body,
            RequestBody::Text {
                text: "new".to_string()
            }
        );
        assert_eq!(
            (graphql.method, graphql.document.graphql.query.as_str()),
            (HttpMethod::Get, "{ me }")
        );
        assert_eq!(graphql.document.url, "https://shop.test/graphql?x=1");
        assert_eq!(graphql.document.body, mine.body);
    }

    /// Newest first as read, a group a local day: a send at 23:30 in UTC is the next day two
    /// hours east — −120 as the interface counts it.
    #[test]
    fn the_history_is_grouped_by_local_day() {
        let item = |id: &str, at: &str| HistoryItem {
            id: id.to_string(),
            sent_at: crate::db::iso8601::parse(at).unwrap(),
            ..entry(
                RequestKind::Http,
                exchange("https://shop.test/", Vec::new(), SentBody::None),
            )
            .item
        };
        let items = vec![
            item("late", "2026-07-25T23:30:00.000Z"),
            item("evening", "2026-07-25T20:00:00.000Z"),
            item("before", "2026-07-24T09:00:00.000Z"),
        ];

        let utc = by_day(items.clone(), 0);
        let east = by_day(items, -120);

        let grouped = |days: &[HistoryDay]| -> Vec<(String, Vec<String>)> {
            days.iter()
                .map(|day| {
                    (
                        day.day.clone(),
                        day.items.iter().map(|item| item.id.clone()).collect(),
                    )
                })
                .collect()
        };
        assert_eq!(
            grouped(&utc),
            [
                (
                    "2026-07-25".to_string(),
                    vec!["late".to_string(), "evening".to_string()]
                ),
                ("2026-07-24".to_string(), vec!["before".to_string()])
            ]
        );
        assert_eq!(
            grouped(&east)[0],
            ("2026-07-26".to_string(), vec!["late".to_string()])
        );
    }
}
