//! A `preferences.json`, as the reference wrote it: one flat object of keys under the slug
//! (`<slug>.theme`), each a string. Two of them: the application's, in the profile, and the open
//! library's, in its directory, for `notes.*`.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use serde_json::Value;

/// Every key the file held, those this version does not know included: they are written back
/// as they were.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preferences(BTreeMap<String, Value>);

impl Preferences {
    /// An empty set for a file that is not there or does not read: the defaults are a fine
    /// answer to either.
    pub fn read(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else {
            return Self::default();
        };
        serde_json::from_str(&text)
            .map(Self)
            .inspect_err(|error| log::warn!("A preferences file is unreadable: {error}"))
            .unwrap_or_default()
    }

    /// Staged then renamed: a crash halfway leaves the previous file, never half of one.
    pub fn write(&self, file: &Path) -> io::Result<()> {
        if let Some(directory) = file.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let staged = file.with_extension("json.part");
        std::fs::write(&staged, serde_json::to_vec_pretty(&self.0)?)?;
        std::fs::rename(&staged, file)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(&stored(key)).and_then(Value::as_str)
    }

    /// How many keys the two do not say alike, one of them alone having it included.
    pub fn differences(&self, other: &Self) -> u32 {
        let keys: BTreeSet<&String> = self.0.keys().chain(other.0.keys()).collect();
        let differing = keys.into_iter().filter(|key| self.0.get(*key) != other.0.get(*key));
        u32::try_from(differing.count()).unwrap_or(u32::MAX)
    }

    pub fn remove(&mut self, key: &str) {
        self.0.remove(&stored(key));
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.0.insert(stored(key), Value::String(value.to_string()));
    }
}

/// A key as the file holds it, under the application's slug (`<slug>.theme`, D36): the code
/// names it without.
fn stored(key: &str) -> String {
    format!("{}.{key}", brand::SLUG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_this_version_does_not_know_survives_a_write() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("preferences.json");
        let (theme, later) = (stored("theme"), stored("later"));
        let written = serde_json::json!({ &theme: "dark", &later: { "kept": [1, 2] } });
        std::fs::write(&file, written.to_string()).unwrap();

        let mut preferences = Preferences::read(&file);
        preferences.set("theme", "light");
        preferences.write(&file).unwrap();

        let again: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(again[&theme], "light");
        assert_eq!(again[&later]["kept"][1], 2);
        assert!(!file.with_extension("json.part").exists());
    }

    #[test]
    fn a_missing_or_damaged_file_reads_as_no_preference() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("preferences.json");
        assert_eq!(Preferences::read(&file), Preferences::default());

        std::fs::write(&file, "{ half").unwrap();
        assert_eq!(Preferences::read(&file), Preferences::default());
    }

    #[test]
    fn only_a_text_is_the_value_of_a_key() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("preferences.json");
        let written =
            serde_json::json!({ stored("a"): "x", stored("b"): 3, stored("c"): null, stored("d"): true });
        std::fs::write(&file, written.to_string()).unwrap();
        let preferences = Preferences::read(&file);

        assert_eq!(
            ["a", "b", "c", "d", "e"].map(|key| preferences.get(key)),
            [Some("x"), None, None, None, None]
        );
    }

    #[test]
    fn what_two_files_say_otherwise_is_counted() {
        let of = |pairs: &[(&str, &str)]| {
            let mut preferences = Preferences::default();
            for (key, value) in pairs {
                preferences.set(key, value);
            }
            preferences
        };
        let here = of(&[("a", "1"), ("b", "2")]);

        assert_eq!(here.differences(&here), 0);
        assert_eq!(here.differences(&of(&[("a", "1"), ("b", "x")])), 1);
        assert_eq!(here.differences(&of(&[("a", "1"), ("b", "2"), ("c", "3")])), 1);
    }

    #[test]
    fn a_key_removed_is_written_no_more() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("nested").join("preferences.json");
        let mut preferences = Preferences::default();
        preferences.set("a", "1");
        preferences.set("b", "2");
        preferences.remove("a");
        preferences.write(&file).unwrap();

        let mut expected = Preferences::default();
        expected.set("b", "2");
        assert_eq!(Preferences::read(&file), expected);
    }
}
