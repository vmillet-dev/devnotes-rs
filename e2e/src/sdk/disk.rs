use std::io;
use std::path::{Path, PathBuf};

use super::App;
use crate::current_step;

/// What the application leaves on the disk: its profile, read from outside, as anyone holding the
/// machine would read it.
pub struct Disk<'a>(pub(super) &'a mut App);

/// The library's database, which a scan that read nothing would never meet.
const DATABASE: &str = concat!(brand::slug!(), ".sqlite3");

impl Disk<'_> {
    /// No file of the profile says any of these words, in what it holds or in its name. Read while
    /// The application is closed or at its gate, when every file can be read: one that cannot
    /// fails.
    pub fn expect_nowhere(&mut self, words: &[&str], says: &str) {
        let profile = self.0.profile().to_owned();
        let step = current_step();
        let files = files_under(&profile).unwrap_or_else(|error| panic!("« {step} »: {says} — {error}"));
        let read_a_database = files.iter().any(|file| file.file_name().is_some_and(|name| name == DATABASE));
        assert!(read_a_database, "« {step} »: {says} — the profile holds no database to read");
        for file in &files {
            let bytes = std::fs::read(file).unwrap_or_else(|error| {
                panic!("« {step} »: {says} — {} cannot be read: {error}", file.display())
            });
            if let Some(word) = words.iter().find(|word| says_word(&profile, file, &bytes, word)) {
                panic!("« {step} »: {says} — {} says « {word} »", file.display());
            }
        }
    }

    /// A file of the profile says this word, once the application has written it. What SQLite holds
    /// while The application runs is not read.
    pub fn expect_somewhere(&mut self, word: &str, says: &str) {
        let profile = self.0.profile().to_owned();
        self.0.until(says, |_| {
            let files = files_under(&profile).unwrap_or_default();
            files
                .iter()
                .any(|file| std::fs::read(file).is_ok_and(|bytes| says_word(&profile, file, &bytes, word)))
        });
    }

    /// The log holds lines below a warning: the e2e flavour files every level its build lets
    /// through, so that a failed journey leaves what led to it.
    pub fn expect_debug_in_log(&mut self, says: &str) {
        let logs = self.0.profile().join("logs");
        self.0.until(says, |_| {
            let files = files_under(&logs).unwrap_or_default();
            files
                .iter()
                .any(|file| std::fs::read_to_string(file).is_ok_and(|log| log.contains(" DEBUG [")))
        });
    }
}

/// Whether a file says a word, in its bytes or in its path under the profile.
fn says_word(profile: &Path, file: &Path, bytes: &[u8], word: &str) -> bool {
    let name = file.strip_prefix(profile).unwrap_or(file).to_string_lossy();
    name.contains(word) || bytes.windows(word.len()).any(|window| window == word.as_bytes())
}

/// Every file under a folder, at any depth.
fn files_under(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.push(path);
            }
        }
    }
    Ok(files)
}
