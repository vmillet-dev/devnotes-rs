//! The registry of libraries on disk, beside them: which exist, where, and which is open.
//! Every rule takes the profile's path rather than an `AppHandle`, which a unit test cannot build.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{FileContext, StorageError};
use crate::layout::{DATABASE, KEY_FILE, LIBRARIES, LIBRARY_DIRECTORIES, LIBRARY_FILES, REGISTRY};

/// One library, as the interface lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    pub id: String,
    pub name: String,
    /// Relative to the profile, so a profile copied to another machine still resolves.
    pub directory: String,
    pub created_at: DateTime<Utc>,
}

/// What the File menu draws: the libraries, and which of them is open.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registry {
    pub libraries: Vec<LibraryEntry>,
    pub open: Option<String>,
}

impl Registry {
    fn entry(&self, id: &str) -> Option<&LibraryEntry> {
        self.libraries.iter().find(|entry| entry.id == id)
    }

    /// One is always open once anything exists: the gate asks for a library's passphrase,
    /// and a registry with nothing open would need a screen of its own.
    fn opened(&self) -> Option<&LibraryEntry> {
        self.open
            .as_deref()
            .and_then(|id| self.entry(id))
            .or_else(|| self.libraries.first())
    }
}

fn directory_of(profile: &Path, entry: &LibraryEntry) -> PathBuf {
    profile.join(&entry.directory)
}

/// Whether a library has ever been written to this directory.
fn holds_a_library(directory: &Path) -> bool {
    directory.join(DATABASE).is_file() || directory.join(KEY_FILE).is_file()
}

/// Moves a library that predates the registry into a directory of its own.
///
/// Best effort, file by file, and never fatal: whatever stays behind, the next launch moves.
/// The key file and the attachments travel too — without them the copy opens for nobody, and
/// the startup sweep deletes every picture as an orphan.
fn gather(profile: &Path, into: &Path) {
    for name in LIBRARY_FILES {
        let _ = std::fs::rename(profile.join(name), into.join(name));
    }

    for name in LIBRARY_DIRECTORIES {
        let from = profile.join(name);
        if from.is_dir() {
            let _ = std::fs::rename(&from, into.join(name));
        }
    }
}

/// `None` for a file that is there and does not read: never taken for an absent one, which a
/// first launch would write over.
fn read(profile: &Path) -> Option<Registry> {
    match std::fs::read_to_string(profile.join(REGISTRY)) {
        Ok(raw) => serde_json::from_str(&raw).ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Registry::default()),
        Err(_) => None,
    }
}

/// An unreadable registry moved aside, as it was, and the list made again from the folders
/// under `libraries/` that hold one. Their names were in the file: they come back unnamed.
fn rebuilt(profile: &Path) -> Registry {
    let aside = format!(
        "{REGISTRY}.unreadable-{}",
        Utc::now().format("%Y%m%d-%H%M%S")
    );
    if let Err(error) = std::fs::rename(profile.join(REGISTRY), profile.join(&aside)) {
        log::warn!("The unreadable registry was not set aside: {error}");
    }
    let mut libraries: Vec<LibraryEntry> = std::fs::read_dir(profile.join(LIBRARIES))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|folder| holds_a_library(&folder.path()))
        .filter_map(|folder| {
            let id = folder.file_name().into_string().ok()?;
            let created_at = folder
                .metadata()
                .and_then(|metadata| metadata.created())
                .map_or_else(|_| Utc::now(), DateTime::<Utc>::from);
            Some(LibraryEntry {
                directory: format!("{LIBRARIES}/{id}"),
                id,
                name: String::new(),
                created_at,
            })
        })
        .collect();
    libraries.sort_by_key(|entry| entry.created_at);
    let registry = Registry {
        open: libraries.first().map(|entry| entry.id.clone()),
        libraries,
    };
    if !registry.libraries.is_empty() {
        let _ = write(profile, &registry);
    }
    registry
}

/// Durable: a registry naming no libraries leaves every one of them on disk with nothing
/// pointing at them.
fn write(profile: &Path, registry: &Registry) -> Result<(), StorageError> {
    let target = profile.join(REGISTRY);
    let raw = serde_json::to_string_pretty(registry).context(REGISTRY)?;

    crate::durable::write(&target, raw.as_bytes()).context(target.display())
}

/// The registry as it stands, adopting what is already on disk the first time.
///
/// Gathering a library from before the registry is the migration. Takes a path rather than the
/// engine, like every rule below: a unit test builds a folder, not an engine.
pub(crate) fn registry_in(profile: &Path) -> Registry {
    let mut registry = read(profile).unwrap_or_else(|| rebuilt(profile));

    if registry.libraries.is_empty() {
        let entry = fresh(String::new());
        let directory = directory_of(profile, &entry);

        if std::fs::create_dir_all(&directory).is_ok() {
            // A virgin profile has nothing to move: its first library is created in place.
            if holds_a_library(profile) {
                gather(profile, &directory);
            }

            registry.open = Some(entry.id.clone());
            registry.libraries.push(entry);
            let _ = write(profile, &registry);
        }
    }

    if registry.open.is_none() {
        registry.open = registry.libraries.first().map(|entry| entry.id.clone());
    }

    registry
}

/// A library in a directory of its own, named after nothing but a fresh id.
fn fresh(name: String) -> LibraryEntry {
    let id = uuid::Uuid::new_v4().to_string();

    LibraryEntry {
        directory: format!("{LIBRARIES}/{id}"),
        id,
        name,
        created_at: Utc::now(),
    }
}

/// Public for the benchmark that says what an open library saves by not calling it.
pub fn open_directory_in(profile: &Path) -> Result<PathBuf, StorageError> {
    let registry = registry_in(profile);
    let Some(entry) = registry.opened() else {
        return Ok(profile.to_path_buf());
    };

    let directory = directory_of(profile, entry);
    std::fs::create_dir_all(&directory).context(directory.display())?;

    Ok(directory)
}

/// Adds one to the registry, with a directory of its own.
///
/// Only the directory: a library is born when its passphrase is chosen, by `create_vault`,
/// the path a first launch takes too.
pub(crate) fn create_in(profile: &Path, name: &str) -> Result<LibraryEntry, StorageError> {
    let mut registry = registry_in(profile);
    let entry = fresh(name.trim().to_string());

    let directory = directory_of(profile, &entry);
    std::fs::create_dir_all(&directory).context(directory.display())?;

    registry.libraries.push(entry.clone());
    write(profile, &registry)?;

    Ok(entry)
}

/// Points the registry at another library. Closing the connection is the command's part.
pub(crate) fn point_at(profile: &Path, id: &str) -> Result<(), StorageError> {
    let mut registry = registry_in(profile);
    if registry.entry(id).is_none() {
        return Err(StorageError::LibraryNotFound(id.to_string()));
    }

    registry.open = Some(id.to_string());
    write(profile, &registry)
}

pub(crate) fn rename_in(profile: &Path, id: &str, name: &str) -> Result<(), StorageError> {
    let mut registry = registry_in(profile);
    let Some(entry) = registry.libraries.iter_mut().find(|entry| entry.id == id) else {
        return Err(StorageError::LibraryNotFound(id.to_string()));
    };

    entry.name = name.trim().to_string();
    write(profile, &registry)
}

/// Erases a library and everything in it.
///
/// Never the last one: the gate would have nothing to offer. The registry is written first,
/// so a directory that resists deletion is left unlisted rather than listed and broken.
pub(crate) fn delete_in(profile: &Path, id: &str) -> Result<(), StorageError> {
    let mut registry = registry_in(profile);
    let Some(entry) = registry.entry(id).cloned() else {
        return Err(StorageError::LibraryNotFound(id.to_string()));
    };
    if registry.libraries.len() <= 1 {
        return Err(StorageError::LastLibrary);
    }

    registry.libraries.retain(|each| each.id != id);
    if registry.open.as_deref() == Some(id) {
        registry.open = registry.libraries.first().map(|first| first.id.clone());
    }
    write(profile, &registry)?;

    std::fs::remove_dir_all(directory_of(profile, &entry)).context(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn ids(registry: &Registry) -> Vec<&str> {
        registry
            .libraries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect()
    }

    /// A first launch: one unnamed library, open, in a folder of its own, written down.
    #[test]
    fn a_virgin_profile_gets_one_library_in_a_folder_of_its_own_and_open() {
        let profile = profile();

        let registry = registry_in(profile.path());

        assert_eq!(registry.libraries.len(), 1);
        let entry = &registry.libraries[0];
        assert_eq!(entry.name, "");
        assert_eq!(entry.directory, format!("{LIBRARIES}/{}", entry.id));
        assert!(profile.path().join(&entry.directory).is_dir());
        assert_eq!(registry.open.as_deref(), Some(entry.id.as_str()));
        assert_eq!(ids(&registry_in(profile.path())), ids(&registry));
    }

    /// The migration: everything `layout` declares moves into its own folder — without the key
    /// file it opens for nobody, without the attachments every picture is swept as an orphan —
    /// and the application's preferences stay with the person.
    #[test]
    fn a_library_from_before_the_registry_is_gathered_into_its_own_folder_once() {
        let profile = profile();
        for name in LIBRARY_FILES {
            std::fs::write(profile.path().join(name), name.as_bytes()).unwrap();
        }
        for name in LIBRARY_DIRECTORIES {
            std::fs::create_dir_all(profile.path().join(name)).unwrap();
        }
        std::fs::write(profile.path().join(crate::layout::PREFERENCES), b"{}").unwrap();

        let registry = registry_in(profile.path());

        let folder = profile.path().join(&registry.libraries[0].directory);
        for name in LIBRARY_FILES.iter().chain(LIBRARY_DIRECTORIES.iter()) {
            assert!(folder.join(name).exists(), "{name} did not arrive");
            assert!(!profile.path().join(name).exists(), "{name} stayed behind");
        }
        assert!(profile.path().join(crate::layout::PREFERENCES).is_file());
        std::fs::write(profile.path().join(DATABASE), b"later").unwrap();
        registry_in(profile.path());
        assert!(
            profile.path().join(DATABASE).is_file(),
            "gathered a second time"
        );
    }

    /// Never taken for an absent file, which a first launch would write over: set aside as it
    /// was, and the list made again from the folders that hold a library, unnamed.
    #[test]
    fn an_unreadable_registry_is_set_aside_and_rebuilt_from_the_folders_that_hold_a_library() {
        let profile = profile();
        let kept = create_in(profile.path(), "Work").unwrap();
        std::fs::write(profile.path().join(&kept.directory).join(KEY_FILE), b"key").unwrap();
        let empty = create_in(profile.path(), "Empty").unwrap();
        std::fs::write(profile.path().join(REGISTRY), b"{ not json").unwrap();

        let registry = registry_in(profile.path());

        assert_eq!(ids(&registry), [kept.id.as_str()]);
        assert_eq!(registry.libraries[0].name, "");
        assert_eq!(registry.open.as_deref(), Some(kept.id.as_str()));
        let aside = std::fs::read_dir(profile.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("libraries.json.unreadable-")
            });
        assert!(aside);
        assert!(
            profile.path().join(&empty.directory).is_dir(),
            "a folder is never deleted here"
        );
    }

    /// A registry the system refuses to read is no absent one either.
    #[test]
    fn a_registry_that_cannot_be_read_at_all_is_rebuilt_too() {
        let profile = profile();
        let kept = create_in(profile.path(), "Work").unwrap();
        std::fs::write(profile.path().join(&kept.directory).join(KEY_FILE), b"key").unwrap();
        std::fs::remove_file(profile.path().join(REGISTRY)).unwrap();
        std::fs::create_dir(profile.path().join(REGISTRY)).unwrap();

        let registry = registry_in(profile.path());

        assert_eq!(ids(&registry), [kept.id.as_str()]);
    }

    /// Where no folder can be made for a library, the profile itself holds it, as before the
    /// registry: the gate still has somewhere to look.
    #[test]
    fn a_profile_where_no_library_folder_can_be_made_keeps_its_library_in_place() {
        let profile = profile();
        std::fs::write(profile.path().join(LIBRARIES), b"not a folder").unwrap();

        let directory = open_directory_in(profile.path()).unwrap();

        assert_eq!(directory, profile.path());
    }

    /// One is always open once anything exists: the gate asks for a library's passphrase.
    #[test]
    fn a_registry_naming_no_open_library_or_one_gone_opens_the_first() {
        let profile = profile();
        let first = registry_in(profile.path()).libraries[0].id.clone();
        create_in(profile.path(), "Second").unwrap();
        for open in [None, Some("gone".to_string())] {
            let mut registry = registry_in(profile.path());
            registry.open = open;
            write(profile.path(), &registry).unwrap();

            let directory = open_directory_in(profile.path()).unwrap();

            assert_eq!(directory, profile.path().join(LIBRARIES).join(&first));
        }
    }

    /// Added closed: opening it is a second, deliberate gesture.
    #[test]
    fn a_library_is_added_trimmed_in_a_folder_of_its_own_and_left_closed() {
        let profile = profile();
        let first = registry_in(profile.path()).open;

        let added = create_in(profile.path(), "  Personal ").unwrap();

        let registry = registry_in(profile.path());
        assert_eq!(added.name, "Personal");
        assert!(profile.path().join(&added.directory).is_dir());
        assert_eq!(registry.libraries.last(), Some(&added));
        assert_eq!(registry.open, first);
    }

    #[test]
    fn a_library_is_opened_and_renamed_trimmed_by_its_id() {
        let profile = profile();
        let added = create_in(profile.path(), "Personal").unwrap();

        point_at(profile.path(), &added.id).unwrap();
        rename_in(profile.path(), &added.id, " Home ").unwrap();

        let registry = registry_in(profile.path());
        assert_eq!(registry.open.as_deref(), Some(added.id.as_str()));
        assert_eq!(registry.entry(&added.id).unwrap().name, "Home");
        assert_eq!(
            open_directory_in(profile.path()).unwrap(),
            profile.path().join(&added.directory)
        );
    }

    #[test]
    fn a_library_not_listed_is_answered_by_name() {
        let profile = profile();

        for answer in [
            point_at(profile.path(), "missing"),
            rename_in(profile.path(), "missing", "x"),
            delete_in(profile.path(), "missing"),
        ] {
            assert!(matches!(answer, Err(StorageError::LibraryNotFound(id)) if id == "missing"));
        }
    }

    /// Erased with everything in it; the open one gone, the first is opened instead.
    #[test]
    fn a_library_deleted_leaves_the_list_and_the_disk() {
        let profile = profile();
        let first = registry_in(profile.path()).libraries[0].clone();
        let second = create_in(profile.path(), "Second").unwrap();
        point_at(profile.path(), &second.id).unwrap();

        delete_in(profile.path(), &second.id).unwrap();

        let registry = registry_in(profile.path());
        assert_eq!(ids(&registry), [first.id.as_str()]);
        assert_eq!(registry.open.as_deref(), Some(first.id.as_str()));
        assert!(!profile.path().join(&second.directory).exists());
    }

    /// The gate would have nothing to offer.
    #[test]
    fn the_last_library_is_never_deleted() {
        let profile = profile();
        let only = registry_in(profile.path()).libraries[0].clone();

        assert!(matches!(
            delete_in(profile.path(), &only.id),
            Err(StorageError::LastLibrary)
        ));
        assert!(profile.path().join(&only.directory).is_dir());
    }
}
