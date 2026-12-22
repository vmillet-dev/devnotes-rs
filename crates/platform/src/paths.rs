//! Where the application reads and writes, resolved once at launch.

use std::io;
use std::path::{Path, PathBuf};

/// The installed profile, named after the packages' identifier (D36). Until 1.0.0 it was the
/// identifier with `.dev`, kept apart from the Angular application (D16).
pub const DEFAULT_PROFILE: &str = brand::IDENTIFIER;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locations {
    /// The registry, `libraries/` and the application's `preferences.json`.
    pub profile: PathBuf,
    pub logs: PathBuf,
    /// The window's size and place, a file of its own.
    pub window: PathBuf,
}

impl Locations {
    /// The installed layout of `identifier`: roaming data on Windows, the XDG directories on
    /// Linux. `None` when the system names no home for them.
    pub fn installed(identifier: &str) -> Option<Self> {
        Some(Self {
            profile: dirs::data_dir()?.join(identifier),
            logs: dirs::data_local_dir()?.join(identifier).join("logs"),
            window: dirs::config_dir()?.join(identifier).join(WINDOW_FILE),
        })
    }

    /// Everything inside `directory`, the `--profile` of tests and development: nothing of a
    /// run is written anywhere else.
    pub fn inside(directory: PathBuf) -> Self {
        Self { logs: directory.join("logs"), window: directory.join(WINDOW_FILE), profile: directory }
    }
}

const WINDOW_FILE: &str = "window.json";

/// Closes the profile to the machine's other accounts: the libraries are sealed, but not the copy
/// an attachment is opened from, nor the names beside them.
#[cfg(unix)]
pub fn keep_private(profile: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(profile, std::fs::Permissions::from_mode(0o700))
}

/// Windows opens a user's folder to that user alone.
#[cfg(not(unix))]
pub fn keep_private(_profile: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_directory_holds_every_file_of_the_run() {
        let directory = PathBuf::from("run");

        let locations = Locations::inside(directory.clone());

        assert_eq!(locations.profile, directory);
        assert!(locations.logs.starts_with(&directory));
        assert!(locations.window.starts_with(&directory));
    }

    #[cfg(unix)]
    #[test]
    fn a_profile_open_to_every_account_is_closed_to_the_others() {
        use std::os::unix::fs::PermissionsExt;

        let profile = tempfile::tempdir().unwrap();
        let mode = || std::fs::metadata(profile.path()).unwrap().permissions().mode() & 0o777;
        std::fs::set_permissions(profile.path(), std::fs::Permissions::from_mode(0o755)).unwrap();

        keep_private(profile.path()).unwrap();

        assert_eq!(mode(), 0o700);
        assert!(keep_private(&profile.path().join("gone")).is_err());
    }

    #[test]
    fn the_installed_profile_is_named_by_its_identifier() {
        let Some(locations) = Locations::installed(DEFAULT_PROFILE) else {
            return;
        };

        assert!(locations.profile.ends_with(DEFAULT_PROFILE));
        assert!(locations.logs.ends_with(Path::new(DEFAULT_PROFILE).join("logs")));
        assert!(locations.window.ends_with(Path::new(DEFAULT_PROFILE).join(WINDOW_FILE)));
    }
}
