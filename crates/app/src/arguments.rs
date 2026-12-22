//! The command line: a profile for tests and development, an action for a desktop's shortcut.

use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Arguments {
    /// A directory holding the whole profile instead of the installed one.
    pub(crate) profile: Option<PathBuf>,
    /// A global action for the running instance (`palette`, `capture`, `new-note`, `quit`):
    /// what a shortcut of the desktop's runs, and a scenario's way to press a global key.
    pub(crate) action: Option<String>,
    /// Started again after an update that was not installed.
    pub(crate) update_failed: bool,
}

/// What is not understood is left alone: a shortcut or an autostart entry may carry more.
pub(crate) fn read(arguments: impl IntoIterator<Item = OsString>) -> Arguments {
    let mut read = Arguments::default();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        if argument == "--profile" {
            read.profile = arguments.next().map(PathBuf::from);
        } else if argument == "--action" {
            read.action = arguments.next().and_then(|name| name.into_string().ok());
        } else if argument == platform::updater::NOT_INSTALLED {
            read.update_failed = true;
        }
    }
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(arguments: &[&str]) -> Arguments {
        read(arguments.iter().map(OsString::from))
    }

    #[test]
    fn a_profile_directory_is_read_after_its_flag() {
        assert_eq!(of(&["--profile", "/tmp/run-1"]).profile, Some(PathBuf::from("/tmp/run-1")));
    }

    #[test]
    fn no_flag_is_the_installed_profile() {
        assert_eq!(of(&[]), Arguments::default());
        assert_eq!(of(&["--profile"]).profile, None);
    }

    #[test]
    fn an_action_is_read_after_its_flag() {
        assert_eq!(of(&["--action", "palette"]).action, Some("palette".to_string()));
    }

    #[test]
    fn an_update_that_was_not_installed_is_read_beside_the_profile() {
        let read = of(&["--profile", "p", platform::updater::NOT_INSTALLED]);

        assert!(read.update_failed);
        assert_eq!(read.profile, Some(PathBuf::from("p")));
        assert!(!of(&["--profile", "p"]).update_failed);
    }

    #[test]
    fn an_unknown_argument_is_left_alone() {
        assert_eq!(of(&["--minimized", "--profile", "p"]).profile, Some(PathBuf::from("p")));
    }

    #[test]
    fn both_are_read_in_any_order_and_the_last_of_each_wins() {
        let read = of(&["--action", "quit", "--profile", "a", "--profile", "b", "--action", "palette"]);

        assert_eq!(read.profile, Some(PathBuf::from("b")));
        assert_eq!(read.action.as_deref(), Some("palette"));
    }

    /// The one after a flag is its value, whatever it looks like.
    #[test]
    fn a_flag_takes_the_argument_after_it() {
        let read = of(&["--profile", "--action", "palette"]);

        assert_eq!(read.profile, Some(PathBuf::from("--action")));
        assert_eq!(read.action, None);
        assert_eq!(of(&["--action"]), Arguments::default());
    }
}
