//! The history's SQL: written after each send, purged by age and by count as it is written.

use chrono::{DateTime, TimeDelta, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use super::{
    HistoryEntry, HistoryItem, HistoryRecord, HistorySummary, KEPT_AT_MOST, RETENTION_DAYS,
    url_parts,
};
use crate::db::schema::http_history;
use crate::db::{Library, iso8601};
use crate::error::StorageError;
use crate::vault::key::Vault;

#[derive(Queryable, Selectable)]
#[diesel(table_name = http_history, check_for_backend(diesel::sqlite::Sqlite))]
struct Row {
    id: String,
    sent_at: String,
    request_id: Option<String>,
    summary: String,
}

fn corrupt(id: &str, field: &'static str) -> StorageError {
    StorageError::CorruptRow {
        id: id.to_string(),
        field,
    }
}

fn open_json<T: serde::de::DeserializeOwned>(
    vault: &Vault,
    id: &str,
    field: &'static str,
    sealed: &str,
) -> Result<T, StorageError> {
    serde_json::from_str(&vault.open(sealed)?).map_err(|_| corrupt(id, field))
}

fn seal_json<T: serde::Serialize>(vault: &Vault, value: &T) -> Result<String, StorageError> {
    let json = serde_json::to_string(value)
        .map_err(|error| StorageError::Vault(format!("unwritable history: {error}")))?;
    vault.seal(&json)
}

impl Row {
    fn open(self, vault: &Vault) -> Result<HistoryItem, StorageError> {
        let summary: HistorySummary = open_json(vault, &self.id, "summary", &self.summary)?;
        let (url_head, url_tail) = url_parts(&summary.url);
        Ok(HistoryItem {
            url_head,
            url_tail,
            sent_at: iso8601::parse(&self.sent_at).map_err(|_| corrupt(&self.id, "sentAt"))?,
            method: summary.method,
            status: summary.status,
            summary,
            request_id: self.request_id,
            id: self.id,
        })
    }
}

/// A request deleted since it was sent is history without its link.
fn still_there<'a>(
    connection: &mut SqliteConnection,
    request_id: Option<&'a str>,
) -> Option<&'a str> {
    request_id.filter(|id| {
        crate::db::schema::http_requests::table
            .find(*id)
            .count()
            .get_result::<i64>(connection)
            .is_ok_and(|count| count > 0)
    })
}

/// Writes the entry, then lets go of what is past the retention or the count.
pub fn record(
    connection: &mut Library,
    request_id: Option<&str>,
    summary: &HistorySummary,
    record: &HistoryRecord,
    now: DateTime<Utc>,
) -> Result<String, StorageError> {
    connection.transaction(|connection, vault| {
        let id = Uuid::now_v7().to_string();
        let request_id = still_there(connection, request_id);
        diesel::insert_into(http_history::table)
            .values((
                http_history::id.eq(&id),
                http_history::sent_at.eq(iso8601::format(now)),
                http_history::request_id.eq(request_id),
                http_history::summary.eq(seal_json(vault, summary)?),
                http_history::record.eq(seal_json(vault, record)?),
            ))
            .execute(connection)?;
        purge(connection, now)?;
        Ok(id)
    })
}

/// One entry gone, answered whole: what its undo hands back to `restore`.
pub fn delete(connection: &mut Library, id: &str) -> Result<HistoryEntry, StorageError> {
    let removed = entry(connection, id)?;
    let (connection, _) = connection.split();
    diesel::delete(http_history::table.find(id)).execute(connection)?;
    Ok(removed)
}

/// Puts back an entry `delete` answered, under its id and at its instant: it takes its place
/// in the list again. One still there is left as it is.
pub fn restore(connection: &mut Library, entry: &HistoryEntry) -> Result<(), StorageError> {
    connection.transaction(|connection, vault| {
        let item = &entry.item;
        let request_id = still_there(connection, item.request_id.as_deref());
        diesel::insert_or_ignore_into(http_history::table)
            .values((
                http_history::id.eq(&item.id),
                http_history::sent_at.eq(iso8601::format(item.sent_at)),
                http_history::request_id.eq(request_id),
                http_history::summary.eq(seal_json(vault, &item.summary)?),
                http_history::record.eq(seal_json(vault, &entry.record)?),
            ))
            .execute(connection)?;
        Ok(())
    })
}

/// Older than the retention, or past the count from the newest.
fn purge(connection: &mut SqliteConnection, now: DateTime<Utc>) -> Result<usize, StorageError> {
    let horizon = iso8601::format(now - TimeDelta::days(RETENTION_DAYS));
    let aged = diesel::delete(http_history::table.filter(http_history::sent_at.lt(horizon)))
        .execute(connection)?;
    let kept: Vec<String> = http_history::table
        .select(http_history::id)
        .order((http_history::sent_at.desc(), http_history::id.desc()))
        .limit(KEPT_AT_MOST)
        .load(connection)?;
    let counted = diesel::delete(http_history::table.filter(http_history::id.ne_all(kept)))
        .execute(connection)?;
    Ok(aged + counted)
}

pub fn purge_expired(connection: &mut Library, now: DateTime<Utc>) -> Result<usize, StorageError> {
    let (connection, _) = connection.split();
    purge(connection, now)
}

/// Newest first.
pub fn list(connection: &mut Library) -> Result<Vec<HistoryItem>, StorageError> {
    let (connection, vault) = connection.split();
    http_history::table
        .select(Row::as_select())
        .order((http_history::sent_at.desc(), http_history::id.desc()))
        .load(connection)?
        .into_iter()
        .map(|row| row.open(vault))
        .collect()
}

pub fn entry(connection: &mut Library, id: &str) -> Result<HistoryEntry, StorageError> {
    let (connection, vault) = connection.split();
    let (row, sealed) = http_history::table
        .find(id)
        .select((Row::as_select(), http_history::record))
        .first::<(Row, String)>(connection)
        .optional()?
        .ok_or_else(|| StorageError::HttpItemNotFound(id.to_string()))?;
    let record = open_json(vault, id, "record", &sealed)?;
    Ok(HistoryEntry {
        item: row.open(vault)?,
        record,
    })
}

pub fn count(connection: &mut Library) -> Result<u32, StorageError> {
    let (connection, _) = connection.split();
    let count: i64 = http_history::table.count().get_result(connection)?;
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

/// Everything, answering how many went.
pub fn clear(connection: &mut Library) -> Result<u32, StorageError> {
    let (connection, _) = connection.split();
    let removed = diesel::delete(http_history::table).execute(connection)?;
    Ok(u32::try_from(removed).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::{HttpMethod, HttpRequestDraft, RequestKind};
    use crate::http::send::{Exchange, SentBody};

    fn now() -> DateTime<Utc> {
        iso8601::parse("2026-07-25T09:00:00.000Z").unwrap()
    }

    fn summary(name: &str) -> HistorySummary {
        HistorySummary {
            name: name.to_string(),
            url: "https://api.shop.test/orders/42".to_string(),
            millis: Some(12),
            size: Some(34),
            failure: None,
            failure_params: std::collections::BTreeMap::new(),
            kind: RequestKind::Http,
            method: HttpMethod::Delete,
            status: Some(401),
            environment: None,
        }
    }

    fn record() -> HistoryRecord {
        HistoryRecord {
            exchange: Exchange {
                method: HttpMethod::Delete,
                url: "https://api.shop.test/orders/42".to_string(),
                headers: Vec::new(),
                body: SentBody::None,
            },
            response: None,
        }
    }

    fn write(
        library: &mut Library,
        name: &str,
        request_id: Option<&str>,
        at: DateTime<Utc>,
    ) -> String {
        super::record(library, request_id, &summary(name), &record(), at).unwrap()
    }

    fn names(library: &mut Library) -> Vec<String> {
        list(library)
            .unwrap()
            .into_iter()
            .map(|item| item.summary.name)
            .collect()
    }

    fn a_request(library: &mut Library) -> String {
        let collection = crate::http::store::create_collection(library, "Shop", now()).unwrap();
        let draft = HttpRequestDraft {
            collection_id: collection.id,
            folder_id: None,
            name: "Orders".to_string(),
            kind: RequestKind::Http,
            method: HttpMethod::Get,
            document: crate::http::model::RequestDocument::default(),
        };
        crate::http::store::create_request(library, &draft, "Orders", now())
            .unwrap()
            .id
    }

    /// Newest first; of one instant, the one written last; read back with what a list shows,
    /// its URL in two parts.
    #[test]
    fn a_send_is_listed_newest_first_as_it_was_recorded() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(&mut library, "first", None, now());
        write(&mut library, "second", None, now());
        write(&mut library, "earlier", None, now() - TimeDelta::hours(1));

        let items = list(&mut library).unwrap();

        let shown: Vec<&str> = items
            .iter()
            .map(|item| item.summary.name.as_str())
            .collect();
        assert_eq!(shown, ["second", "first", "earlier"]);
        let item = &items[0];
        assert_eq!(
            (item.sent_at, item.method, item.status),
            (now(), HttpMethod::Delete, Some(401))
        );
        assert_eq!(
            (item.url_head.as_str(), item.url_tail.as_str()),
            ("api.shop.test", "/orders/42")
        );
    }

    /// A request deleted since it was sent is history without its link.
    #[test]
    fn a_send_keeps_its_request_only_while_it_exists() {
        let mut library = crate::db::open_in_memory().unwrap();
        let request = a_request(&mut library);
        write(&mut library, "linked", Some(&request), now());
        write(&mut library, "gone", Some("deleted-since"), now());

        let links: Vec<Option<String>> = list(&mut library)
            .unwrap()
            .into_iter()
            .map(|item| item.request_id)
            .collect();

        assert_eq!(links, [None, Some(request)]);
    }

    /// Kept thirty days from each write: what is older goes as the next one is written.
    #[test]
    fn a_write_lets_go_of_what_is_past_the_retention() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(
            &mut library,
            "a month ago",
            None,
            now() - TimeDelta::days(RETENTION_DAYS) - TimeDelta::seconds(1),
        );
        write(
            &mut library,
            "at the edge",
            None,
            now() - TimeDelta::days(RETENTION_DAYS),
        );

        write(&mut library, "today", None, now());

        assert_eq!(names(&mut library), ["today", "at the edge"]);
    }

    /// Five hundred entries at most: past them, the oldest goes as the next one is written.
    #[test]
    fn a_write_lets_go_of_what_is_past_the_count() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(&mut library, "oldest", None, now() - TimeDelta::days(1));

        for _ in 0..KEPT_AT_MOST {
            write(&mut library, "recent", None, now());
        }

        assert_eq!(i64::from(count(&mut library).unwrap()), KEPT_AT_MOST);
        assert!(!names(&mut library).contains(&"oldest".to_string()));
    }

    /// Retention holds even when nothing is written: at launch, and never fatal.
    #[test]
    fn the_retention_is_swept_at_launch_without_a_write() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(
            &mut library,
            "old",
            None,
            Utc::now() - TimeDelta::days(RETENTION_DAYS + 1),
        );
        write(&mut library, "kept", None, Utc::now());
        let db: crate::db::Db = std::sync::Mutex::new(Some(library));

        crate::http::history::sweep_at_startup(&db);
        crate::http::history::sweep_at_startup(&std::sync::Mutex::new(None));

        assert_eq!(names(db.lock().unwrap().as_mut().unwrap()), ["kept"]);
    }

    /// Deleted, an entry is answered whole; put back, it takes its place again under its id and
    /// at its instant, once.
    #[test]
    fn an_entry_deleted_comes_back_where_it_was() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(&mut library, "older", None, now() - TimeDelta::hours(1));
        let id = write(&mut library, "middle", None, now());
        write(&mut library, "newer", None, now() + TimeDelta::hours(1));

        let removed = delete(&mut library, &id).unwrap();
        assert_eq!(names(&mut library), ["newer", "older"]);
        restore(&mut library, &removed).unwrap();
        restore(&mut library, &removed).unwrap();

        assert_eq!(names(&mut library), ["newer", "middle", "older"]);
        assert_eq!(entry(&mut library, &id).unwrap(), removed);
        assert_eq!(removed.record, record());
    }

    /// Put back after its request went, an entry comes back without the link.
    #[test]
    fn an_entry_put_back_after_its_request_went_has_no_link() {
        let mut library = crate::db::open_in_memory().unwrap();
        let request = a_request(&mut library);
        let id = write(&mut library, "linked", Some(&request), now());
        let removed = delete(&mut library, &id).unwrap();
        let gone = crate::http::model::HttpItem {
            kind: crate::http::model::HttpItemKind::Request,
            id: request,
        };
        crate::http::store::delete(&mut library, &gone).unwrap();

        restore(&mut library, &removed).unwrap();

        assert_eq!(entry(&mut library, &id).unwrap().item.request_id, None);
    }

    #[test]
    fn an_entry_not_there_is_named_and_the_history_clears_whole() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(&mut library, "a", None, now());
        write(&mut library, "b", None, now());

        assert!(
            matches!(entry(&mut library, "missing"), Err(StorageError::HttpItemNotFound(id)) if id == "missing")
        );
        assert!(matches!(
            delete(&mut library, "missing"),
            Err(StorageError::HttpItemNotFound(_))
        ));
        assert_eq!(clear(&mut library).unwrap(), 2);
        assert_eq!(count(&mut library).unwrap(), 0);
    }

    /// ⚠️ In the clear, a reader of the raw file would read « a DELETE answered 401 at 14:02 »:
    /// the method, the status, the URL and the name are sealed with the rest.
    #[test]
    fn a_send_is_sealed_but_for_its_instant() {
        let mut library = crate::db::open_in_memory().unwrap();
        write(&mut library, "Delete the order", None, now());

        let (summary, sealed): (String, String) = http_history::table
            .select((http_history::summary, http_history::record))
            .first(library.db())
            .unwrap();

        for clear in ["DELETE", "Delete", "401", "api.shop.test", "orders"] {
            assert!(
                !summary.contains(clear) && !sealed.contains(clear),
                "{clear} in the clear"
            );
        }
    }

    /// What does not read is named by its field rather than skipped.
    #[test]
    fn an_entry_that_does_not_read_is_named_by_its_field() {
        let mut library = crate::db::open_in_memory().unwrap();
        let id = write(&mut library, "a", None, now());
        let garbage = library.vault().seal("not json").unwrap();

        diesel::update(http_history::table.find(&id))
            .set(http_history::record.eq(&garbage))
            .execute(library.db())
            .unwrap();
        assert!(matches!(
            entry(&mut library, &id),
            Err(StorageError::CorruptRow {
                field: "record",
                ..
            })
        ));
        diesel::update(http_history::table.find(&id))
            .set(http_history::summary.eq(&garbage))
            .execute(library.db())
            .unwrap();
        assert!(matches!(
            list(&mut library),
            Err(StorageError::CorruptRow {
                field: "summary",
                ..
            })
        ));
        let readable = seal_json(library.vault(), &summary("a")).unwrap();
        diesel::update(http_history::table.find(&id))
            .set((
                http_history::summary.eq(readable),
                http_history::sent_at.eq("not a date"),
            ))
            .execute(library.db())
            .unwrap();
        assert!(matches!(
            list(&mut library),
            Err(StorageError::CorruptRow {
                field: "sentAt",
                ..
            })
        ));
    }
}
