use std::path::{Path, PathBuf};

use super::App;
use crate::{current_step, server};

/// The person's own files, and what they answer to the system's file dialogs: no driver reaches the
/// dialog itself.
pub struct Files<'a>(pub(super) &'a mut App);

impl Files<'_> {
    /// Puts a file among the person's own.
    pub fn put(&mut self, name: &str, bytes: &[u8]) {
        std::fs::write(self.path(name), bytes).expect("the person's file is written");
    }

    /// Puts a picture of one pixel, a PNG, among the person's own files.
    pub fn put_picture(&mut self, name: &str) {
        self.put(name, server::PIXEL);
    }

    /// Puts a file among the person's own: its path, as a script writes it.
    pub fn put_apart(&mut self, name: &str, bytes: &[u8]) -> String {
        self.put(name, bytes);
        self.path(name).display().to_string().replace('\\', "/")
    }

    /// Answers this file to the dialogs from now on: the one to read, or the one to write.
    pub fn answer(&mut self, name: &str) {
        let path = self.path(name).display().to_string();
        std::fs::write(answer(self.0.room.path()), path).expect("the dialog's answer is written");
    }

    /// A file was written, and its bytes are what `holds` accepts.
    pub fn expect(&mut self, name: &str, holds: impl Fn(&[u8]) -> bool, says: &str) {
        let path = self.path(name);
        self.0.until(says, |_| std::fs::read(&path).is_ok_and(|bytes| holds(&bytes)));
    }

    /// No file was written there.
    pub fn expect_none(&mut self, name: &str, says: &str) {
        assert!(!self.path(name).exists(), "« {} »: {says}", current_step());
    }

    /// A file was written, the same as another.
    pub fn expect_same(&mut self, name: &str, as_name: &str, says: &str) {
        let wanted = std::fs::read(self.path(as_name)).expect("the other file is read");
        self.expect(name, |bytes| bytes == wanted, says);
    }

    /// What a file holds, once it is written.
    pub(super) fn read(&mut self, name: &str, says: &str) -> Vec<u8> {
        let path = self.path(name);
        self.0
            .seen(says, |_| std::fs::read(&path).ok().filter(|bytes| !bytes.is_empty()))
    }

    /// Where a file of the person's own is.
    fn path(&self, name: &str) -> PathBuf {
        self.0.room.path().join("files").join(name)
    }
}

/// Writes over the pages of the one library's database, its header left: a file SQLite opens, and
/// refuses to read.
pub(super) fn damage_library(profile: &Path) {
    let libraries = std::fs::read_dir(profile.join("libraries")).expect("the profile has a library");
    let library = libraries.flatten().next().expect("the profile has a library");
    let database = library.path().join(format!("{}.sqlite3", brand::SLUG));
    let mut bytes = std::fs::read(&database).expect("the database is read");
    bytes[100..].fill(0x5a);
    std::fs::write(&database, bytes).expect("the damaged database is written");
}

/// Where the dialogs read their answer.
pub(super) fn answer(room: &Path) -> PathBuf {
    room.join("dialog-answer.txt")
}
