//! The copies on disk: taking one, listing them, putting one back, and rewrapping their keys.

use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeDelta, Utc};
use diesel::prelude::*;
use diesel::sql_types::Text;

use crate::db::Library;
use crate::error::{FileContext, StorageError};
use crate::layout::{self, ATTACHMENTS, BACKUPS, DATABASE_SIDECARS, KEY_FILE, REPLACED};
use crate::vault::key::{Cost, Vault};

/// Enough to reach past the launch that went wrong without becoming a second library.
pub(crate) const KEEP: usize = 3;

/// At most one a day: five launches in an hour would rotate every older copy out.
const MIN_AGE: TimeDelta = TimeDelta::hours(24);

fn taken_at(entry: &Path) -> Option<DateTime<Utc>> {
    layout::parse_stamp(entry.file_name()?.to_str()?)
}

/// The copies on disk, newest first.
fn existing(directory: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };

    let mut taken: Vec<(DateTime<Utc>, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter_map(|path| taken_at(&path).map(|at| (at, path)))
        .collect();

    taken.sort_by_key(|(at, _)| std::cmp::Reverse(*at));

    taken.into_iter().map(|(_, path)| path).collect()
}

/// Takes one if the newest is older than a day. One dated after `now` was taken under a wrong
/// clock: it holds no other off.
///
/// ⚠️ The key file travels with the database: without `vault.json` the copy is a sealed file
/// nobody can ever open. The attachments are linked as they are, sealed under that same key.
pub(crate) fn rotate(
    library: &Path,
    connection: &mut Library,
    now: DateTime<Utc>,
) -> Result<Option<PathBuf>, StorageError> {
    let directory = library.join(BACKUPS);
    let newest = existing(&directory)
        .iter()
        .filter_map(|copy| taken_at(copy))
        .find(|at| *at <= now);

    if newest.is_some_and(|at| now.signed_duration_since(at) < MIN_AGE) {
        return Ok(None);
    }

    let target = directory.join(layout::stamp(now));
    std::fs::create_dir_all(&target).context(target.display())?;

    let copy = target.join(layout::DATABASE);
    diesel::sql_query("VACUUM INTO ?")
        .bind::<Text, _>(copy.to_string_lossy().to_string())
        .execute(connection.db())
        .map_err(|error| {
            // A half-written copy would be the newest, and hold the next rotation off.
            let _ = std::fs::remove_dir_all(&target);
            StorageError::File(format!("{}: {error}", copy.display()))
        })?;

    std::fs::copy(library.join(KEY_FILE), target.join(KEY_FILE)).map_err(|error| {
        let _ = std::fs::remove_dir_all(&target);
        StorageError::File(format!("{KEY_FILE}: {error}"))
    })?;

    link_files(&library.join(ATTACHMENTS), &target.join(ATTACHMENTS)).map_err(|error| {
        let _ = std::fs::remove_dir_all(&target);
        StorageError::File(format!("{ATTACHMENTS}: {error}"))
    })?;

    Ok(Some(target))
}

/// Keeps the newest [`KEEP`]; one dated after `now` is the first to go. ⚠️ While the library is
/// `damaged` the oldest stays, in place of the third: each launch copies the damage, and three
/// days of them would let go of the last copy taken before it.
pub(crate) fn prune(library: &Path, now: DateTime<Utc>, damaged: bool) {
    let mut copies = existing(&library.join(BACKUPS));
    copies.sort_by_key(|copy| taken_at(copy) > Some(now));
    let oldest = copies.iter().rfind(|copy| taken_at(copy) <= Some(now)).cloned();
    let spared = oldest.filter(|_| damaged);
    let kept = if spared.is_some() { KEEP - 1 } else { KEEP };

    for old in copies.into_iter().skip(kept).filter(|copy| Some(copy) != spared.as_ref()) {
        // Best effort: a copy that resists deletion is not worth failing a launch over.
        let _ = std::fs::remove_dir_all(old);
    }
}

/// Hard links, copied only where the file system refuses one: an attachment is never rewritten
/// — a new one is a new id — and a purge only unlinks, so every copy shares the same bytes.
///
/// ⚠️ A name already there is left alone: it is the same attachment, often the very same file,
/// and copying over it would truncate the source being read. `attachments/` is flat.
fn link_files(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    let Ok(entries) = std::fs::read_dir(from) else {
        return Ok(());
    };
    for entry in entries {
        let path = entry?.path();
        let Some(name) = path.file_name().filter(|_| path.is_file()) else {
            continue;
        };
        let target = to.join(name);
        match std::fs::hard_link(&path, &target) {
            Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
                std::fs::copy(&path, &target)?;
            }
            _ => {}
        }
    }

    Ok(())
}

/// One copy, as the interface lists it.
#[derive(Debug, Clone)]
pub struct Backup {
    /// The folder's name, which is its stamp, and what a restore asks for.
    pub id: String,
    pub taken_at: DateTime<Utc>,
    /// The database alone: the attachments are shared with the library and the other copies.
    pub bytes: u64,
    /// Whether the key file travelled with it: without one, restoring loses the library.
    pub openable: bool,
}

fn describe(copy: &Path) -> Option<Backup> {
    let at = taken_at(copy)?;
    let database = copy.join(layout::DATABASE);
    let bytes = std::fs::metadata(&database).map_or(0, |meta| meta.len());

    Some(Backup {
        id: copy.file_name()?.to_str()?.to_string(),
        taken_at: at,
        bytes,
        openable: database.is_file() && copy.join(KEY_FILE).is_file(),
    })
}

/// The copies that exist, newest first.
pub(crate) fn list(library: &Path) -> Vec<Backup> {
    existing(&library.join(BACKUPS))
        .iter()
        .filter_map(|copy| describe(copy))
        .collect()
}

/// The copy `id`, which has all it takes to be opened.
pub(crate) fn openable(library: &Path, id: &str) -> Result<PathBuf, StorageError> {
    // ⚠️ Matched against the listing, never joined: the id comes from the front end, and
    // `../2026-01-01_00-00-00` joins to a path outside `backups/` that still parses as a stamp.
    let copy = existing(&library.join(BACKUPS))
        .into_iter()
        .find(|path| path.file_name().and_then(std::ffi::OsStr::to_str) == Some(id))
        .ok_or_else(|| StorageError::BackupNotFound(id.to_string()))?;

    if !copy.join(layout::DATABASE).is_file() || !copy.join(KEY_FILE).is_file() {
        return Err(StorageError::BackupUnopenable(id.to_string()));
    }

    Ok(copy)
}

/// Puts a copy back in place of the live library, and answers where the live one went.
///
/// Moved aside into `replaced/`, never deleted, and `vault.json` with it: the copy brings its
/// own, and a database and a key from two wrappings open nothing. `attachments/` goes too, and
/// the copy's is linked back: an attachment added since is kept aside, not lost.
pub(crate) fn replace(library: &Path, id: &str, now: DateTime<Utc>) -> Result<PathBuf, StorageError> {
    let copy = openable(library, id)?;

    let aside = library.join(REPLACED).join(layout::stamp(now));
    std::fs::create_dir_all(&aside).context(aside.display())?;

    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for name in [layout::DATABASE, KEY_FILE] {
        let from = library.join(name);
        let to = aside.join(name);
        if let Err(error) = std::fs::rename(&from, &to) {
            return Err(put_back(&moved, &aside, format!("{}: {error}", from.display())));
        }
        moved.push((from, to));
    }
    // Absent is the ordinary case for all three: a clean shutdown leaves no sidecar, and a
    // library may hold no attachment at all.
    for name in DATABASE_SIDECARS.into_iter().chain([ATTACHMENTS]) {
        let (from, to) = (library.join(name), aside.join(name));
        if std::fs::rename(&from, &to).is_ok() {
            moved.push((from, to));
        }
    }

    copy_back(&copy, library).map_err(|error| put_back(&moved, &aside, error))?;

    Ok(aside)
}

fn copy_back(copy: &Path, library: &Path) -> Result<(), String> {
    for name in [layout::DATABASE, KEY_FILE] {
        crate::durable::copy(&copy.join(name), &library.join(name))
            .map_err(|error| format!("{name}: {error}"))?;
    }

    link_files(&copy.join(ATTACHMENTS), &library.join(ATTACHMENTS))
        .map_err(|error| format!("{ATTACHMENTS}: {error}"))
}

/// What was set aside goes back where it was: a failed restore must never leave no library at all.
/// ⚠️ What cannot go back — a file another program holds — stays aside, the only one there is, and
/// the answer says where.
fn put_back(moved: &[(PathBuf, PathBuf)], aside: &Path, error: String) -> StorageError {
    let mut left = false;
    for (from, to) in moved {
        let _ = if from.is_dir() { std::fs::remove_dir_all(from) } else { std::fs::remove_file(from) };
        left |= std::fs::rename(to, from).is_err();
    }
    if left {
        return StorageError::LeftAside { path: aside.display().to_string(), error };
    }
    let _ = std::fs::remove_dir(aside);
    StorageError::File(error)
}

/// What [`rewrap`] managed. `left` is counted rather than failed: a locked backup must not
/// block the revocation at the moment it is asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Rewrapped {
    pub(crate) done: usize,
    pub(crate) left: usize,
}

/// Rewraps every retained copy's key file under the new phrase.
///
/// ⚠️ What makes a new passphrase revoke anything: `backups/` sits inside the profile, and each
/// copy's key file still wraps the one master key under a retired phrase. Written from the key
/// it is given, so every retired phrase goes, not only the last. `damaged/` has no key file of
/// its own (`recovery::set_aside` leaves `vault.json` in place).
pub(crate) fn rewrap(library: &Path, vault: &Vault, passphrase: &str, cost: Cost) -> Rewrapped {
    let mut tally = Rewrapped::default();

    for copy in existing(&library.join(BACKUPS)) {
        let path = copy.join(KEY_FILE);
        if !path.is_file() {
            continue;
        }

        // Staged and renamed by `write_wrapped`: a half-written key file is a backup lost.
        match crate::vault::file::write_wrapped(&path, vault, passphrase, cost) {
            Ok(()) => tally.done += 1,
            Err(error) => {
                log::warn!("{}: still opens with the old passphrase: {error}", path.display());
                tally.left += 1;
            }
        }
    }

    tally
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::notes::store as notes;
    use crate::spaces::store as spaces;
    use crate::vault::file;

    const PHRASE: &str = "a passphrase";

    fn at(offset_hours: i64) -> DateTime<Utc> {
        db::iso8601::parse("2026-07-25T09:00:00.000Z").unwrap() + TimeDelta::hours(offset_hours)
    }

    fn draft(space_id: &str, title: &str) -> crate::notes::model::NoteDraft {
        crate::notes::model::NoteDraft {
            space_id: space_id.to_string(),
            folder_id: None,
            title: title.to_string(),
            language: crate::notes::language::Language::Txt,
            content: "psql -h prod".to_string(),
            source: String::new(),
            tags: Vec::new(),
            pinned: false,
            lifecycle: crate::notes::model::NoteLifecycle::Permanent,
            kind: crate::notes::kind::NoteKind::Snippet,
            priority: crate::notes::priority::Priority::None,
            items: Vec::new(),
        }
    }

    /// A library on disk as a real one is: its key file beside it, one note, one attachment.
    fn library(directory: &Path) -> (Library, String) {
        let vault = file::create(directory, PHRASE, Cost::FOR_TESTS).unwrap();
        let mut connection = db::open(&directory.join(layout::DATABASE), vault).unwrap();
        let space = spaces::create(&mut connection, "Work").unwrap().id;
        let note = notes::create(&mut connection, draft(&space, "Kept"), at(0)).unwrap().id;
        std::fs::create_dir_all(directory.join(ATTACHMENTS)).unwrap();
        std::fs::write(directory.join(ATTACHMENTS).join("a-1.png"), b"png").unwrap();

        (connection, note)
    }

    fn titles_in(directory: &Path, passphrase: &str) -> Vec<String> {
        let vault = file::unlock(directory, passphrase).unwrap();
        let mut copy = db::open(&directory.join(layout::DATABASE), vault).unwrap();
        let read = notes::all(&mut copy, None).unwrap();
        read.into_iter().map(|note| note.title).collect()
    }

    fn ids(directory: &Path) -> Vec<String> {
        list(directory).into_iter().map(|backup| backup.id).collect()
    }

    /// A copy that cannot be opened is no backup: its key file travels, its attachments too.
    #[test]
    fn a_copy_opens_on_its_own_with_the_notes_and_the_attachments() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());

        let target = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();

        assert_eq!(target, scratch.path().join(BACKUPS).join(layout::stamp(at(0))));
        assert_eq!(titles_in(&target, PHRASE), ["Kept"]);
        assert_eq!(std::fs::read(target.join(ATTACHMENTS).join("a-1.png")).unwrap(), b"png");
    }

    /// One file under two names: the copy costs no disk, and a purge in the library only
    /// unlinks, leaving the copy whole.
    #[test]
    fn a_copy_links_the_attachments_rather_than_copying_them() {
        use std::io::Write;

        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let target = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();
        let live = scratch.path().join(ATTACHMENTS).join("a-1.png");
        let copied = target.join(ATTACHMENTS).join("a-1.png");

        let mut through_the_library = std::fs::OpenOptions::new().append(true).open(&live).unwrap();
        through_the_library.write_all(b", once").unwrap();
        drop(through_the_library);
        std::fs::remove_file(&live).unwrap();

        assert_eq!(std::fs::read(&copied).unwrap(), b"png, once");
    }

    /// `attachments/` is flat: a folder found in it is no attachment, and fails nothing.
    #[test]
    fn a_folder_inside_the_attachments_is_passed_over() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        std::fs::create_dir_all(scratch.path().join(ATTACHMENTS).join("stray")).unwrap();

        let target = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();

        assert!(target.join(ATTACHMENTS).join("a-1.png").is_file());
        assert!(!target.join(ATTACHMENTS).join("stray").exists());
    }

    /// A library with no attachment folder yet, and a copy taken before it had one.
    #[test]
    fn a_library_without_an_attachments_folder_is_copied_and_put_back() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        std::fs::remove_dir_all(scratch.path().join(ATTACHMENTS)).unwrap();
        rotate(scratch.path(), &mut connection, at(0)).unwrap();
        drop(connection);

        replace(scratch.path(), &layout::stamp(at(0)), at(1)).unwrap();

        assert_eq!(titles_in(scratch.path(), PHRASE), ["Kept"]);
    }

    /// ⚠️ A failed restore must never leave no library at all: what was set aside goes back,
    /// directories included, over whatever half of the copy had landed. Private: nothing
    /// public can fail once the attachments have moved, the copy's files being checked first.
    #[test]
    fn putting_back_undoes_a_half_finished_restore() {
        let scratch = tempfile::tempdir().unwrap();
        let directory = scratch.path();
        std::fs::create_dir_all(directory.join(ATTACHMENTS)).unwrap();
        std::fs::write(directory.join(ATTACHMENTS).join("a-1.png"), b"live").unwrap();
        std::fs::write(directory.join(KEY_FILE), b"live key").unwrap();
        let aside = directory.join(REPLACED).join(layout::stamp(at(0)));
        std::fs::create_dir_all(&aside).unwrap();
        let mut moved = Vec::new();
        for name in [KEY_FILE, ATTACHMENTS] {
            std::fs::rename(directory.join(name), aside.join(name)).unwrap();
            moved.push((directory.join(name), aside.join(name)));
        }
        std::fs::write(directory.join(KEY_FILE), b"half copied").unwrap();
        std::fs::create_dir_all(directory.join(ATTACHMENTS)).unwrap();
        std::fs::write(directory.join(ATTACHMENTS).join("from-the-copy.png"), b"half").unwrap();

        let answer = put_back(&moved, &aside, "disk full".to_string());

        assert!(matches!(answer, StorageError::File(error) if error == "disk full"));
        assert_eq!(std::fs::read(directory.join(KEY_FILE)).unwrap(), b"live key");
        assert!(directory.join(ATTACHMENTS).join("a-1.png").is_file());
        assert!(!directory.join(ATTACHMENTS).join("from-the-copy.png").exists());
        assert!(!aside.exists());
    }

    /// Here its place is gone; on Windows, a program holds the file. It was erased with the folder
    /// it had been set aside in, the only copy of what the day had written.
    #[test]
    fn what_cannot_be_put_back_stays_aside_and_the_answer_says_where() {
        let scratch = tempfile::tempdir().unwrap();
        let directory = scratch.path();
        let aside = directory.join(REPLACED).join(layout::stamp(at(0)));
        std::fs::create_dir_all(&aside).unwrap();
        std::fs::write(aside.join(KEY_FILE), b"live key").unwrap();
        std::fs::write(aside.join(layout::DATABASE), b"live").unwrap();
        let held = directory.join("gone").join(layout::DATABASE);
        let moved = [(held, aside.join(layout::DATABASE)), (directory.join(KEY_FILE), aside.join(KEY_FILE))];

        let answer = put_back(&moved, &aside, "disk full".to_string());

        let said = aside.display().to_string();
        assert!(matches!(answer, StorageError::LeftAside { path, .. } if path == said));
        assert_eq!(std::fs::read(aside.join(layout::DATABASE)).unwrap(), b"live");
        assert_eq!(std::fs::read(directory.join(KEY_FILE)).unwrap(), b"live key");
    }

    /// The database is already aside when the key file cannot follow it.
    #[test]
    fn a_restore_that_fails_leaves_the_library_where_it_was() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        rotate(scratch.path(), &mut connection, at(0)).unwrap();
        drop(connection);
        let taken = scratch.path().join(REPLACED).join(layout::stamp(at(1))).join(KEY_FILE);
        std::fs::create_dir_all(taken.join("already there")).unwrap();

        let refused = replace(scratch.path(), &layout::stamp(at(0)), at(1));

        assert!(matches!(refused, Err(StorageError::File(_))), "{refused:?}");
        assert_eq!(titles_in(scratch.path(), PHRASE), ["Kept"]);
    }

    /// A half-written copy would be the newest, and hold the next rotation off.
    #[test]
    fn a_copy_that_cannot_take_the_key_file_leaves_nothing_behind() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let (key, moved) = (scratch.path().join(KEY_FILE), scratch.path().join("moved"));
        std::fs::rename(&key, &moved).unwrap();

        let failed = rotate(scratch.path(), &mut connection, at(0));
        std::fs::rename(&moved, &key).unwrap();
        let retried = rotate(scratch.path(), &mut connection, at(1)).unwrap();

        assert!(matches!(failed, Err(StorageError::File(_))));
        assert_eq!(retried, Some(scratch.path().join(BACKUPS).join(layout::stamp(at(1)))));
        assert_eq!(list(scratch.path()).len(), 1);
    }

    /// The newest for good, it held every other off until its date came, and nothing said so.
    #[test]
    fn a_copy_dated_after_now_holds_none_off_and_goes_first() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let in_a_year = 365 * 24;
        rotate(scratch.path(), &mut connection, at(in_a_year)).unwrap();

        for day in [0, 24, 48] {
            assert!(rotate(scratch.path(), &mut connection, at(day)).unwrap().is_some(), "hour {day}");
            assert!(rotate(scratch.path(), &mut connection, at(day + 1)).unwrap().is_none(), "once a day");
            prune(scratch.path(), at(day), false);
        }

        assert_eq!(ids(scratch.path()), [at(48), at(24), at(0)].map(layout::stamp));
    }

    /// Five launches in an hour must not rotate every older copy out.
    #[test]
    fn a_copy_is_taken_at_most_once_a_day() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        rotate(scratch.path(), &mut connection, at(0)).unwrap();

        let soon = rotate(scratch.path(), &mut connection, at(23)).unwrap();
        let next_day = rotate(scratch.path(), &mut connection, at(24)).unwrap();

        assert_eq!(soon, None);
        assert!(next_day.is_some());
        assert_eq!(list(scratch.path()).len(), 2);
    }

    /// Enough to reach past the launch that went wrong without becoming a second library.
    #[test]
    fn three_copies_are_kept_newest_first() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());

        for day in 0..5 {
            rotate(scratch.path(), &mut connection, at(24 * day)).unwrap();
            prune(scratch.path(), at(24 * day), false);
        }

        let kept: Vec<String> = [4, 3, 2].iter().map(|day| layout::stamp(at(24 * day))).collect();
        assert_eq!(ids(scratch.path()), kept);
    }

    /// Damaged from the fourth day on: the oldest copy is one taken before.
    #[test]
    fn the_copy_taken_before_the_damage_stays_while_the_library_is_damaged() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());

        for day in 0..9 {
            rotate(scratch.path(), &mut connection, at(24 * day)).unwrap();
            prune(scratch.path(), at(24 * day), day > 2);
        }

        let kept: Vec<String> = [8, 7, 0].iter().map(|day| layout::stamp(at(24 * day))).collect();
        assert_eq!(ids(scratch.path()), kept);
    }

    /// Whether the key file travelled says whether a restore can open it; the database alone is
    /// weighed, the attachments being shared.
    #[test]
    fn a_copy_is_listed_with_its_size_and_whether_it_opens() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let whole = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();
        let keyless = rotate(scratch.path(), &mut connection, at(48)).unwrap().unwrap();
        std::fs::remove_file(keyless.join(KEY_FILE)).unwrap();
        std::fs::create_dir_all(scratch.path().join(BACKUPS).join("not a stamp")).unwrap();

        let listed = list(scratch.path());

        let shown: Vec<(&str, bool)> =
            listed.iter().map(|backup| (backup.id.as_str(), backup.openable)).collect();
        let (whole_id, keyless_id) = (layout::stamp(at(0)), layout::stamp(at(48)));
        assert_eq!(shown, [(keyless_id.as_str(), false), (whole_id.as_str(), true)]);
        assert_eq!(listed[1].taken_at, at(0));
        let size = std::fs::metadata(whole.join(layout::DATABASE)).unwrap().len();
        assert_eq!(listed[1].bytes, size);
    }

    /// Moved aside, never deleted, its key file with it; an attachment added since kept aside.
    #[test]
    fn a_copy_put_back_sets_the_live_library_aside_whole() {
        let scratch = tempfile::tempdir().unwrap();
        let library_at = scratch.path();
        let (mut connection, _) = library(library_at);
        rotate(library_at, &mut connection, at(0)).unwrap();
        let space = spaces::list(&mut connection).unwrap()[0].id.clone();
        notes::create(&mut connection, draft(&space, "Since"), at(1)).unwrap();
        std::fs::write(library_at.join(ATTACHMENTS).join("a-2.png"), b"new").unwrap();
        drop(connection);

        let aside = replace(library_at, &layout::stamp(at(0)), at(2)).unwrap();

        assert_eq!(aside, library_at.join(REPLACED).join(layout::stamp(at(2))));
        assert_eq!(titles_in(library_at, PHRASE), ["Kept"]);
        let mut set_aside = titles_in(&aside, PHRASE);
        set_aside.sort();
        assert_eq!(set_aside, ["Kept", "Since"]);
        assert!(aside.join(ATTACHMENTS).join("a-2.png").is_file());
        assert!(!library_at.join(ATTACHMENTS).join("a-2.png").exists());
        assert!(library_at.join(ATTACHMENTS).join("a-1.png").is_file());
    }

    #[test]
    fn a_copy_not_there_or_without_its_key_is_not_put_back() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let copy = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();
        std::fs::remove_file(copy.join(KEY_FILE)).unwrap();
        drop(connection);

        let missing = replace(scratch.path(), "missing", at(1));
        let keyless = replace(scratch.path(), &layout::stamp(at(0)), at(1));

        assert!(matches!(missing, Err(StorageError::BackupNotFound(id)) if id == "missing"));
        assert!(matches!(keyless, Err(StorageError::BackupUnopenable(_))));
        assert!(!scratch.path().join(REPLACED).exists());
        assert_eq!(titles_in(scratch.path(), PHRASE), ["Kept"]);
    }

    /// ⚠️ The id comes from the front end, and `../<stamp>` still parses as a stamp.
    #[test]
    fn a_copy_is_found_by_its_listing_never_by_a_path() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let copy = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();
        drop(connection);
        let stamp = layout::stamp(at(0));
        let outside = scratch.path().join(&stamp);
        std::fs::create_dir_all(&outside).unwrap();
        for name in [layout::DATABASE, KEY_FILE] {
            std::fs::copy(copy.join(name), outside.join(name)).unwrap();
        }

        let refused = replace(scratch.path(), &format!("../{stamp}"), at(1));

        assert!(matches!(refused, Err(StorageError::BackupNotFound(_))));
        assert!(!scratch.path().join(REPLACED).exists());
    }

    /// ⚠️ A restore that cannot finish must never leave no library at all.
    #[test]
    fn a_restore_that_cannot_set_the_live_key_aside_leaves_the_library_where_it_was() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        rotate(scratch.path(), &mut connection, at(0)).unwrap();
        drop(connection);
        let database = std::fs::read(scratch.path().join(layout::DATABASE)).unwrap();
        std::fs::rename(scratch.path().join(KEY_FILE), scratch.path().join("moved")).unwrap();

        let failed = replace(scratch.path(), &layout::stamp(at(0)), at(1));

        assert!(matches!(failed, Err(StorageError::File(_))));
        assert_eq!(std::fs::read(scratch.path().join(layout::DATABASE)).unwrap(), database);
        assert!(!scratch.path().join(REPLACED).join(layout::stamp(at(1))).exists());
    }

    /// ⚠️ What makes a new phrase revoke anything: every retained copy's key file is rewrapped
    /// from the key, so one wrapped under an older phrase goes too; a copy without one is
    /// passed over.
    #[test]
    fn a_new_phrase_reaches_every_copy_s_key_file() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let first = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();
        let keyless = rotate(scratch.path(), &mut connection, at(48)).unwrap().unwrap();
        std::fs::remove_file(keyless.join(KEY_FILE)).unwrap();
        let vault = file::unlock(scratch.path(), PHRASE).unwrap();
        file::write_wrapped(&first.join(KEY_FILE), &vault, "an older one", Cost::FOR_TESTS).unwrap();

        let tally = rewrap(scratch.path(), &vault, "the next passphrase", Cost::FOR_TESTS);

        assert_eq!(tally, Rewrapped { done: 1, left: 0 });
        assert!(matches!(file::unlock(&first, "an older one"), Err(StorageError::WrongPassphrase)));
        assert_eq!(titles_in(&first, "the next passphrase"), ["Kept"]);
        assert!(!keyless.join(KEY_FILE).exists());
    }

    /// Counted rather than failed: a key file that cannot be rewritten must not block the
    /// revocation at the moment it is asked for.
    #[test]
    fn a_key_file_that_cannot_be_rewritten_is_counted_as_left() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut connection, _) = library(scratch.path());
        let copy = rotate(scratch.path(), &mut connection, at(0)).unwrap().unwrap();
        let vault = file::unlock(scratch.path(), PHRASE).unwrap();
        let refused = Cost { memory_kib: 0, passes: 0, lanes: 0 };

        let tally = rewrap(scratch.path(), &vault, "the next passphrase", refused);

        assert_eq!(tally, Rewrapped { done: 0, left: 1 });
        assert_eq!(titles_in(&copy, PHRASE), ["Kept"]);
    }

    /// ⚠️ A name already there is the same attachment, often the very same file: copying over
    /// it would truncate the source being read.
    #[test]
    fn linking_onto_a_name_already_there_leaves_both_whole() {
        let scratch = tempfile::tempdir().unwrap();
        let (from, into) = (scratch.path().join("from"), scratch.path().join("into"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join("a-1.png"), b"the bytes").unwrap();

        link_files(&from, &into).unwrap();
        link_files(&from, &into).unwrap();

        assert_eq!(std::fs::read(into.join("a-1.png")).unwrap(), b"the bytes");
        assert_eq!(std::fs::read(from.join("a-1.png")).unwrap(), b"the bytes");
    }
}
