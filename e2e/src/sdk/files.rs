use std::path::{Path, PathBuf};

use super::App;

/// The person's own files, and what they answer to the system's file dialogs: no driver reaches the
/// dialog itself.
pub struct Files<'a>(pub(super) &'a mut App);

impl Files<'_> {
    /// Puts a file among the person's own.
    pub fn put(&mut self, name: &str, bytes: &[u8]) {
        std::fs::write(self.path(name), bytes).expect("the person's file is written");
    }

    /// Answers this file to the dialogs from now on: the one to read, or the one to write.
    pub fn answer(&mut self, name: &str) {
        let path = self.path(name).display().to_string();
        std::fs::write(answer(self.0.room.path()), path).expect("the dialog's answer is written");
    }

    /// A file was written, and its bytes are what `holds` accepts.
    pub fn expect(&mut self, name: &str, says: &str, holds: impl Fn(&[u8]) -> bool) {
        let path = self.path(name);
        self.0.expect(says, |_| std::fs::read(&path).is_ok_and(|bytes| holds(&bytes)));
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

/// Where the dialogs read their answer.
pub(super) fn answer(room: &Path) -> PathBuf {
    room.join("dialog-answer.txt")
}
