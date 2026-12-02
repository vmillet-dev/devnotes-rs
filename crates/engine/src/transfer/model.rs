//! The format reuses the domain types: a field added to `Note` is exported without anyone
//! thinking about it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Write};
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::attachments::model::Attachment;
use crate::error::{StorageError, ValidationError};
use crate::folders::model::Folder;
use crate::notes::checklist;
use crate::notes::drawing;
use crate::notes::kind::NoteKind;
use crate::notes::language::Language;
use crate::notes::model::Note;
use crate::notes::priority::Priority;
use crate::spaces::model::Space;

/// Bumped when a file written today would stop being readable. An added enum variant does not
/// bump it: the file still parses, and [`read_bundle`] brings the unknown value down to the
/// default rather than refusing a whole file over one note.
pub const FORMAT_VERSION: u32 = 1;

/// What an export takes.
#[derive(Debug, Clone)]
pub enum ExportScope {
    Library,
    Space {
        space_id: String,
    },
    /// A selection: the ids the canvas had ticked.
    Notes {
        ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    pub spaces: Vec<Space>,
    /// The folders actually cited, like the spaces. `default`, so a file from before folders
    /// still reads without a version bump. No geometry: `Folder` carries none, so a board from
    /// elsewhere cannot land on top of yours.
    #[serde(default)]
    pub folders: Vec<Folder>,
    pub notes: Vec<Note>,
    /// The records only: the bytes are entries of the archive, keyed by
    /// [`crate::attachments::model::stored_name`]. `default` for a `.json` export.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Copy)]
pub struct ExportReport {
    pub notes: u32,
    pub spaces: u32,
    pub folders: u32,
    /// What went into the archive; a record whose file is missing is left out.
    pub attachments: u32,
    /// Present but not opened under the library's key: left out, and said.
    pub attachments_unreadable: u32,
    /// `false` means readable by anyone who has the file: the interface says which it wrote.
    pub protected: bool,
}

impl ExportReport {
    /// What an export of no note answers: nothing written, and nothing to say it protected.
    pub fn nothing(protected: bool) -> Self {
        Self {
            notes: 0,
            spaces: 0,
            folders: 0,
            attachments: 0,
            attachments_unreadable: 0,
            protected,
        }
    }
}

/// `skipped`: notes already present or whose space is missing, so an import can be replayed.
#[derive(Debug, Clone, Copy, Default)]
pub struct ImportReport {
    pub spaces_created: u32,
    /// Matched by name inside the destination space, created when absent.
    pub folders_created: u32,
    pub notes_imported: u32,
    pub notes_skipped: u32,
    /// Brought down to the default for a `language` or `kind` this build does not know, and
    /// counted so the loss is said.
    pub notes_degraded: u32,
    pub attachments_imported: u32,
    /// Records the archive named but did not carry: the only thing that says why a thumbnail
    /// will never load.
    pub attachments_missing: u32,
}

/// A bundle read from a file, and the ids [`read_bundle`] had to degrade.
#[derive(Debug)]
pub struct IncomingBundle {
    pub bundle: Bundle,
    pub degraded: BTreeSet<String>,
}

/// The version is read off the raw JSON first: a future format may not deserialise at all.
pub fn read_bundle(json: &str) -> Result<IncomingBundle, StorageError> {
    let mut value: serde_json::Value = serde_json::from_str(json)
        .map_err(|error| StorageError::ImportFormat(error.to_string()))?;

    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_default();

    if version > u64::from(FORMAT_VERSION) {
        return Err(StorageError::ImportFormat(format!(
            "format version {version}, this version of DevNotes reads up to {FORMAT_VERSION}"
        )));
    }

    let degraded = degrade_unknown_values(&mut value);

    let bundle: Bundle = serde_json::from_value(value)
        .map_err(|error| StorageError::ImportFormat(error.to_string()))?;

    Ok(IncomingBundle { bundle, degraded })
}

/// `Note` deserialises `language`, `kind` and `priority` as closed enums, so one value from
/// a newer DevNotes would fail the whole import. This degrades it instead, as the database read
/// does (`NoteRow::open`); only the bridge stays strict.
fn degrade_unknown_values(bundle: &mut serde_json::Value) -> BTreeSet<String> {
    let mut degraded = BTreeSet::new();

    let Some(notes) = bundle
        .get_mut("notes")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return degraded;
    };

    for note in notes {
        let language = degrade_field::<Language>(note, "language");
        let kind = degrade_field::<NoteKind>(note, "kind");
        let priority = degrade_field::<Priority>(note, "priority");

        if (language || kind || priority)
            && let Some(id) = note.get("id").and_then(serde_json::Value::as_str)
        {
            degraded.insert(id.to_string());
        }
    }

    degraded
}

/// A field absent or not a string is left for serde: malformed is not newer.
fn degrade_field<T: FromStr + Default + Display>(
    note: &mut serde_json::Value,
    field: &str,
) -> bool {
    let Some(current) = note.get(field).and_then(serde_json::Value::as_str) else {
        return false;
    };

    if current.parse::<T>().is_ok() {
        return false;
    }

    note[field] = serde_json::Value::String(T::default().to_string());
    true
}

pub fn validate_path(path: &str) -> Result<(), ValidationError> {
    if path.trim().is_empty() {
        return Err(ValidationError::new("path", "no file chosen"));
    }

    Ok(())
}

/// Longer than the longest run of backticks in the content, or a note holding a Markdown block
/// would cut its own in two.
fn fence_for(content: &str) -> String {
    let longest = content.split(|c| c != '`').map(str::len).max().unwrap_or(0);

    "`".repeat(longest.max(2) + 1)
}

/// A todo list comes out as a task list, a Note as the Markdown it already is: only a snippet
/// is fenced, and an empty block pastes nowhere.
pub fn to_markdown(notes: &[Note], space_names: &BTreeMap<String, String>) -> String {
    let mut out = String::new();

    for note in notes {
        if !out.is_empty() {
            out.push('\n');
        }

        let title = if note.title.trim().is_empty() {
            "—"
        } else {
            note.title.trim()
        };
        let _ = writeln!(out, "## {title}\n");

        let mut meta: Vec<String> = Vec::new();
        if let Some(space) = space_names.get(&note.space_id) {
            meta.push(space.clone());
        }
        if !note.source.trim().is_empty() {
            meta.push(note.source.trim().to_string());
        }
        if !note.tags.is_empty() {
            meta.push(
                note.tags
                    .iter()
                    .map(|tag| format!("#{tag}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        if !meta.is_empty() {
            let _ = writeln!(out, "_{}_\n", meta.join(" · "));
        }

        match note.kind {
            NoteKind::Checklist => {
                let _ = writeln!(out, "{}", checklist::to_markdown(&note.items));
            }
            NoteKind::Note => {
                let _ = writeln!(out, "{}", note.content.trim_end());
            }
            // Its words: the scene is no text, and its pictures are not in the note.
            NoteKind::Drawing => {
                let _ = writeln!(out, "{}", drawing::words(&note.content));
            }
            // The sheet alone: its results are computed where it is read.
            NoteKind::Calc => {
                let fence = fence_for(&note.content);
                let _ = writeln!(out, "{fence}\n{}\n{fence}", note.content.trim_end());
            }
            NoteKind::Snippet => {
                let fence = fence_for(&note.content);
                let _ = writeln!(
                    out,
                    "{fence}{}\n{}\n{fence}",
                    note.language,
                    note.content.trim_end()
                );
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::notes::checklist::ChecklistItem;
    use crate::notes::fixtures::{NOW, at, note};

    fn with_id(id: &str) -> Note {
        Note {
            id: id.to_string(),
            ..note()
        }
    }

    /// A file of this version holding `notes`, each a note's JSON.
    fn file_of(notes: &[Value]) -> String {
        json!({
            "version": FORMAT_VERSION,
            "exportedAt": NOW,
            "spaces": [],
            "notes": notes,
        })
        .to_string()
    }

    fn note_json(id: &str, field: &str, value: Value) -> Value {
        let mut written = serde_json::to_value(with_id(id)).unwrap();
        written[field] = value;
        written
    }

    fn format_error(answer: Result<IncomingBundle, StorageError>) -> String {
        match answer {
            Err(StorageError::ImportFormat(message)) => message,
            other => panic!("expected a format error, got {other:?}"),
        }
    }

    #[test]
    fn a_file_of_this_version_reads_back_whole() {
        let bundle = Bundle {
            version: FORMAT_VERSION,
            exported_at: at(NOW),
            spaces: Vec::new(),
            folders: Vec::new(),
            notes: vec![with_id("a"), with_id("b")],
            attachments: Vec::new(),
        };

        let read = read_bundle(&serde_json::to_string(&bundle).unwrap()).unwrap();

        assert_eq!(read.bundle.notes, bundle.notes);
        assert!(read.degraded.is_empty());
    }

    /// No version bump for what was added since: an older file still reads.
    #[test]
    fn a_file_from_before_folders_and_attachments_reads_with_none() {
        let read = read_bundle(&file_of(&[note_json("a", "title", json!("T"))])).unwrap();

        assert!(read.bundle.folders.is_empty() && read.bundle.attachments.is_empty());
        assert_eq!(read.bundle.notes.len(), 1);
    }

    /// Read off the raw JSON first: a future format may not deserialise at all.
    #[test]
    fn a_file_from_a_newer_version_is_refused_by_its_version() {
        let newer = json!({ "version": FORMAT_VERSION + 1, "notes": "not a list" }).to_string();

        let message = format_error(read_bundle(&newer));

        assert!(
            message.contains(&format!("format version {}", FORMAT_VERSION + 1)),
            "{message}"
        );
    }

    #[test]
    fn a_file_that_is_not_a_bundle_is_refused_as_a_format() {
        for text in ["not json", "{}", r#"{"version": 1}"#] {
            assert!(
                matches!(read_bundle(text), Err(StorageError::ImportFormat(_))),
                "{text}"
            );
        }
    }

    /// One note from a newer DevNotes must not fail the whole file: its value comes down to the
    /// default, and the note is named so the loss is said.
    #[test]
    fn a_value_this_build_does_not_know_comes_down_to_the_default_and_is_counted() {
        let notes = vec![
            note_json("language", "language", json!("cobol-2099")),
            note_json("kind", "kind", json!("hologram")),
            note_json("priority", "priority", json!("yesterday")),
            note_json("known", "language", json!("sql")),
        ];

        let read = read_bundle(&file_of(&notes)).unwrap();

        let degraded: Vec<&str> = read.degraded.iter().map(String::as_str).collect();
        assert_eq!(degraded, ["kind", "language", "priority"]);
        let notes = &read.bundle.notes;
        assert_eq!(notes[0].language, Language::default());
        assert_eq!(notes[1].kind, NoteKind::default());
        assert_eq!(notes[2].priority, Priority::default());
        assert_eq!(notes[3].language.to_string(), "sql");
    }

    /// An export from before priorities carries no such key.
    #[test]
    fn a_note_without_a_priority_reads_as_having_none() {
        let mut written = note_json("a", "title", json!("T"));
        written.as_object_mut().unwrap().remove("priority");

        let read = read_bundle(&file_of(&[written])).unwrap();

        assert_eq!(read.bundle.notes[0].priority, Priority::None);
        assert!(read.degraded.is_empty());
    }

    /// Malformed is not newer: a value that is no string at all fails the file.
    #[test]
    fn a_value_that_is_not_even_a_string_is_refused_not_degraded() {
        let malformed = file_of(&[note_json("a", "language", json!(42))]);

        assert!(matches!(
            read_bundle(&malformed),
            Err(StorageError::ImportFormat(_))
        ));
    }

    #[test]
    fn an_export_or_an_import_needs_a_file() {
        assert_eq!(validate_path("  ").unwrap_err().field, "path");
        assert!(validate_path("notes.devnotes").is_ok());
    }

    #[test]
    fn an_export_of_nothing_reports_nothing_written() {
        let report = ExportReport::nothing(true);

        let counted = [
            report.notes,
            report.spaces,
            report.folders,
            report.attachments,
        ];
        assert_eq!(counted, [0; 4]);
        assert_eq!(report.attachments_unreadable, 0);
        assert!(report.protected);
    }

    /// Its space, its source and its tags say where it comes from, under its title.
    #[test]
    fn a_shared_snippet_is_its_title_where_it_comes_from_and_a_fenced_block_in_its_language() {
        let snippet = Note {
            title: " Deploy ".to_string(),
            source: "https://example.org".to_string(),
            tags: vec!["ops".to_string(), "k8s".to_string()],
            content: "kubectl apply\n\n".to_string(),
            ..note()
        };
        let spaces = BTreeMap::from([("s-1".to_string(), "Work".to_string())]);

        let shared = to_markdown(&[snippet], &spaces);

        let language = Language::Txt;
        assert_eq!(
            shared,
            format!(
                "## Deploy\n\n_Work · https://example.org · #ops #k8s_\n\n```{language}\nkubectl apply\n```\n"
            )
        );
    }

    #[test]
    fn a_note_without_a_title_or_anything_to_say_where_it_comes_from_is_headed_by_a_dash() {
        let bare = Note {
            title: "  ".to_string(),
            tags: Vec::new(),
            ..note()
        };

        let shared = to_markdown(&[bare], &BTreeMap::new());

        assert!(shared.starts_with("## —\n\n```"), "{shared}");
    }

    /// Longer than the longest run inside, or a note holding a block would cut its own in two.
    #[test]
    fn a_fence_is_longer_than_any_run_of_backticks_it_holds() {
        let cases = [
            ("plain", "```"),
            ("a `b` c", "```"),
            ("```rust\nx\n```", "````"),
            ("`````", "``````"),
        ];

        for (content, fence) in cases {
            let held = Note {
                content: content.to_string(),
                ..note()
            };
            let shared = to_markdown(&[held], &BTreeMap::new());
            let opening = shared.lines().find(|line| line.starts_with('`')).unwrap();
            assert_eq!(
                opening.trim_end_matches(char::is_alphanumeric),
                fence,
                "{content}"
            );
        }
    }

    /// A Note is the Markdown it already is, a list a task list, a sheet its lines, a drawing
    /// its words.
    #[test]
    fn each_kind_is_shared_as_what_it_reads_as() {
        let items = vec![
            ChecklistItem {
                text: "Ship".to_string(),
                done: true,
            },
            ChecklistItem {
                text: "Tell".to_string(),
                done: false,
            },
        ];
        let scene = r#"{"objects":[{"type":"textbox","text":"Login flow"}]}"#;
        let cases = [
            (
                NoteKind::Note,
                "# Plan\n\n- one\n".to_string(),
                Vec::new(),
                "# Plan\n\n- one\n",
            ),
            (
                NoteKind::Calc,
                "2 + 2\n".to_string(),
                Vec::new(),
                "```\n2 + 2\n```\n",
            ),
            (NoteKind::Drawing, scene.to_string(), Vec::new(), ""),
            (NoteKind::Checklist, String::new(), items.clone(), ""),
        ];

        for (kind, content, items, body) in cases {
            let shared = to_markdown(
                &[Note {
                    kind,
                    content: content.clone(),
                    items: items.clone(),
                    tags: Vec::new(),
                    ..note()
                }],
                &BTreeMap::new(),
            );
            let expected = match kind {
                NoteKind::Drawing => format!("{}\n", drawing::words(&content)),
                NoteKind::Checklist => format!("{}\n", checklist::to_markdown(&items)),
                _ => body.to_string(),
            };
            assert_eq!(shared, format!("## Title\n\n{expected}"), "{kind:?}");
        }
    }

    #[test]
    fn notes_are_shared_one_after_the_other_a_blank_line_apart() {
        let first = Note {
            title: "First".to_string(),
            tags: Vec::new(),
            ..note()
        };
        let second = Note {
            title: "Second".to_string(),
            ..first.clone()
        };

        let shared = to_markdown(&[first, second], &BTreeMap::new());

        assert!(shared.contains("```\n\n## Second\n"), "{shared}");
        assert_eq!(shared.matches("## ").count(), 2);
    }
}
