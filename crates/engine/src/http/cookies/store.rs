//! The jar's SQL. Every cookie is sealed whole, so matching and replacing happen in Rust over
//! the jar read entire — a jar holds tens of cookies, not thousands.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use super::{Change, JarCookie};
use crate::db::schema::http_cookies;
use crate::db::{Library, iso8601};
use crate::error::StorageError;
use crate::vault::key::Vault;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCookie {
    pub id: String,
    pub cookie: JarCookie,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieDomain {
    pub domain: String,
    pub cookies: Vec<StoredCookie>,
}

fn open(vault: &Vault, id: String, sealed: &str) -> Result<StoredCookie, StorageError> {
    let cookie =
        serde_json::from_str(&vault.open(sealed)?).map_err(|_| StorageError::CorruptRow {
            id: id.clone(),
            field: "cookie",
        })?;
    Ok(StoredCookie { id, cookie })
}

fn read(
    connection: &mut SqliteConnection,
    vault: &Vault,
) -> Result<Vec<StoredCookie>, StorageError> {
    http_cookies::table
        .select((http_cookies::id, http_cookies::cookie))
        .load::<(String, String)>(connection)?
        .into_iter()
        .map(|(id, sealed)| open(vault, id, &sealed))
        .collect()
}

/// The jar, what has expired left out.
pub fn jar(connection: &mut Library, now: DateTime<Utc>) -> Result<Vec<JarCookie>, StorageError> {
    let (connection, vault) = connection.split();
    Ok(read(connection, vault)?
        .into_iter()
        .map(|stored| stored.cookie)
        .filter(|cookie| cookie.expires.is_none_or(|expires| expires > now))
        .collect())
}

/// An answer's changes, in one transaction: each replaces the same cookie, an expired one
/// removes it, and what has expired since goes too.
pub fn apply(
    connection: &mut Library,
    changes: &[Change],
    now: DateTime<Utc>,
) -> Result<(), StorageError> {
    if changes.is_empty() {
        return Ok(());
    }
    connection.transaction(|connection, vault| {
        let mut known = read(connection, vault)?;
        for change in changes {
            let (Change::Set(cookie) | Change::Remove(cookie)) = change;
            let mut replaced = None;
            for stale in known.iter().filter(|stored| stored.cookie.same_as(cookie)) {
                diesel::delete(http_cookies::table.find(&stale.id)).execute(connection)?;
                replaced = replaced.or(stale.cookie.created);
            }
            known.retain(|stored| !stored.cookie.same_as(cookie));
            if let Change::Set(cookie) = change {
                // As the jar held in memory does: a replaced cookie keeps its place.
                let cookie = &JarCookie {
                    created: replaced.or(cookie.created),
                    ..cookie.clone()
                };
                let id = Uuid::new_v4().to_string();
                let json = serde_json::to_string(cookie)
                    .map_err(|error| StorageError::Vault(format!("unwritable cookie: {error}")))?;
                diesel::insert_into(http_cookies::table)
                    .values((
                        http_cookies::id.eq(&id),
                        http_cookies::expires_at.eq(cookie.expires.map(iso8601::format)),
                        http_cookies::cookie.eq(vault.seal(&json)?),
                    ))
                    .execute(connection)?;
                known.push(StoredCookie {
                    id,
                    cookie: cookie.clone(),
                });
            }
        }
        diesel::delete(
            http_cookies::table.filter(http_cookies::expires_at.le(iso8601::format(now))),
        )
        .execute(connection)?;
        Ok(())
    })
}

/// By domain, then name: what the manager lists.
pub fn by_domain(connection: &mut Library) -> Result<Vec<CookieDomain>, StorageError> {
    let (connection, vault) = connection.split();
    let mut cookies = read(connection, vault)?;
    cookies.sort_by(|a, b| {
        (&a.cookie.domain, &a.cookie.name, &a.cookie.path).cmp(&(
            &b.cookie.domain,
            &b.cookie.name,
            &b.cookie.path,
        ))
    });
    let mut domains: Vec<CookieDomain> = Vec::new();
    for stored in cookies {
        match domains.last_mut() {
            Some(last) if last.domain == stored.cookie.domain => last.cookies.push(stored),
            _ => domains.push(CookieDomain {
                domain: stored.cookie.domain.clone(),
                cookies: vec![stored],
            }),
        }
    }
    Ok(domains)
}

fn removed(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

pub fn delete(connection: &mut Library, id: &str) -> Result<u32, StorageError> {
    let (connection, _) = connection.split();
    Ok(removed(
        diesel::delete(http_cookies::table.find(id)).execute(connection)?,
    ))
}

/// A domain's cookies, answering how many went.
pub fn delete_domain(connection: &mut Library, domain: &str) -> Result<u32, StorageError> {
    let (connection, vault) = connection.split();
    let ids: Vec<String> = read(connection, vault)?
        .into_iter()
        .filter(|stored| stored.cookie.domain == domain)
        .map(|stored| stored.id)
        .collect();
    Ok(removed(
        diesel::delete(http_cookies::table.filter(http_cookies::id.eq_any(ids)))
            .execute(connection)?,
    ))
}

pub fn count(connection: &mut Library) -> Result<u32, StorageError> {
    let (connection, _) = connection.split();
    let count: i64 = http_cookies::table.count().get_result(connection)?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

pub fn clear(connection: &mut Library) -> Result<u32, StorageError> {
    let (connection, _) = connection.split();
    Ok(removed(
        diesel::delete(http_cookies::table).execute(connection)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    fn now() -> DateTime<Utc> {
        iso8601::parse("2026-07-25T09:00:00.000Z").unwrap()
    }

    fn cookie(name: &str, domain: &str, path: &str) -> JarCookie {
        JarCookie {
            name: name.to_string(),
            value: format!("{name}-value"),
            domain: domain.to_string(),
            host_only: true,
            path: path.to_string(),
            expires: None,
            secure: false,
            http_only: false,
            same_site: None,
            created: Some(now()),
        }
    }

    fn lasting(name: &str, seconds: i64) -> JarCookie {
        JarCookie {
            expires: Some(now() + TimeDelta::seconds(seconds)),
            ..cookie(name, "shop.test", "/")
        }
    }

    fn names(jar: &[JarCookie]) -> Vec<&str> {
        let mut names: Vec<&str> = jar.iter().map(|cookie| cookie.name.as_str()).collect();
        names.sort_unstable();
        names
    }

    /// Written an hour ago: what expires by now is still in the table.
    fn library_with(cookies: &[JarCookie]) -> Library {
        let mut library = crate::db::open_in_memory().unwrap();
        let changes: Vec<Change> = cookies.iter().cloned().map(Change::Set).collect();
        apply(&mut library, &changes, now() - TimeDelta::hours(1)).unwrap();
        library
    }

    /// The same cookie is replaced, keeping its place among those of its path; a removal takes
    /// it away; what has expired by now goes as the changes are written.
    #[test]
    fn an_answer_s_changes_replace_remove_and_sweep_the_jar() {
        let mut library = library_with(&[
            cookie("a", "shop.test", "/"),
            lasting("short", 10),
            cookie("b", "shop.test", "/"),
        ]);
        let newer = JarCookie {
            value: "new".to_string(),
            created: Some(now() + TimeDelta::hours(1)),
            ..cookie("a", "shop.test", "/")
        };

        let later = now() + TimeDelta::seconds(10);
        apply(
            &mut library,
            &[
                Change::Set(newer),
                Change::Remove(cookie("b", "shop.test", "/")),
            ],
            later,
        )
        .unwrap();

        let jar = jar(&mut library, now()).unwrap();
        assert_eq!(names(&jar), ["a"]);
        assert_eq!(
            (jar[0].value.as_str(), jar[0].created),
            ("new", Some(now()))
        );
        assert_eq!(count(&mut library).unwrap(), 1);
    }

    /// What has expired is never sent, even before a write sweeps it.
    #[test]
    fn the_jar_read_leaves_out_what_has_expired() {
        let mut library = library_with(&[
            lasting("expired", 0),
            lasting("later", 1),
            cookie("session", "shop.test", "/"),
        ]);

        let jar = jar(&mut library, now()).unwrap();

        assert_eq!(names(&jar), ["later", "session"]);
    }

    /// No change writes nothing, and sweeps nothing either.
    #[test]
    fn no_change_writes_nothing() {
        let mut library = library_with(&[lasting("expired", 0)]);

        apply(&mut library, &[], now() + TimeDelta::hours(1)).unwrap();

        assert_eq!(count(&mut library).unwrap(), 1);
    }

    /// What the manager lists: by domain, then name, then path.
    #[test]
    fn the_jar_is_listed_by_domain_then_name() {
        let mut library = library_with(&[
            cookie("a", "b.test", "/"),
            cookie("b", "a.test", "/x"),
            cookie("b", "a.test", "/"),
            cookie("a", "a.test", "/"),
        ]);

        let listed = by_domain(&mut library).unwrap();

        let shown: Vec<(&str, Vec<(&str, &str)>)> = listed
            .iter()
            .map(|domain| {
                let cookies = domain
                    .cookies
                    .iter()
                    .map(|stored| (stored.cookie.name.as_str(), stored.cookie.path.as_str()))
                    .collect();
                (domain.domain.as_str(), cookies)
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("a.test", vec![("a", "/"), ("b", "/"), ("b", "/x")]),
                ("b.test", vec![("a", "/")]),
            ]
        );
    }

    /// One cookie, a domain's, or all of them, each answering how many went.
    #[test]
    fn cookies_are_deleted_one_a_domain_or_all_at_once() {
        let mut library = library_with(&[
            cookie("a", "a.test", "/"),
            cookie("b", "a.test", "/"),
            cookie("c", "b.test", "/"),
            cookie("d", "c.test", "/"),
        ]);
        let one = by_domain(&mut library).unwrap()[2].cookies[0].id.clone();

        assert_eq!(delete(&mut library, &one).unwrap(), 1);
        assert_eq!(delete(&mut library, &one).unwrap(), 0);
        assert_eq!(delete_domain(&mut library, "a.test").unwrap(), 2);
        assert_eq!(count(&mut library).unwrap(), 1);
        assert_eq!(clear(&mut library).unwrap(), 1);
        assert_eq!(count(&mut library).unwrap(), 0);
    }

    /// A cookie that does not read fails the jar rather than vanishing from it.
    #[test]
    fn a_cookie_that_does_not_read_is_named_as_such() {
        let mut library = library_with(&[cookie("a", "shop.test", "/")]);
        let garbage = library.vault().seal("not json").unwrap();
        diesel::update(http_cookies::table)
            .set(http_cookies::cookie.eq(garbage))
            .execute(library.db())
            .unwrap();

        assert!(matches!(
            jar(&mut library, now()),
            Err(StorageError::CorruptRow {
                field: "cookie",
                ..
            })
        ));
    }

    /// Sealed whole: neither a name nor a value, nor its domain, is in the database in the clear.
    #[test]
    fn a_cookie_is_sealed_whole() {
        let mut library = library_with(&[cookie("session_id", "bank.test", "/")]);

        let stored: Vec<String> = http_cookies::table
            .select(http_cookies::cookie)
            .load(library.db())
            .unwrap();

        assert_eq!(stored.len(), 1);
        for clear in ["session_id", "bank.test"] {
            assert!(!stored[0].contains(clear), "{clear} in the clear");
        }
    }
}
