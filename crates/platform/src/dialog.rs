//! Choosing a file to read, or where to write one. An end-to-end scenario cannot reach the
//! system's dialog, so the `e2e` flavour answers the path the scenario wrote down instead.

mod system;

use std::path::PathBuf;
use std::sync::Arc;

pub trait FileDialog {
    /// A file to read: `None` when the person cancelled.
    fn open(&self) -> Option<PathBuf>;
    /// A file to read among those of `extensions`.
    fn open_of(&self, _extensions: &[&str]) -> Option<PathBuf> {
        self.open()
    }
    /// Where to write a file proposed as `name`: `None` when the person cancelled.
    fn save(&self, name: &str) -> Option<PathBuf>;
}

/// What the screens ask: the system's dialog, or in the `e2e` flavour the scenario's.
/// `on_missing` hears a desktop with no dialog to show, which otherwise reads as a cancel.
pub fn system(on_missing: impl Fn() + Send + Sync + 'static) -> Arc<dyn FileDialog + Send + Sync> {
    #[cfg(feature = "e2e")]
    if let Some(written) = from_scenario() {
        return Arc::new(written);
    }
    system::system(on_missing)
}

/// Says `words` under `title` until the person closes it: what a process about to end has left
/// to say. Nothing in the `e2e` flavour, where no one would close it.
pub fn stopped(title: &str, words: &str) {
    if cfg!(feature = "e2e") {
        return;
    }
    system::stopped(title, words);
}

/// Answers every question like a cancel: tests that ask none.
pub struct NoDialog;

impl FileDialog for NoDialog {
    fn open(&self) -> Option<PathBuf> {
        None
    }

    fn save(&self, _name: &str) -> Option<PathBuf> {
        None
    }
}

/// Answers one path to whatever is asked: a test's file.
pub struct Fixed(pub PathBuf);

impl FileDialog for Fixed {
    fn open(&self) -> Option<PathBuf> {
        Some(self.0.clone())
    }

    fn save(&self, _name: &str) -> Option<PathBuf> {
        Some(self.0.clone())
    }
}

/// Where a scenario names the file it writes a dialog's answer in: a path, and a cancel when it
/// holds none.
pub const E2E_DIALOG: &str = "DEVNOTES_E2E_DIALOG";

/// Answers the path written in a file, read again at each question.
#[cfg(feature = "e2e")]
pub struct Written(PathBuf);

#[cfg(feature = "e2e")]
impl FileDialog for Written {
    fn open(&self) -> Option<PathBuf> {
        let path = std::fs::read_to_string(&self.0).ok()?;
        (!path.is_empty()).then(|| PathBuf::from(path))
    }

    fn save(&self, _name: &str) -> Option<PathBuf> {
        self.open()
    }
}

/// The `e2e` flavour's dialog, when the scenario answers it.
#[cfg(feature = "e2e")]
pub fn from_scenario() -> Option<Written> {
    std::env::var_os(E2E_DIALOG).map(|file| Written(PathBuf::from(file)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_dialog_answers_its_path_to_both_questions() {
        let dialog = Fixed(PathBuf::from("export.devnotes"));

        assert_eq!(dialog.open(), Some(PathBuf::from("export.devnotes")));
        assert_eq!(dialog.save("notes.devnotes"), Some(PathBuf::from("export.devnotes")));
    }

    #[test]
    fn a_dialog_that_filters_nothing_opens_as_any() {
        let dialog = Fixed(PathBuf::from("a.json"));

        assert_eq!(dialog.open_of(&["json"]), Some(PathBuf::from("a.json")));
    }

    #[test]
    fn no_dialog_reads_as_a_cancel() {
        assert_eq!(NoDialog.open(), None);
        assert_eq!(NoDialog.open_of(&["json"]), None);
        assert_eq!(NoDialog.save("a.json"), None);
    }
}
