//! A file that survives a power cut: written beside its place, flushed to the disk, renamed over
//! the old one, then its folder flushed so the rename itself is kept. After a cut the old file
//! or the new one is there, whole — without the flush, a renamed file can be found empty.
//!
//! ⚠️ Not for the preferences: rewritten at each change on the db queue, a flush each time
//! (30–190 ms on a CI disk) holds every job behind it, and an empty one reads as the defaults.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

use uuid::Uuid;

/// `bytes` in `path`'s place. The staged file is removed when anything fails.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let staged = beside(path);
    std::fs::write(&staged, bytes)
        .and_then(|()| replace(&staged, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&staged);
        })
}

/// `from` copied into `to`'s place, as [`write`] would.
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let staged = beside(to);
    std::fs::copy(from, &staged)
        .and_then(|_| replace(&staged, to))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&staged);
        })
}

/// `staged`, already written in full, put in `path`'s place. The caller removes it on failure.
pub(crate) fn replace(staged: &Path, path: &Path) -> io::Result<()> {
    OpenOptions::new().write(true).open(staged)?.sync_all()?;
    std::fs::rename(staged, path)?;
    #[cfg(unix)]
    sync_folder(path)?;
    Ok(())
}

fn beside(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{}.tmp", Uuid::new_v4()))
}

/// Unix wants the folder flushed for the rename to be kept; Windows keeps it in the file
/// system's journal.
#[cfg(unix)]
fn sync_folder(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => std::fs::File::open(folder)?.sync_all(),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The new bytes in the old file's place, and nothing staged left beside it.
    #[test]
    fn a_file_written_takes_the_old_one_s_place_whole() {
        let scratch = tempfile::tempdir().unwrap();
        let path = scratch.path().join("libraries.json");
        std::fs::write(&path, b"old").unwrap();

        write(&path, b"new").unwrap();

        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(names_in(scratch.path()), ["libraries.json"]);
    }

    #[test]
    fn a_file_copied_takes_the_old_one_s_place_and_leaves_its_source() {
        let scratch = tempfile::tempdir().unwrap();
        let (from, to) = (scratch.path().join("from"), scratch.path().join("to"));
        std::fs::write(&from, b"bytes").unwrap();
        std::fs::write(&to, b"old").unwrap();

        copy(&from, &to).unwrap();

        assert_eq!(std::fs::read(&to).unwrap(), b"bytes");
        assert_eq!(std::fs::read(&from).unwrap(), b"bytes");
        assert_eq!(names_in(scratch.path()), ["from", "to"]);
    }

    /// A staged file left behind is a stray copy of what was being written — a key file, an
    /// export — beside the person's own files.
    #[test]
    fn nothing_staged_is_left_when_a_write_or_a_copy_fails() {
        let scratch = tempfile::tempdir().unwrap();
        let occupied = scratch.path().join("occupied");
        std::fs::create_dir_all(occupied.join("inside")).unwrap();
        let source = scratch.path().join("source");
        std::fs::write(&source, b"bytes").unwrap();

        let written = write(&occupied, b"bytes");
        let copied = copy(&source, &occupied);
        let from_nothing = copy(&scratch.path().join("missing"), &scratch.path().join("to"));

        assert!(written.is_err() && copied.is_err() && from_nothing.is_err());
        assert_eq!(names_in(scratch.path()), ["occupied", "source"]);
    }
}
