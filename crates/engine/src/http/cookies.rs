//! The library's cookie jar: what answers set, and what requests send back. RFC 6265 as far as
//! a client for developers needs it — domain and path matching, expiry, `Secure`.

pub mod store;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use super::model::KeyValue;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JarCookie {
    pub name: String,
    pub value: String,
    /// Lowercased, without a leading dot.
    pub domain: String,
    /// Set without `Domain`: sent to that host alone, not its subdomains.
    pub host_only: bool,
    pub path: String,
    /// `None` lasts the session — here, until removed.
    pub expires: Option<DateTime<Utc>>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
    /// When it was first set, kept by a cookie that replaces it: of two paths of one length,
    /// the older is sent first (RFC 6265, 5.4). Sealed with the rest: nothing in SQL orders on it.
    #[serde(default)]
    pub created: Option<DateTime<Utc>>,
}

impl JarCookie {
    /// What makes two cookies the same one: a newer replaces it.
    pub fn same_as(&self, other: &Self) -> bool {
        self.name == other.name && self.domain == other.domain && self.path == other.path
    }

    fn expired(&self, now: DateTime<Utc>) -> bool {
        self.expires.is_some_and(|expires| expires <= now)
    }
}

/// What an answer does to the jar: an expiry in the past removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Set(JarCookie),
    Remove(JarCookie),
}

/// Whether a `Domain` is one under which unrelated sites register — `co.uk`, `github.io`, a
/// top-level domain —, by the public suffix list compiled in. A name no rule knows is its own
/// last label's, as browsers read it.
fn is_public_suffix(domain: &str) -> bool {
    psl::suffix(domain.as_bytes()).is_some_and(|suffix| suffix.as_bytes() == domain.as_bytes())
}

/// RFC 6265, 5.1.1: a date as servers write it — RFC 1123, RFC 850, asctime, and what lies
/// between —, read token by token: the first time, day, month and year found, a two-digit year
/// taken to 1970–2069. `None` for a date that does not read: the cookie lasts the session.
fn cookie_date(text: &str) -> Option<DateTime<Utc>> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let delimiter =
        |character: char| matches!(character, '\t' | ' '..='/' | ';'..='@' | '['..='`' | '{'..='~');
    let leading_digits = |token: &str, at_most: usize| -> Option<u32> {
        let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
        (1..=at_most)
            .contains(&digits.len())
            .then(|| digits.parse().ok())
            .flatten()
    };
    let (mut time, mut day, mut month, mut year) = (None, None, None, None);
    for token in text.split(delimiter).filter(|token| !token.is_empty()) {
        if time.is_none() {
            let parts: Vec<Option<u32>> = token
                .splitn(3, ':')
                .map(|part| leading_digits(part, 2))
                .collect();
            if let [Some(hour), Some(minute), Some(second)] = parts[..] {
                time = Some((hour, minute, second));
                continue;
            }
        }
        if day.is_none()
            && let Some(found) = leading_digits(token, 2)
        {
            day = Some(found);
            continue;
        }
        if month.is_none()
            && let Some(start) = token.get(..3)
        {
            let start = start.to_ascii_lowercase();
            if let Some(at) = MONTHS.iter().position(|name| *name == start) {
                month = Some(u32::try_from(at).ok()? + 1);
                continue;
            }
        }
        if year.is_none()
            && let Some(found) = leading_digits(token, 4).filter(|_| {
                let digits = token.chars().take_while(char::is_ascii_digit).count();
                digits == 2 || digits == 4
            })
        {
            year = Some(found);
        }
    }
    let (hour, minute, second) = time?;
    let year = match year? {
        found @ 70..=99 => found + 1900,
        found @ 0..=69 => found + 2000,
        found => found,
    };
    if year < 1601 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, month?, day?)?
        .and_hms_opt(hour, minute, second)
        .map(|date| date.and_utc())
}

fn domain_matches(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

fn path_matches(path: &str, cookie: &str) -> bool {
    path == cookie
        || (path.starts_with(cookie)
            && (cookie.ends_with('/') || path[cookie.len()..].starts_with('/')))
}

/// The directory of the request's path: `/api/users` → `/api`.
fn default_path(url: &Url) -> String {
    let path = url.path();
    match path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(at) => path[..at].to_string(),
    }
}

fn parse(line: &str, url: &Url, now: DateTime<Utc>) -> Option<Change> {
    let host = url.host_str()?.to_ascii_lowercase();
    let by_address = matches!(url.host(), Some(Host::Ipv4(_) | Host::Ipv6(_)));
    let mut parts = line.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut cookie = JarCookie {
        name: name.to_string(),
        value: value.trim().trim_matches('"').to_string(),
        domain: host.clone(),
        host_only: true,
        path: default_path(url),
        expires: None,
        secure: false,
        http_only: false,
        same_site: None,
        created: Some(now),
    };
    let mut max_age: Option<i64> = None;
    for attribute in parts {
        let (key, value) = attribute
            .split_once('=')
            .map_or((attribute.trim(), ""), |(key, value)| {
                (key.trim(), value.trim())
            });
        match key.to_ascii_lowercase().as_str() {
            "domain" if !value.is_empty() => {
                let domain = value.trim_start_matches('.').to_ascii_lowercase();
                // A server sets a cookie for itself or a domain above it, never for another.
                if !domain_matches(&host, &domain) {
                    return None;
                }
                // Itself, named: host-only, as without the attribute. An address has no domain
                // above it, and a public suffix is every site's under it (RFC 6265, 5.3).
                if domain == host {
                    continue;
                }
                if by_address || is_public_suffix(&domain) {
                    return None;
                }
                cookie.domain = domain;
                cookie.host_only = false;
            }
            "path" if value.starts_with('/') => cookie.path = value.to_string(),
            "max-age" => max_age = value.parse().ok(),
            "expires" => cookie.expires = cookie_date(value).or(cookie.expires),
            "secure" => cookie.secure = true,
            "httponly" => cookie.http_only = true,
            "samesite" if !value.is_empty() => cookie.same_site = Some(value.to_string()),
            _ => {}
        }
    }
    // As browsers do: a plain connection cannot set what only a secure one may read.
    if cookie.secure && !is_secure(url) {
        return None;
    }
    if let Some(seconds) = max_age {
        cookie.expires = Some(now + TimeDelta::seconds(seconds.max(0)));
    }
    Some(if cookie.expired(now) {
        Change::Remove(cookie)
    } else {
        Change::Set(cookie)
    })
}

fn is_secure(url: &Url) -> bool {
    url.scheme() == "https" || url.scheme() == "wss"
}

/// What the answer's `Set-Cookie` headers do to the jar, in their order.
pub fn received(headers: &[KeyValue], url: &Url, now: DateTime<Utc>) -> Vec<Change> {
    headers
        .iter()
        .filter(|header| header.key.eq_ignore_ascii_case("set-cookie"))
        // One answer's lines are created in their order, a microsecond apart: two of one path
        // length go back in the order they were set, not the order the jar is read in.
        .filter_map(|header| parse(&header.value, url, now))
        .zip(0..)
        .map(|(mut change, rank)| {
            let (Change::Set(cookie) | Change::Remove(cookie)) = &mut change;
            cookie.created = Some(now + TimeDelta::microseconds(rank));
            change
        })
        .collect()
}

/// What `changes` do to a jar held in memory. The hops of one send read and write a copy: the
/// library's own is sealed, and the lock is nobody's while a request is on its way.
pub fn apply(jar: &mut Vec<JarCookie>, changes: &[Change]) {
    for change in changes {
        let (Change::Set(cookie) | Change::Remove(cookie)) = change;
        let replaced = jar
            .iter()
            .find(|known| known.same_as(cookie))
            .and_then(|known| known.created);
        jar.retain(|known| !known.same_as(cookie));
        if let Change::Set(cookie) = change {
            jar.push(JarCookie {
                created: replaced.or(cookie.created),
                ..cookie.clone()
            });
        }
    }
}

/// What a request to `url` is sent, in the order it is sent: the longest paths first and, of two
/// paths of one length, the older cookie first.
pub fn matching<'a>(jar: &'a [JarCookie], url: &Url, now: DateTime<Utc>) -> Vec<&'a JarCookie> {
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return Vec::new();
    };
    let secure = is_secure(url);
    let mut sent: Vec<&JarCookie> = jar
        .iter()
        .filter(|cookie| !cookie.expired(now))
        .filter(|cookie| {
            if cookie.host_only {
                host == cookie.domain
            } else {
                domain_matches(&host, &cookie.domain)
            }
        })
        .filter(|cookie| path_matches(url.path(), &cookie.path))
        .filter(|cookie| secure || !cookie.secure)
        .collect();
    sent.sort_by_key(|cookie| (std::cmp::Reverse(cookie.path.len()), cookie.created));
    sent
}

/// The `Cookie` header a request to `url` carries; `None` for none.
pub fn header_for(jar: &[JarCookie], url: &Url, now: DateTime<Utc>) -> Option<String> {
    let sent = matching(jar, url, now);
    (!sent.is_empty()).then(|| {
        sent.iter()
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect::<Vec<_>>()
            .join("; ")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        crate::db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap()
    }

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn set_cookie(value: &str) -> KeyValue {
        KeyValue {
            key: "Set-Cookie".to_string(),
            value: value.to_string(),
            ..KeyValue::default()
        }
    }

    /// The one change a `Set-Cookie` line makes, answered by `at`.
    fn one(line: &str, at: &str) -> Option<Change> {
        received(&[set_cookie(line)], &url(at), now()).pop()
    }

    fn set(line: &str, at: &str) -> JarCookie {
        match one(line, at) {
            Some(Change::Set(cookie)) => cookie,
            other => panic!("{line} at {at}: {other:?}"),
        }
    }

    fn cookie(name: &str, domain: &str, path: &str) -> JarCookie {
        JarCookie {
            name: name.to_string(),
            value: name.to_uppercase(),
            domain: domain.to_string(),
            host_only: false,
            path: path.to_string(),
            expires: None,
            secure: false,
            http_only: false,
            same_site: None,
            created: Some(now()),
        }
    }

    fn sent(jar: &[JarCookie], at: &str) -> Vec<String> {
        matching(jar, &url(at), now())
            .iter()
            .map(|cookie| cookie.name.clone())
            .collect()
    }

    /// Without attributes: for the host that set it alone, lowercased, under the directory of
    /// the request's path, lasting the session; a quoted value without its quotes.
    #[test]
    fn a_cookie_without_attributes_is_the_host_s_for_its_directory() {
        let cookie = set("sid=\"abc=1\"", "https://API.Shop.test/v1/users?x=1");

        assert_eq!(
            (cookie.name.as_str(), cookie.value.as_str()),
            ("sid", "abc=1")
        );
        assert_eq!(
            (cookie.domain.as_str(), cookie.host_only),
            ("api.shop.test", true)
        );
        assert_eq!((cookie.path.as_str(), cookie.expires), ("/v1", None));
        assert_eq!(set("a=1", "https://shop.test/users").path, "/");
        assert_eq!(set("a=1", "https://shop.test").path, "/");
    }

    /// Only `Set-Cookie`, case aside, in their order, a line naming no cookie left out; created
    /// a microsecond apart, so two of one path length go back in the order they were set.
    #[test]
    fn an_answer_s_cookies_are_read_in_their_order() {
        let headers = [
            set_cookie("first=1; HttpOnly; SameSite=Strict"),
            KeyValue {
                key: "Content-Type".to_string(),
                value: "a=b".to_string(),
                ..KeyValue::default()
            },
            KeyValue {
                key: "set-cookie".to_string(),
                ..set_cookie("second=2; SameSite=")
            },
            set_cookie("no equals sign"),
            set_cookie(" =nameless"),
        ];

        let changes = received(&headers, &url("https://shop.test/"), now());

        let read: Vec<JarCookie> = changes
            .into_iter()
            .map(|change| match change {
                Change::Set(cookie) => cookie,
                Change::Remove(cookie) => panic!("{cookie:?}"),
            })
            .collect();
        let names: Vec<&str> = read.iter().map(|cookie| cookie.name.as_str()).collect();
        assert_eq!(names, ["first", "second"]);
        assert_eq!(
            (read[0].created, read[1].created),
            (Some(now()), Some(now() + TimeDelta::microseconds(1)))
        );
        assert!(read[0].http_only && !read[1].http_only);
        assert_eq!(
            (read[0].same_site.as_deref(), read[1].same_site.as_deref()),
            (Some("Strict"), None)
        );
    }

    /// A server sets a cookie for itself or a domain above it, never for another, an address,
    /// or a suffix under which unrelated sites register; naming itself is host-only.
    #[test]
    fn a_domain_is_taken_only_at_or_above_the_host_and_below_a_public_suffix() {
        let above = set("a=1; Domain=.Shop.TEST", "https://api.shop.test/");
        let itself = set("a=1; Domain=api.shop.test", "https://api.shop.test/");
        let empty = set("a=1; Domain=", "https://api.shop.test/");
        let registered = set("a=1; Domain=exemple.co.uk", "https://api.exemple.co.uk/");

        assert_eq!(
            (above.domain.as_str(), above.host_only),
            ("shop.test", false)
        );
        assert_eq!(
            (itself.domain.as_str(), itself.host_only),
            ("api.shop.test", true)
        );
        assert!(empty.host_only);
        assert_eq!(
            (registered.domain.as_str(), registered.host_only),
            ("exemple.co.uk", false)
        );
        for (line, at) in [
            ("a=1; Domain=other.test", "https://shop.test/"),
            ("a=1; Domain=api.shop.test", "https://shop.test/"),
            ("a=1; Domain=hop.test", "https://shop.test/"),
            ("a=1; Domain=co.uk", "https://shop.co.uk/"),
            ("a=1; Domain=github.io", "https://me.github.io/"),
            ("a=1; Domain=test", "https://shop.test/"),
            ("a=1; Domain=0.1", "http://127.0.0.1/"),
        ] {
            assert_eq!(one(line, at), None, "{line} at {at}");
        }
        assert!(set("a=1; Domain=127.0.0.1", "http://127.0.0.1/").host_only);
    }

    /// A path that does not start with `/` is ignored for the default one.
    #[test]
    fn a_path_is_taken_only_when_it_starts_with_a_slash() {
        assert_eq!(set("a=1; Path=/api", "https://shop.test/v1/x").path, "/api");
        assert_eq!(set("a=1; Path=api", "https://shop.test/v1/x").path, "/v1");
    }

    /// As browsers do: a plain connection cannot set what only a secure one may read.
    #[test]
    fn a_secure_cookie_is_set_only_over_a_secure_connection() {
        assert!(set("a=1; Secure", "https://shop.test/").secure);
        assert!(set("a=1; Secure", "wss://shop.test/").secure);
        assert_eq!(one("a=1; Secure", "http://shop.test/"), None);
        assert_eq!(one("a=1; Secure", "ws://shop.test/"), None);
    }

    /// `Max-Age` counts from now and wins over `Expires`, whichever comes first; zero or less,
    /// or an expiry past, removes; a `Max-Age` that is no number, or a second `Expires` that
    /// does not read, is ignored.
    #[test]
    fn an_expiry_counts_from_now_or_removes_the_cookie() {
        let in_a_minute = Some(now() + TimeDelta::seconds(60));

        assert_eq!(
            set(
                "a=1; Max-Age=60; Expires=Wed, 21 Oct 2026 07:28:00 GMT",
                "https://shop.test/"
            )
            .expires,
            in_a_minute
        );
        assert_eq!(
            set(
                "a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Max-Age=60",
                "https://shop.test/"
            )
            .expires,
            in_a_minute
        );
        assert_eq!(set("a=1; Max-Age=soon", "https://shop.test/").expires, None);
        let october = crate::db::iso8601::parse("2026-10-21T07:28:00.000Z").ok();
        assert_eq!(
            set(
                "a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Expires=garbage",
                "https://shop.test/"
            )
            .expires,
            october
        );
        for line in [
            "a=1; Max-Age=0",
            "a=1; Max-Age=-5",
            "a=1; Expires=Thu, 01 Jan 2026 00:00:00 GMT",
        ] {
            assert!(
                matches!(one(line, "https://shop.test/"), Some(Change::Remove(_))),
                "{line}"
            );
        }
    }

    /// Dates as servers write them, read token by token, a two-digit year taken to 1970–2069;
    /// one that does not read — accented letters included, which once broke the reading — lasts
    /// the session.
    #[test]
    fn an_expiry_is_read_in_every_form_servers_write() {
        let october = crate::db::iso8601::parse("2026-10-21T07:28:00.000Z").ok();
        for (date, expected) in [
            ("Wed, 21 Oct 2026 07:28:00 GMT", october),
            ("Wednesday, 21-Oct-26 07:28:00 GMT", october),
            ("Wed Oct 21 07:28:00 2026", october),
            ("21 october 2026 7:28:0", october),
            (
                "Sun, 01-Jan-69 00:00:01 GMT",
                crate::db::iso8601::parse("2069-01-01T00:00:01.000Z").ok(),
            ),
            ("mér., 21 oct. 2026 07:28:00", october),
            ("Wed, 21 Oct 2026 25:00:00 GMT", None),
            ("Wed, 31 Feb 2026 07:28:00 GMT", None),
            ("Wed, 21 Oct 1600 07:28:00 GMT", None),
            ("Wed, 21 Oct 207 07:28:00 GMT", None),
            ("éèà", None),
            ("tomorrow", None),
            ("21 Oct 2026", None),
            ("21 éé 2026 07:28:00", None),
        ] {
            let read = set(&format!("a=1; Expires={date}"), "https://shop.test/");

            assert_eq!(read.expires, expected, "{date}");
        }
        assert!(matches!(
            one(
                "a=1; Expires=Thu, 01-Jan-70 00:00:01 GMT",
                "https://shop.test/"
            ),
            Some(Change::Remove(_))
        ));
    }

    /// The same name, domain and path is the same cookie: replaced, keeping its first creation;
    /// a removal takes it away; another path is another cookie.
    #[test]
    fn a_change_replaces_or_removes_the_same_cookie() {
        let mut jar = vec![
            cookie("a", "shop.test", "/"),
            cookie("a", "shop.test", "/api"),
        ];
        let newer = JarCookie {
            value: "new".to_string(),
            created: Some(now() + TimeDelta::hours(1)),
            ..cookie("a", "shop.test", "/")
        };

        apply(
            &mut jar,
            &[
                Change::Set(newer),
                Change::Set(cookie("b", "shop.test", "/")),
            ],
        );
        assert_eq!(jar.len(), 3);
        let replaced = jar
            .iter()
            .find(|known| known.path == "/" && known.name == "a")
            .unwrap();
        assert_eq!(
            (replaced.value.as_str(), replaced.created),
            ("new", Some(now()))
        );

        apply(
            &mut jar,
            &[Change::Remove(cookie("a", "shop.test", "/api"))],
        );
        let left: Vec<(&str, &str)> = jar
            .iter()
            .map(|known| (known.name.as_str(), known.path.as_str()))
            .collect();
        assert_eq!(left, [("a", "/"), ("b", "/")]);
    }

    /// A host-only cookie to its host alone; a domain cookie to the domain and below it, never
    /// to a name that merely ends like it.
    #[test]
    fn a_cookie_is_sent_to_its_host_or_below_its_domain() {
        let jar = [
            JarCookie {
                host_only: true,
                ..cookie("host", "shop.test", "/")
            },
            cookie("domain", "shop.test", "/"),
        ];

        assert_eq!(sent(&jar, "https://shop.test/"), ["host", "domain"]);
        assert_eq!(sent(&jar, "https://API.shop.test/"), ["domain"]);
        assert!(sent(&jar, "https://evilshop.test/").is_empty());
        assert!(sent(&jar, "data:text/plain,x").is_empty());
    }

    /// A path and what lies under it, never a name that merely starts like it.
    #[test]
    fn a_cookie_is_sent_under_its_path() {
        let jar = [
            cookie("api", "shop.test", "/api"),
            cookie("slash", "shop.test", "/v1/"),
        ];

        assert_eq!(sent(&jar, "https://shop.test/api"), ["api"]);
        assert_eq!(sent(&jar, "https://shop.test/api/users"), ["api"]);
        assert!(sent(&jar, "https://shop.test/apix").is_empty());
        assert_eq!(sent(&jar, "https://shop.test/v1/x"), ["slash"]);
        assert!(sent(&jar, "https://shop.test/v1").is_empty());
    }

    /// Neither an expired cookie nor, over a plain connection, a secure one.
    #[test]
    fn an_expired_or_secure_cookie_is_held_back() {
        let jar = [
            JarCookie {
                expires: Some(now()),
                ..cookie("expired", "shop.test", "/")
            },
            JarCookie {
                expires: Some(now() + TimeDelta::seconds(1)),
                ..cookie("later", "shop.test", "/")
            },
            JarCookie {
                secure: true,
                ..cookie("secure", "shop.test", "/")
            },
        ];

        assert_eq!(sent(&jar, "http://shop.test/"), ["later"]);
        assert_eq!(sent(&jar, "https://shop.test/"), ["later", "secure"]);
        assert_eq!(sent(&jar, "wss://shop.test/"), ["later", "secure"]);
    }

    /// The longest paths first and, of two paths of one length, the older first; one header,
    /// or none.
    #[test]
    fn the_cookie_header_sends_the_longest_paths_first_then_the_oldest() {
        let jar = [
            JarCookie {
                created: Some(now() + TimeDelta::seconds(2)),
                ..cookie("young", "shop.test", "/")
            },
            cookie("old", "shop.test", "/"),
            cookie("deep", "shop.test", "/api"),
        ];

        assert_eq!(
            header_for(&jar, &url("https://shop.test/api/x"), now()).as_deref(),
            Some("deep=DEEP; old=OLD; young=YOUNG")
        );
        assert_eq!(header_for(&jar, &url("https://other.test/"), now()), None);
    }
}
