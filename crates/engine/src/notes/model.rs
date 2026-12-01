//! ⚠️ `rename_all` and `tag = "kind"` are load-bearing: without them serde emits
//! `space_id` and `{"Expires":{…}}`, which the front end cannot read back.

use std::borrow::Cow;
use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use super::calc::{self, CalcCardLine};
use super::checklist::{self, ChecklistItem};
use super::drawing;
use super::kind::NoteKind;
use super::language::{self, Language};
use super::markdown;
use super::placeholder::{self, Placeholder};
use super::priority::Priority;
use super::view::SearchHit;
use crate::folders::model::NoteFolder;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub space_id: String,
    /// The folder travels with an export; where its zone sits must never join this model,
    /// which `transfer::Bundle` deserialises.
    #[serde(default)]
    pub folder_id: Option<String>,
    pub title: String,
    pub language: Language,
    pub content: String,
    /// Breadcrumb, e.g. "API Gateway / Auth". Can be empty.
    pub source: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub lifecycle: NoteLifecycle,
    /// `default`: `transfer::Bundle` deserialises `Note`, and export files from before todo
    /// lists carry no such key.
    #[serde(default)]
    pub kind: NoteKind,
    /// Set by `set_priority` alone, which leaves `updated_at` alone: triaging is not editing.
    #[serde(default)]
    pub priority: Priority,
    /// A checklist has these instead of `content`.
    #[serde(default)]
    pub items: Vec<ChecklistItem>,
    /// Written by `set_placeholder_values` alone, which leaves `updated_at` alone.
    #[serde(default)]
    pub placeholder_values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NoteLifecycle {
    Permanent,
    Expires { at: DateTime<Utc> },
}

#[derive(Debug, Clone)]
pub struct NoteDraft {
    pub space_id: String,
    /// Set by the two places that file a new note: the board and the inside of a folder.
    pub folder_id: Option<String>,
    pub title: String,
    pub language: Language,
    pub content: String,
    pub source: String,
    pub tags: Vec<String>,
    pub pinned: bool,
    pub lifecycle: NoteLifecycle,
    pub kind: NoteKind,
    pub priority: Priority,
    pub items: Vec<ChecklistItem>,
}

/// One seeded note, and which of the seeded folders it lands in.
///
/// An index into the folders the same command creates, which have no id yet. `None` stays
/// loose, which the first launch shows on purpose.
#[derive(Debug, Clone)]
pub struct SampleNote {
    pub folder: Option<u32>,
    pub draft: NoteDraft,
}

/// A field set to `None` stays unchanged.
#[derive(Debug, Clone, Default)]
pub struct NotePatch {
    pub space_id: Option<String>,
    pub title: Option<String>,
    pub language: Option<Language>,
    pub content: Option<String>,
    pub source: Option<String>,
    pub tags: Option<Vec<String>>,
    pub pinned: Option<bool>,
    pub lifecycle: Option<NoteLifecycle>,
    pub kind: Option<NoteKind>,
    /// Replaces the whole list, like `tags`: a position is all the identity an item has.
    pub items: Option<Vec<ChecklistItem>>,
    /// A Dessin's two pictures, taken as it is saved; written beside the body, not in it.
    pub pictures: Option<drawing::DrawingPictures>,
}

impl NoteDraft {
    /// Only a snippet is read for a language: a checklist has no body, and a Note's is prose.
    pub fn into_note(self, id: String, now: DateTime<Utc>) -> Note {
        let language = if self.kind.has_language() {
            language::for_draft(&self)
        } else {
            Language::default()
        };
        let tags = normalize_tags(&self.tags);
        let items = checklist::normalize_items(&self.items);

        Note {
            id,
            space_id: self.space_id,
            folder_id: self.folder_id,
            title: self.title,
            language,
            content: self.content,
            source: self.source,
            tags,
            pinned: self.pinned,
            created_at: now,
            updated_at: now,
            lifecycle: self.lifecycle,
            kind: self.kind,
            priority: self.priority,
            items,
            placeholder_values: BTreeMap::new(),
        }
    }
}

impl NotePatch {
    /// Does not check that `space_id` exists: persistence does, before calling. ⚠️ Detects a
    /// language for a snippet's first content alone: a Note is prose, and a paste of code into
    /// one asks `detect_language` before it is written.
    pub fn apply(&self, note: &mut Note, now: DateTime<Utc>) {
        let before = note.clone();
        let detected = if self.kind.unwrap_or(note.kind).has_language() {
            language::after_patch(note, self)
        } else {
            None
        };

        if let Some(space_id) = &self.space_id {
            // A folder belongs to one space: a chip the space switcher cannot reach is worse
            // than none.
            if *space_id != note.space_id {
                note.folder_id = None;
            }
            note.space_id.clone_from(space_id);
        }
        if let Some(title) = &self.title {
            note.title.clone_from(title);
        }
        if let Some(language) = self.language {
            note.language = language;
        }
        if let Some(content) = &self.content {
            note.content.clone_from(content);
        }
        if let Some(source) = &self.source {
            note.source.clone_from(source);
        }
        if let Some(pinned) = self.pinned {
            note.pinned = pinned;
        }
        if let Some(tags) = &self.tags {
            note.tags = normalize_tags(tags);
        }
        if let Some(lifecycle) = &self.lifecycle {
            note.lifecycle = lifecycle.clone();
        }
        if let Some(kind) = self.kind {
            note.kind = kind;
        }
        if let Some(items) = &self.items {
            note.items = checklist::normalize_items(items);
        }
        if let Some(language) = detected {
            note.language = language;
        }
        if !note.kind.has_language() {
            note.language = Language::default();
        }

        // A field written back as it was, like the body an editor sends on closing, is no edit.
        if *note != before {
            note.updated_at = now;
        }
    }
}

const EXPIRING_SOON: TimeDelta = TimeDelta::days(3);

/// The decision, not the rendering: the dated variants carry a date and not a label,
/// so "4 min ago" ages on screen without a round trip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteFooter {
    Source {
        value: String,
    },
    Expiry {
        at: DateTime<Utc>,
    },
    /// Since the last edit.
    Age {
        at: DateTime<Utc>,
    },
    /// Since the note was made: the age, when the list is sorted by creation.
    Created {
        at: DateTime<Utc>,
    },
}

/// `flatten`: the front end has a single note type.
#[derive(Debug, Clone)]
pub struct DisplayNote {
    pub note: Note,
    pub footer: NoteFooter,
    pub expiring_soon: bool,
    /// The list is derived from the text; the values are persisted.
    pub placeholders: Vec<Placeholder>,
    /// Filled in afterwards by whoever holds a connection: `decorate` reads no database.
    pub attachment_count: u32,
    /// Resolved in a pass of its own, like [`Self::attachment_count`]: the front end
    /// never joins a `folder_id` against a list it happens to hold.
    pub folder: Option<NoteFolder>,
    /// What copying yields when that is not the content, so `checklist::to_markdown` stays
    /// the only place the `- [x] ` syntax exists.
    pub copy_text: Option<String>,
    /// Filled in afterwards by `view::build`; `None` outside a search, and for a note
    /// found by its own title.
    pub search_hit: Option<SearchHit>,
    /// `content` holds only its first lines: a list sends previews, `get_note` the body.
    pub truncated: bool,
    /// A Note's lines as its card draws them, cut like `content`; empty for the other kinds
    /// and outside a list.
    pub outline: Vec<OutlineLine>,
    /// A Calcul note's last lines that gave something, read from the whole sheet before it is
    /// cut; empty for the other kinds and outside a list.
    pub calc: Vec<CalcCardLine>,
}

/// One line of a Note as a card draws it, read from its Markdown by `notes::markdown`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutlineLine {
    Heading {
        text: String,
    },
    Text {
        text: String,
    },
    /// `marker` is `•` or the item's number.
    Item {
        text: String,
        depth: u32,
        marker: String,
    },
    Task {
        text: String,
        depth: u32,
        done: bool,
    },
    /// A code block, its lines as written.
    Code {
        text: String,
    },
}

impl OutlineLine {
    /// The line as a search quotes it: its marker spelled out, `☐`/`☑` for a task.
    pub(crate) fn plain(&self) -> String {
        let indent = |depth: &u32| "  ".repeat(usize::try_from(*depth).unwrap_or(0));
        match self {
            Self::Heading { text } | Self::Text { text } | Self::Code { text } => text.clone(),
            Self::Item {
                text,
                depth,
                marker,
            } => format!("{}{marker} {text}", indent(depth)),
            Self::Task { text, depth, done } => {
                format!("{}{} {text}", indent(depth), if *done { '☑' } else { '☐' })
            }
        }
    }

    fn text_mut(&mut self) -> &mut String {
        match self {
            Self::Heading { text }
            | Self::Text { text }
            | Self::Code { text }
            | Self::Item { text, .. }
            | Self::Task { text, .. } => text,
        }
    }
}

/// A Note shown a slide at a time, as `notes::markdown::present` cuts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presentation {
    /// Each slide's Markdown, as the body holds it: the slide is drawn by the rich editor.
    pub slides: Vec<String>,
    /// The headings, each under the one above it.
    pub map: Vec<MapNode>,
}

/// A heading of the Note in its mind map, with the slide it is on and the headings under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapNode {
    pub text: String,
    pub slide: u32,
    pub children: Vec<MapNode>,
}

impl std::ops::Deref for DisplayNote {
    type Target = Note;

    fn deref(&self) -> &Self::Target {
        &self.note
    }
}

/// What a card shows of a body, and so all a list sends of one.
pub const PREVIEW_LINES: usize = 5;

/// Lines alone are no bound: a minified file is one line of a megabyte.
pub const PREVIEW_CHARS: usize = 1_000;

impl DisplayNote {
    /// The age a list sorted by creation shows: a deadline or a source keeps its place.
    pub fn dated_by_creation(&mut self) {
        if matches!(self.footer, NoteFooter::Age { .. }) {
            self.footer = NoteFooter::Created {
                at: self.note.created_at,
            };
        }
    }

    /// ⚠️ After everything that reads the body — the fields, the search excerpt — and only
    /// on what goes into a list: a note cut here must never reach the editor.
    pub fn cut_to_preview(&mut self, today: NaiveDate) {
        // Its body is a scene, of which a card draws nothing: the card asks for its picture.
        if self.note.kind == NoteKind::Drawing {
            self.note.content.clear();
            self.truncated = true;
            return;
        }
        if self.note.kind == NoteKind::Calc {
            self.calc = calc::card_lines(&self.note.content, today);
        }
        if self.note.is_rich_text() {
            // One parse for both: the words a copy must not mistake for the Markdown, and the
            // lines the card draws.
            let lines = markdown::outline(&self.note.content);
            let readable = lines
                .iter()
                .map(OutlineLine::plain)
                .collect::<Vec<_>>()
                .join("\n");
            // Marked cut even when it fits: a copy taken from the list would copy the words
            // without their Markdown.
            if readable != self.note.content {
                self.note.content = readable;
                self.truncated = true;
            }
            self.outline = outline_preview(lines);
        }
        if let Some(preview) = preview_of(&self.note.content) {
            self.note.content = preview;
            self.truncated = true;
        }
    }
}

/// A card's room, `PREVIEW_LINES` lines and `PREVIEW_CHARS` characters, over lines of which a
/// code block may span several.
fn outline_preview(lines: Vec<OutlineLine>) -> Vec<OutlineLine> {
    let mut rows_left = PREVIEW_LINES;
    let mut chars_left = PREVIEW_CHARS;
    let mut kept = Vec::new();

    for mut line in lines {
        if rows_left == 0 || chars_left == 0 {
            break;
        }
        let text = line.text_mut();
        let rows_end = text
            .match_indices('\n')
            .nth(rows_left - 1)
            .map_or(text.len(), |(at, _)| at);
        let end = text[..rows_end]
            .char_indices()
            .nth(chars_left)
            .map_or(rows_end, |(at, _)| at);
        text.truncate(end);

        rows_left = rows_left.saturating_sub(text.lines().count().max(1));
        chars_left = chars_left.saturating_sub(text.chars().count());
        kept.push(line);
    }

    kept
}

/// `None` when the body already fits, which is most snippets.
fn preview_of(body: &str) -> Option<String> {
    let lines_end = body
        .match_indices('\n')
        .nth(PREVIEW_LINES - 1)
        .map_or(body.len(), |(at, _)| at);
    let end = body[..lines_end]
        .char_indices()
        .nth(PREVIEW_CHARS)
        .map_or(lines_end, |(at, _)| at);

    (end < body.len()).then(|| body[..end].to_string())
}

impl Note {
    /// A Note is written in the rich editor, as Markdown.
    pub fn is_rich_text(&self) -> bool {
        self.kind == NoteKind::Note
    }

    /// What a card shows and a search quotes: a Note's words without their Markdown, a
    /// Dessin's words without its scene.
    pub fn readable_body(&self) -> Cow<'_, str> {
        match self.kind {
            NoteKind::Note => Cow::Owned(markdown::plain(&self.content)),
            NoteKind::Drawing => Cow::Owned(drawing::words(&self.content)),
            NoteKind::Snippet | NoteKind::Checklist | NoteKind::Calc => {
                Cow::Borrowed(&self.content)
            }
        }
    }

    /// Brought to the rules every draft and patch applies: an import inserts whole notes
    /// through neither.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.tags = normalize_tags(&self.tags);
        self.items = checklist::normalize_items(&self.items);
        self.placeholder_values =
            placeholder::normalize_values(std::mem::take(&mut self.placeholder_values));

        self
    }

    /// Everything the note says, under a new id and title, dated now and not pinned. Its
    /// history stays with the original: the copy starts its own.
    #[must_use]
    pub fn duplicate(self, id: String, title: String, now: DateTime<Utc>) -> Self {
        Self {
            id,
            title,
            pinned: false,
            created_at: now,
            updated_at: now,
            ..self
        }
    }
}

pub fn decorate(note: Note, now: DateTime<Utc>) -> DisplayNote {
    DisplayNote {
        footer: footer_of(&note),
        expiring_soon: expires_soon(&note, now),
        // A `{{name}}` written on a drawing is words on a picture, not a field to fill.
        placeholders: if note.kind == NoteKind::Drawing {
            Vec::new()
        } else {
            placeholder::parse(&note.content, &note.placeholder_values)
        },
        attachment_count: 0,
        folder: None,
        search_hit: None,
        outline: Vec::new(),
        calc: Vec::new(),
        copy_text: match note.kind {
            NoteKind::Checklist => Some(checklist::to_markdown(&note.items)),
            // A sheet's results are written in the language on screen: the front copies it. A
            // drawing is no text to copy: it is exported.
            NoteKind::Snippet | NoteKind::Note | NoteKind::Calc | NoteKind::Drawing => None,
        },
        truncated: false,
        note,
    }
}

pub fn decorate_now(note: Note) -> DisplayNote {
    decorate(note, Utc::now())
}

/// They override the default written in the text, never what was typed on the note: copying
/// one into `value` would freeze the variable the day it changes.
pub fn apply_global_defaults(note: &mut DisplayNote, globals: &BTreeMap<String, String>) {
    for placeholder in &mut note.placeholders {
        if let Some(value) = globals.get(&placeholder.name) {
            placeholder.default_value.clone_from(value);
        }
    }
}

fn footer_of(note: &Note) -> NoteFooter {
    if let NoteLifecycle::Expires { at } = note.lifecycle {
        return NoteFooter::Expiry { at };
    }

    if let Some(root) = note
        .source
        .split(" / ")
        .next()
        .filter(|root| !root.trim().is_empty())
    {
        return NoteFooter::Source {
            value: root.to_string(),
        };
    }

    NoteFooter::Age {
        at: note.updated_at,
    }
}

pub(crate) fn expires_soon(note: &Note, now: DateTime<Utc>) -> bool {
    let NoteLifecycle::Expires { at } = note.lifecycle else {
        return false;
    };

    // A duration, not a number of whole days: at 3 days and 1 hour, rounding down would
    // switch the note to alert a day early.
    at.signed_duration_since(now) <= EXPIRING_SOON
}

/// Where a note sat before a batch moved it — the only thing that can put it back.
#[derive(Debug, Clone)]
pub struct NotePlacement {
    pub note_id: String,
    pub space_id: String,
    /// The folder the move took it out of, which the undo puts it back into while it exists.
    pub folder_id: Option<String>,
}

/// A note's priority before a batch moved it: its undo puts back each note's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotePriority {
    pub note_id: String,
    pub priority: Priority,
}

/// One tag on one note: a batch answers pair by pair, so its undo cannot strip a tag the note
/// already carried.
#[derive(Debug, Clone)]
pub struct NoteTag {
    pub note_id: String,
    pub tag: String,
}

#[derive(Debug, Clone)]
pub struct TagUsage {
    pub tag: String,
    pub note_count: u32,
}

/// Written across the whole corpus, so a failure is an error: silence would rename onto nothing.
pub fn validated_tag(raw: &str) -> Result<String, crate::error::ValidationError> {
    normalize_tag(raw)
        .map(str::to_string)
        .ok_or_else(|| crate::error::ValidationError::new("tag", "a tag must have a readable name"))
}

/// A rename's two halves, brought to the rules every tag write applies: the sources
/// normalised, the target refused when nothing readable is left of it.
pub fn retagging(
    sources: &[String],
    into: &str,
) -> Result<(Vec<String>, String), crate::error::ValidationError> {
    Ok((normalize_tags(sources), validated_tag(into)?))
}

pub fn normalize_tag(tag: &str) -> Option<&str> {
    let cleaned = tag.trim().trim_start_matches('#').trim();

    (!cleaned.is_empty()).then_some(cleaned)
}

/// Both writing and querying go through here, or a typed `#urgent` would miss the stored
/// `urgent`. De-duplication folds case and keeps the first spelling, like the column's `NOCASE`.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();

    tags.iter()
        .filter_map(|tag| normalize_tag(tag))
        .filter(|cleaned| seen.insert(cleaned.to_lowercase()))
        .map(str::to_string)
        .collect()
}

/// What deleting a space or a folder does to the notes it holds: they live on elsewhere, or go to
/// the trash with it. Never erased: only emptying the trash, or its retention, is final.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HeldNotes {
    #[default]
    Keep,
    Trash,
}

#[cfg(test)]
mod tests {
    use chrono::TimeDelta;

    use super::*;
    use crate::notes::fixtures::{NOW, at, note};

    const PYTHON: &str = "#!/usr/bin/env python\nprint(1)";

    fn later() -> DateTime<Utc> {
        at("2026-07-26T10:00:00.000Z")
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    fn item(text: &str, done: bool) -> ChecklistItem {
        ChecklistItem {
            text: text.into(),
            done,
        }
    }

    fn draft(kind: NoteKind, language: Language, content: &str) -> NoteDraft {
        NoteDraft {
            space_id: "s-1".into(),
            folder_id: Some("f-1".into()),
            title: "Deploy".into(),
            language,
            content: content.into(),
            source: "Ops / Deploy".into(),
            tags: strings(&["#ops", "OPS", " deploy "]),
            pinned: true,
            lifecycle: NoteLifecycle::Permanent,
            kind,
            priority: Priority::High,
            items: vec![item(" a ", true), item("  ", false)],
        }
    }

    fn of_kind(kind: NoteKind, content: &str) -> Note {
        Note {
            kind,
            content: content.into(),
            ..note()
        }
    }

    fn patched(mut target: Note, patch: &NotePatch) -> Note {
        patch.apply(&mut target, later());
        target
    }

    fn preview(target: Note) -> DisplayNote {
        let mut shown = decorate(target, at(NOW));
        shown.cut_to_preview(at(NOW).date_naive());
        shown
    }

    // --- A draft becomes a note.

    #[test]
    fn a_draft_becomes_a_note_dated_now_under_the_given_id() {
        let made = draft(NoteKind::Snippet, Language::Sh, "ls").into_note("n-9".into(), at(NOW));

        assert_eq!(made.id, "n-9");
        assert_eq!((made.created_at, made.updated_at), (at(NOW), at(NOW)));
        assert_eq!(made.folder_id.as_deref(), Some("f-1"));
        assert_eq!(made.space_id, "s-1");
        assert_eq!(made.title, "Deploy");
        assert_eq!(made.source, "Ops / Deploy");
        assert!(made.pinned);
        assert_eq!(made.priority, Priority::High);
        assert!(made.placeholder_values.is_empty());
    }

    #[test]
    fn a_draft_s_tags_and_items_are_brought_to_the_rules() {
        let made = draft(NoteKind::Checklist, Language::Txt, "").into_note("n".into(), at(NOW));

        assert_eq!(made.tags, ["ops", "deploy"]);
        assert_eq!(made.items, [item("a", true)]);
    }

    #[test]
    fn a_snippet_draft_keeps_the_language_chosen_or_detects_one() {
        let chosen = draft(NoteKind::Snippet, Language::Sh, PYTHON).into_note("n".into(), at(NOW));
        let detected =
            draft(NoteKind::Snippet, Language::Txt, PYTHON).into_note("n".into(), at(NOW));

        assert_eq!(chosen.language, Language::Sh);
        assert_eq!(detected.language, Language::Py);
    }

    #[test]
    fn a_draft_of_another_kind_has_no_language() {
        for kind in [
            NoteKind::Note,
            NoteKind::Checklist,
            NoteKind::Calc,
            NoteKind::Drawing,
        ] {
            let made = draft(kind, Language::Py, PYTHON).into_note("n".into(), at(NOW));

            assert_eq!(made.language, Language::Txt, "{kind}");
        }
    }

    // --- A patch edits a note.

    #[test]
    fn an_empty_patch_changes_nothing_not_even_the_date() {
        assert_eq!(patched(note(), &NotePatch::default()), note());
    }

    #[test]
    fn each_field_a_patch_sets_is_written_and_dates_the_edit() {
        type Written = fn(&Note) -> bool;
        let cases: [(NotePatch, Written); 8] = [
            (
                NotePatch {
                    title: Some("New".into()),
                    ..NotePatch::default()
                },
                |n| n.title == "New",
            ),
            (
                NotePatch {
                    content: Some("body".into()),
                    ..NotePatch::default()
                },
                |n| n.content == "body",
            ),
            (
                NotePatch {
                    source: Some("A / B".into()),
                    ..NotePatch::default()
                },
                |n| n.source == "A / B",
            ),
            (
                NotePatch {
                    pinned: Some(true),
                    ..NotePatch::default()
                },
                |n| n.pinned,
            ),
            (
                NotePatch {
                    language: Some(Language::Rs),
                    ..NotePatch::default()
                },
                |n| n.language == Language::Rs,
            ),
            (
                NotePatch {
                    space_id: Some("s-2".into()),
                    ..NotePatch::default()
                },
                |n| n.space_id == "s-2",
            ),
            (
                NotePatch {
                    kind: Some(NoteKind::Calc),
                    ..NotePatch::default()
                },
                |n| n.kind == NoteKind::Calc,
            ),
            (
                NotePatch {
                    lifecycle: Some(NoteLifecycle::Expires { at: later() }),
                    ..NotePatch::default()
                },
                |n| n.lifecycle == NoteLifecycle::Expires { at: later() },
            ),
        ];

        for (patch, written) in cases {
            let edited = patched(note(), &patch);

            assert!(written(&edited), "{patch:?}");
            assert_eq!(edited.updated_at, later(), "{patch:?}");
            assert_eq!(edited.created_at, at(NOW));
        }
    }

    #[test]
    fn a_field_written_back_as_it_was_is_no_edit() {
        let same = note();
        let patch = NotePatch {
            space_id: Some(same.space_id.clone()),
            title: Some(same.title.clone()),
            content: Some(same.content.clone()),
            tags: Some(strings(&[" #auth "])),
            pinned: Some(same.pinned),
            ..NotePatch::default()
        };

        let edited = patched(same, &patch);

        assert_eq!(edited.updated_at, at(NOW));
        assert_eq!(edited.tags, ["auth"]);
    }

    #[test]
    fn pictures_alone_are_no_edit_of_the_note() {
        let patch = NotePatch {
            pictures: Some(drawing::DrawingPictures::default()),
            ..NotePatch::default()
        };

        assert_eq!(patched(note(), &patch), note());
    }

    #[test]
    fn a_patch_s_tags_and_items_are_brought_to_the_rules() {
        let patch = NotePatch {
            tags: Some(strings(&["##ci", "CI", "  "])),
            items: Some(vec![item("  x ", false), item("", true)]),
            ..NotePatch::default()
        };

        let edited = patched(note(), &patch);

        assert_eq!(edited.tags, ["ci"]);
        assert_eq!(edited.items, [item("x", false)]);
    }

    #[test]
    fn moving_to_another_space_leaves_the_folder_and_staying_keeps_it() {
        let filed = Note {
            folder_id: Some("f-1".into()),
            ..note()
        };
        let moving = NotePatch {
            space_id: Some("s-2".into()),
            ..NotePatch::default()
        };
        let staying = NotePatch {
            space_id: Some(filed.space_id.clone()),
            ..NotePatch::default()
        };

        assert_eq!(patched(filed.clone(), &moving).folder_id, None);
        assert_eq!(patched(filed, &staying).folder_id.as_deref(), Some("f-1"));
    }

    #[test]
    fn a_note_leaving_the_snippets_loses_its_language() {
        let snippet = Note {
            language: Language::Py,
            ..of_kind(NoteKind::Snippet, PYTHON)
        };
        let patch = NotePatch {
            kind: Some(NoteKind::Note),
            language: Some(Language::Py),
            ..NotePatch::default()
        };

        assert_eq!(patched(snippet, &patch).language, Language::Txt);
    }

    #[test]
    fn an_empty_snippet_s_first_content_decides_its_language() {
        let empty = of_kind(NoteKind::Snippet, "  ");
        let patch = NotePatch {
            content: Some(PYTHON.into()),
            ..NotePatch::default()
        };

        assert_eq!(patched(empty, &patch).language, Language::Py);
    }

    #[test]
    fn a_language_already_there_or_chosen_is_not_detected_over() {
        let patch = NotePatch {
            content: Some(PYTHON.into()),
            ..NotePatch::default()
        };
        let chosen = NotePatch {
            language: Some(Language::Sh),
            ..patch.clone()
        };
        let written = of_kind(NoteKind::Snippet, "echo hi");
        let set = Note {
            language: Language::Rs,
            ..of_kind(NoteKind::Snippet, "")
        };

        assert_eq!(patched(written, &patch).language, Language::Txt);
        assert_eq!(patched(set, &patch).language, Language::Rs);
        assert_eq!(
            patched(of_kind(NoteKind::Snippet, ""), &chosen).language,
            Language::Sh
        );
    }

    #[test]
    fn a_note_written_as_prose_is_not_read_for_a_language() {
        let patch = NotePatch {
            content: Some(PYTHON.into()),
            ..NotePatch::default()
        };

        for kind in [NoteKind::Note, NoteKind::Checklist] {
            assert_eq!(
                patched(of_kind(kind, ""), &patch).language,
                Language::Txt,
                "{kind}"
            );
        }
    }

    #[test]
    fn a_note_turned_into_a_snippet_takes_the_language_it_is_given() {
        let patch = NotePatch {
            kind: Some(NoteKind::Snippet),
            language: Some(Language::Sql),
            content: Some("SELECT 1".into()),
            ..NotePatch::default()
        };

        let edited = patched(of_kind(NoteKind::Note, ""), &patch);

        assert_eq!(
            (edited.kind, edited.language),
            (NoteKind::Snippet, Language::Sql)
        );
    }

    // --- What a card shows.

    #[test]
    fn the_footer_is_the_deadline_then_the_source_s_root_then_the_age() {
        let expiring = Note {
            lifecycle: NoteLifecycle::Expires { at: later() },
            source: "API / Auth".into(),
            ..note()
        };
        // Unpinned: the source was once shown on pinned notes alone.
        let sourced = Note {
            source: "API Gateway / Auth / Tokens".into(),
            pinned: false,
            ..note()
        };
        let blank_root = Note {
            source: "  / Auth".into(),
            ..note()
        };

        assert_eq!(
            decorate(expiring, at(NOW)).footer,
            NoteFooter::Expiry { at: later() }
        );
        assert_eq!(
            decorate(sourced, at(NOW)).footer,
            NoteFooter::Source {
                value: "API Gateway".into()
            }
        );
        assert_eq!(
            decorate(blank_root, at(NOW)).footer,
            NoteFooter::Age { at: at(NOW) }
        );
        assert_eq!(
            decorate(note(), at(NOW)).footer,
            NoteFooter::Age { at: at(NOW) }
        );
    }

    #[test]
    fn a_list_by_creation_dates_the_age_from_creation_and_leaves_the_rest() {
        let edited = Note {
            created_at: at("2026-01-01T00:00:00.000Z"),
            ..note()
        };
        let mut aged = decorate(edited.clone(), at(NOW));
        let mut sourced = decorate(
            Note {
                source: "API".into(),
                ..edited
            },
            at(NOW),
        );

        aged.dated_by_creation();
        sourced.dated_by_creation();

        assert_eq!(
            aged.footer,
            NoteFooter::Created {
                at: at("2026-01-01T00:00:00.000Z")
            }
        );
        assert_eq!(
            sourced.footer,
            NoteFooter::Source {
                value: "API".into()
            }
        );
    }

    #[test]
    fn a_note_expires_soon_from_three_days_before_its_deadline() {
        let now = at(NOW);
        let three_days = TimeDelta::days(3);
        let one_second = TimeDelta::seconds(1);

        for (deadline, soon) in [
            (now + three_days + one_second, false),
            (now + three_days, true),
            (now, true),
            (now - three_days, true),
        ] {
            let expiring = Note {
                lifecycle: NoteLifecycle::Expires { at: deadline },
                ..note()
            };

            assert_eq!(expires_soon(&expiring, now), soon, "{deadline}");
            assert_eq!(decorate(expiring, now).expiring_soon, soon);
        }
        assert!(!expires_soon(&note(), now));
    }

    #[test]
    fn a_card_lists_the_fields_of_its_text_with_their_stored_values() {
        let snippet = Note {
            content: "ssh {{user}}@{{host=db}}".into(),
            placeholder_values: [("user".to_string(), "ada".to_string())].into(),
            ..note()
        };

        let fields = decorate(snippet, at(NOW)).placeholders;

        let found: Vec<_> = fields
            .iter()
            .map(|field| {
                (
                    field.name.as_str(),
                    field.value.as_str(),
                    field.default_value.as_str(),
                )
            })
            .collect();
        assert_eq!(found, [("user", "ada", ""), ("host", "", "db")]);
    }

    #[test]
    fn words_written_on_a_drawing_are_no_field() {
        let drawing = of_kind(
            NoteKind::Drawing,
            r#"{"scene":{"objects":[{"text":"{{host}}"}]}}"#,
        );

        assert!(decorate(drawing, at(NOW)).placeholders.is_empty());
    }

    #[test]
    fn only_a_todo_list_copies_as_something_other_than_its_body() {
        let list = Note {
            items: vec![item("a", true)],
            ..of_kind(NoteKind::Checklist, "")
        };

        assert_eq!(
            decorate(list, at(NOW)).copy_text.as_deref(),
            Some("- [x] a")
        );
        for kind in [
            NoteKind::Snippet,
            NoteKind::Note,
            NoteKind::Calc,
            NoteKind::Drawing,
        ] {
            assert_eq!(
                decorate(of_kind(kind, "x"), at(NOW)).copy_text,
                None,
                "{kind}"
            );
        }
    }

    #[test]
    fn a_global_variable_becomes_a_field_s_default_and_never_its_value() {
        let snippet = Note {
            content: "{{host=localhost}} {{port}}".into(),
            placeholder_values: [("port".to_string(), "6543".to_string())].into(),
            ..note()
        };
        let globals = [
            ("host".to_string(), "db".to_string()),
            ("port".to_string(), "5432".to_string()),
            ("unused".to_string(), "x".to_string()),
        ]
        .into();
        let mut shown = decorate(snippet, at(NOW));

        apply_global_defaults(&mut shown, &globals);

        let found: Vec<_> = shown
            .placeholders
            .iter()
            .map(|field| {
                (
                    field.name.as_str(),
                    field.value.as_str(),
                    field.default_value.as_str(),
                )
            })
            .collect();
        assert_eq!(found, [("host", "", "db"), ("port", "6543", "5432")]);
    }

    // --- A list sends previews.

    #[test]
    fn a_body_that_fits_the_card_is_sent_whole() {
        let lines = ["1", "2", "3", "4", "5"].join("\n");
        let chars = "x".repeat(PREVIEW_CHARS);

        for body in [lines, chars, String::new()] {
            let shown = preview(of_kind(NoteKind::Snippet, &body));

            assert_eq!(shown.content, body);
            assert!(!shown.truncated);
        }
    }

    #[test]
    fn a_body_past_five_lines_is_cut_to_five() {
        let shown = preview(of_kind(NoteKind::Snippet, "1\n2\n3\n4\n5\n6"));

        assert_eq!(shown.content, "1\n2\n3\n4\n5");
        assert!(shown.truncated);
    }

    #[test]
    fn a_body_past_a_thousand_characters_is_cut_on_a_character() {
        let shown = preview(of_kind(NoteKind::Snippet, &"é".repeat(PREVIEW_CHARS + 1)));

        assert_eq!(shown.content, "é".repeat(PREVIEW_CHARS));
        assert!(shown.truncated);
    }

    #[test]
    fn a_note_s_preview_is_its_words_and_its_card_lines() {
        let shown = preview(of_kind(NoteKind::Note, "# Plan\n\n- [x] **ship**"));

        assert_eq!(shown.content, "Plan\n☑ ship");
        assert!(shown.truncated);
        assert_eq!(
            shown.outline,
            [
                OutlineLine::Heading {
                    text: "Plan".into()
                },
                OutlineLine::Task {
                    text: "ship".into(),
                    depth: 0,
                    done: true
                },
            ]
        );
    }

    #[test]
    fn a_note_without_markup_that_fits_is_sent_whole() {
        let shown = preview(of_kind(NoteKind::Note, "Just words."));

        assert_eq!(shown.content, "Just words.");
        assert!(!shown.truncated);
    }

    #[test]
    fn a_note_s_card_lines_stop_at_five_rows_a_code_block_counting_each_of_its_own() {
        let body = "intro\n\n```\na\nb\nc\nd\ne\n```\n\nafter";

        let shown = preview(of_kind(NoteKind::Note, body));

        assert_eq!(
            shown.outline,
            [
                OutlineLine::Text {
                    text: "intro".into()
                },
                OutlineLine::Code {
                    text: "a\nb\nc\nd".into()
                },
            ]
        );
    }

    #[test]
    fn a_note_s_card_lines_stop_at_a_thousand_characters() {
        let body = format!("{}\n\n{}\n\nlast", "a".repeat(600), "b".repeat(600));

        let shown = preview(of_kind(NoteKind::Note, &body));

        assert_eq!(
            shown.outline,
            [
                OutlineLine::Text {
                    text: "a".repeat(600)
                },
                OutlineLine::Text {
                    text: "b".repeat(400)
                },
            ]
        );
    }

    #[test]
    fn a_drawing_sends_no_body_to_a_list() {
        let shown = preview(of_kind(NoteKind::Drawing, r#"{"scene":{"objects":[]}}"#));

        assert_eq!(shown.content, "");
        assert!(shown.truncated);
    }

    #[test]
    fn a_sheet_s_card_lines_are_read_from_the_whole_sheet_before_it_is_cut() {
        let sheet = (1..=8)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");

        let shown = preview(of_kind(NoteKind::Calc, &sheet));

        let expressions: Vec<_> = shown
            .calc
            .iter()
            .map(|line| line.expression.as_str())
            .collect();
        assert_eq!(expressions, ["5", "6", "7", "8"]);
        assert_eq!(shown.content, "1\n2\n3\n4\n5");
    }

    #[test]
    fn a_snippet_keeps_its_markdown_characters_on_a_card() {
        let shown = preview(of_kind(NoteKind::Snippet, "- [x] **ship** it"));

        assert_eq!(shown.content, "- [x] **ship** it");
        assert!(!shown.truncated);
    }

    #[test]
    fn the_fields_are_read_from_the_whole_body_before_it_is_cut() {
        let shown = preview(of_kind(
            NoteKind::Snippet,
            "1\n2\n3\n4\n5\npsql -h {{host}}",
        ));

        assert_eq!(shown.placeholders[0].name, "host");
        assert!(shown.truncated);
    }

    #[test]
    fn only_a_sheet_has_card_results_and_only_a_note_card_lines() {
        let snippet = preview(of_kind(NoteKind::Snippet, "1 + 1\n# x"));

        assert!(snippet.calc.is_empty());
        assert!(snippet.outline.is_empty());
    }

    // --- The note itself.

    #[test]
    fn the_readable_body_is_what_a_card_shows_and_a_search_quotes() {
        let drawing = r#"{"scene":{"objects":[{"text":"API"}]}}"#;

        for (kind, content, readable) in [
            (NoteKind::Note, "**bold** words", "bold words"),
            (NoteKind::Drawing, drawing, "API"),
            (NoteKind::Snippet, "**as is**", "**as is**"),
            (NoteKind::Calc, "2 * 3", "2 * 3"),
            (NoteKind::Checklist, "", ""),
        ] {
            assert_eq!(of_kind(kind, content).readable_body(), readable, "{kind}");
        }
    }

    #[test]
    fn only_a_note_is_rich_text() {
        for kind in NoteKind::ALL {
            assert_eq!(
                of_kind(kind, "").is_rich_text(),
                kind == NoteKind::Note,
                "{kind}"
            );
        }
    }

    #[test]
    fn an_imported_note_is_brought_to_the_rules() {
        let imported = Note {
            tags: strings(&["#a", "A", ""]),
            items: vec![item(" x ", false), item(" ", false)],
            placeholder_values: [
                ("host".to_string(), "db".to_string()),
                ("port".to_string(), String::new()),
                ("user.name".to_string(), "x".to_string()),
            ]
            .into(),
            ..note()
        };

        let normalized = imported.normalized();

        assert_eq!(normalized.tags, ["a"]);
        assert_eq!(normalized.items, [item("x", false)]);
        assert_eq!(
            normalized.placeholder_values,
            [("host".to_string(), "db".to_string())].into()
        );
    }

    #[test]
    fn a_duplicate_says_everything_the_note_says_under_a_new_id_and_title_unpinned_and_dated_now() {
        let original = Note {
            pinned: true,
            folder_id: Some("f-1".into()),
            priority: Priority::Urgent,
            items: vec![item("a", true)],
            placeholder_values: [("host".to_string(), "db".to_string())].into(),
            ..note()
        };

        let copy = original
            .clone()
            .duplicate("n-2".into(), "Copy".into(), later());

        assert_eq!(
            copy,
            Note {
                id: "n-2".into(),
                title: "Copy".into(),
                pinned: false,
                created_at: later(),
                updated_at: later(),
                ..original
            }
        );
    }

    // --- Tags.

    #[test]
    fn a_tag_is_trimmed_of_spaces_and_leading_hashes() {
        for (raw, tag) in [
            ("urgent", Some("urgent")),
            ("  #urgent ", Some("urgent")),
            ("## urgent", Some("urgent")),
            ("c#", Some("c#")),
            ("a b", Some("a b")),
            ("", None),
            ("  ## ", None),
        ] {
            assert_eq!(normalize_tag(raw), tag, "{raw:?}");
        }
    }

    #[test]
    fn tags_are_kept_once_each_folding_case_and_keeping_the_first_spelling_and_order() {
        let tags = normalize_tags(&strings(&[
            "Rust", "#ops", "rust", " ", "OPS", "Été", "été",
        ]));

        assert_eq!(tags, ["Rust", "ops", "Été"]);
    }

    #[test]
    fn a_tag_with_nothing_readable_is_refused_as_a_tag() {
        assert_eq!(validated_tag(" #ci "), Ok("ci".to_string()));
        assert_eq!(validated_tag("  # ").unwrap_err().field, "tag");
    }

    #[test]
    fn a_rename_normalises_its_sources_and_refuses_an_unreadable_target() {
        assert_eq!(
            retagging(&strings(&["#a", "A", "b"]), "#c"),
            Ok((strings(&["a", "b"]), "c".to_string()))
        );
        assert_eq!(retagging(&strings(&["a"]), "#").unwrap_err().field, "tag");
    }

    // --- What is exported.

    #[test]
    fn a_note_is_written_in_camel_case_its_lifecycle_tagged_by_kind() {
        let expiring = Note {
            lifecycle: NoteLifecycle::Expires { at: later() },
            ..note()
        };

        let json = serde_json::to_value(&expiring).unwrap();

        assert_eq!(json["spaceId"], "s-1");
        assert!(json.get("folderId").is_some());
        assert!(json.get("createdAt").is_some() && json.get("placeholderValues").is_some());
        assert_eq!(json["lifecycle"]["kind"], "expires");
        assert_eq!(
            serde_json::to_value(note()).unwrap()["lifecycle"]["kind"],
            "permanent"
        );
        assert_eq!(serde_json::from_value::<Note>(json).unwrap(), expiring);
    }

    #[test]
    fn a_note_from_an_older_export_reads_back_with_the_defaults_of_what_it_lacks() {
        let mut json = serde_json::to_value(note()).unwrap();
        let object = json.as_object_mut().unwrap();
        for key in ["folderId", "kind", "priority", "items", "placeholderValues"] {
            object.remove(key);
        }

        let read = serde_json::from_value::<Note>(json).unwrap();

        assert_eq!(read.folder_id, None);
        assert_eq!(read.kind, NoteKind::Snippet);
        assert_eq!(read.priority, Priority::None);
        assert!(read.items.is_empty() && read.placeholder_values.is_empty());
    }
}
