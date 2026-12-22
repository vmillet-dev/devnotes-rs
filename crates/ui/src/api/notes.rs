//! Notes: the view the canvas draws.

use engine::notes::drawing::{ByPaper, DrawingPictures, Paper};
use engine::notes::language::Language;
use engine::notes::model::{DisplayNote, Note, NoteDraft, NotePatch, TagUsage};
use engine::notes::priority::Priority;
use engine::notes::trash::TrashedNote;
use engine::notes::view::{NotesQuery, NotesView};
use engine::{notes, spaces};

use super::undo::Reversible;
use crate::backend::{Backend, Pending};
use crate::services::samples::Samples;

/// Reads the index, not the database: still the db queue, which owns both (D11).
pub fn query(backend: &Backend, query: NotesQuery) -> Pending<NotesView> {
    backend.db(move |engine| notes::query_notes(engine, &query))
}

/// A Dessin's small picture on `paper` as a PNG data URI; `None` when it has none.
pub fn drawing_thumbnail(backend: &Backend, id: String, paper: Paper) -> Pending<Option<String>> {
    backend.db(move |engine| notes::drawing_thumbnail(engine, &id, paper))
}

/// A Dessin's large picture on `paper` as a PNG data URI, for a Note that embeds it; `None` when
/// it has none.
pub fn drawing_picture(backend: &Backend, id: String, paper: Paper) -> Pending<Option<String>> {
    backend.db(move |engine| notes::drawing_picture(engine, &id, paper))
}

/// A drawing's two pictures on each theme's paper, taken off the frame; all empty for a scene
/// with nothing on it.
pub fn picture_drawing(backend: &Backend, content: String) -> Pending<ByPaper<DrawingPictures>> {
    backend.compute(move |_| {
        let fonts = crate::theme::fonts::for_drawings();
        let scene = drawing::Drawing::read(&content);
        let on = |theme: &crate::theme::tokens::Palette| {
            let palette = crate::notes::picture_palette(theme);
            let taken = scene.as_ref().and_then(|scene| drawing::pictures(scene, &palette, &fonts));
            let uri = engine::notes::drawing::uri_of;
            DrawingPictures {
                thumbnail: taken.as_ref().map_or_else(String::new, |it| uri(&it.thumbnail)),
                picture: taken.as_ref().map_or_else(String::new, |it| uri(&it.picture)),
            }
        };
        Ok(ByPaper { dark: on(&crate::theme::tokens::DARK), light: on(&crate::theme::tokens::LIGHT) })
    })
}

/// The draft on screen cut into slides, with the map of its headings.
pub fn present_note(backend: &Backend, markdown: String) -> Pending<engine::notes::model::Presentation> {
    backend.compute(move |_| engine::notes::present_note(&markdown))
}

/// What became of an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exported {
    /// The file's name, its folders left out.
    Saved(String),
    Cancelled,
    Unwritable,
}

/// A drawing written where the person says. Off the frame: the dialog blocks until answered.
pub fn export_drawing(
    backend: &Backend,
    dialog: std::sync::Arc<dyn platform::dialog::FileDialog + Send + Sync>,
    export: crate::notes::DrawingExport,
) -> Pending<Exported> {
    backend.compute(move |_| {
        let crate::notes::DrawingExport { name, content, palette, format } = export;
        let name = format!("{name}.{}", format.extension());
        let Some(path) = dialog.save(&name) else {
            return Ok(Exported::Cancelled);
        };
        let fonts = crate::theme::fonts::for_drawings();
        let written = drawing::Drawing::read(&content)
            .and_then(|scene| drawing::export(&scene, &palette, &fonts, format));
        let Some(bytes) = written else {
            return Ok(Exported::Cancelled);
        };
        let shown = path
            .file_name()
            .map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());
        Ok(match engine::tools::write_file(&path.to_string_lossy(), &bytes) {
            Ok(()) => Exported::Saved(shown),
            Err(_) => Exported::Unwritable,
        })
    })
}

/// A sheet, every line computed, off the frame: nothing bounds it by the screen.
pub fn evaluate_calc(
    backend: &Backend,
    sheet: String,
    today: chrono::NaiveDate,
) -> Pending<engine::notes::calc::CalcSheet> {
    backend.compute(move |_| Ok(engine::notes::calc::evaluate(&sheet, today)))
}

/// What a paste into an empty Note is: code makes it a snippet. Direct (D12): a paste is short.
pub fn detect_language(text: &str) -> engine::notes::language::Language {
    engine::notes::language::from_content(text)
}

/// The language a snippet's first content tells, `before` being the note without it; `None` when one
/// was chosen or there was a content already. Direct (D12): detection reads the start of a text.
pub fn language_of_first_content(before: &Note, content: &str) -> Option<Language> {
    engine::notes::language::of_first_content(before, content).filter(|_| before.kind.has_language())
}

/// What the footer says of the lines chosen. Pure (D12).
pub fn calc_summary(
    sheet: &engine::notes::calc::CalcSheet,
    lines: &[u32],
) -> engine::notes::calc::CalcSummary {
    engine::notes::calc::summary(sheet, lines)
}

/// The words a sheet reads. Pure (D12).
pub fn calc_words() -> Vec<engine::notes::calc::words::WordEntry> {
    engine::notes::calc::words::catalogue()
}

/// The units a sheet reads. Pure (D12).
pub fn calc_units() -> Vec<engine::notes::calc::units::UnitEntry> {
    engine::notes::calc::units::catalogue()
}

/// A draft as the editor shows it, before it has a row. Pure (D12).
pub fn decorate(note: engine::notes::model::Note) -> DisplayNote {
    engine::notes::model::decorate_now(note)
}

/// What a tag is, as `normalize_tags` alone decides. Pure (D12).
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    engine::notes::model::normalize_tags(tags)
}

/// What is left of a typed tag once brought to the rules, `None` when nothing readable is.
pub fn normalize_tag(tag: &str) -> Option<&str> {
    engine::notes::model::normalize_tag(tag)
}

/// Into another kind; the undo writes back the body the core answers it had.
pub fn convert(backend: &Backend, id: String, into: engine::notes::kind::NoteKind) -> Pending<Reversible> {
    backend.db(move |engine| {
        let converted = notes::convert_note(engine, &id, into)?;
        Ok(Reversible::Convert { id, into, previous: converted.previous })
    })
}

/// Where each `{{field}}` is written, as `char` ranges: what the code editor decorates. Pure,
/// one pass over the text (D12).
pub fn field_ranges(content: &str) -> Vec<std::ops::Range<usize>> {
    let spans = engine::notes::placeholder::spans(content);
    // The core counts UTF-16 units, as the reference's front read them.
    let mut chars = Vec::with_capacity(content.len() + 1);
    for (at, c) in content.chars().enumerate() {
        for _ in 0..c.len_utf16() {
            chars.push(at);
        }
    }
    chars.push(content.chars().count());
    let at = |unit: u32| chars.get(unit as usize).copied().unwrap_or(chars.len());
    spans.into_iter().map(|span| at(span.from)..at(span.to)).collect()
}

/// The bodies kept beside a note, newest first: instants and sizes, never the bodies.
pub fn list_drawings(backend: &Backend) -> Pending<Vec<engine::notes::drawing::DrawingRef>> {
    backend.db(notes::list_drawings)
}

pub fn list_revisions(backend: &Backend, id: String) -> Pending<Vec<engine::notes::revision::Revision>> {
    backend.db(move |engine| notes::list_revisions(engine, &id))
}

/// What going back to a kept body would change, against the current text.
pub fn revision_diff(
    backend: &Backend,
    id: String,
    revision: String,
) -> Pending<Vec<engine::notes::revision::DiffLine>> {
    backend.db(move |engine| notes::revision_diff(engine, &id, revision))
}

/// Back to a kept body, dropping it and every one kept after it; `updated_at` stays.
pub fn restore_revision(backend: &Backend, id: String, revision: String) -> Pending<DisplayNote> {
    backend.db(move |engine| notes::restore_revision(engine, &id, &revision))
}

/// A field set to `None` is left as it is.
pub fn update(backend: &Backend, id: String, patch: NotePatch) -> Pending<DisplayNote> {
    backend.db(move |engine| notes::update_note(engine, &id, &patch))
}

/// `formatted` over the body `typed`; `None` when the note holds another one by now.
pub fn write_formatted(
    backend: &Backend,
    id: String,
    typed: String,
    formatted: String,
) -> Pending<Option<DisplayNote>> {
    backend.db(move |engine| notes::write_formatted(engine, &id, &typed, &formatted))
}

/// The first launch's samples, unless the library already has a space (a library emptied of
/// its notes is not a new one). Answers whether it seeded.
pub fn seed_samples(backend: &Backend, samples: Samples) -> Pending<bool> {
    backend.db(move |engine| {
        if !spaces::list_spaces(engine)?.is_empty() {
            return Ok(false);
        }
        notes::seed_samples(engine, samples.space, &samples.folders, samples.notes)?;
        Ok(true)
    })
}

/// The whole note, body included: opening one never starts from a preview.
pub fn get(backend: &Backend, id: String) -> Pending<DisplayNote> {
    backend.db(move |engine| notes::get_note(engine, &id))
}

/// A new note, once it is worth keeping.
pub fn create(backend: &Backend, draft: NoteDraft) -> Pending<DisplayNote> {
    backend.db(move |engine| notes::create_note(engine, draft))
}

pub fn pin(backend: &Backend, ids: Vec<String>, pinned: bool) -> Pending<Reversible> {
    backend
        .db(move |engine| notes::set_pinned(engine, &ids, pinned).map(|ids| Reversible::Pin { ids, pinned }))
}

/// Triaging is not editing: `updated_at` stays where it was.
pub fn prioritise(backend: &Backend, ids: Vec<String>, priority: Priority) -> Pending<Reversible> {
    backend.db(move |engine| notes::set_priority(engine, &ids, priority).map(Reversible::Priority))
}

/// Out of their folders, into another space.
pub fn move_to(backend: &Backend, ids: Vec<String>, space_id: String) -> Pending<Reversible> {
    backend.db(move |engine| notes::move_notes(engine, &ids, &space_id).map(Reversible::Move))
}

/// Into the trash, which keeps them thirty days.
pub fn delete(backend: &Backend, ids: Vec<String>) -> Pending<Reversible> {
    backend.db(move |engine| {
        let count = notes::delete_notes(engine, &ids)?;
        Ok(Reversible::Deletion { ids, count })
    })
}

/// What the search matches, as `view::fold` reads it; the expired purged first.
pub fn list_trash(backend: &Backend, search: String) -> Pending<Vec<TrashedNote>> {
    backend.db(move |engine| notes::list_trash(engine, &search))
}

/// `updated_at` stays where it was: putting back is not editing.
pub fn restore(backend: &Backend, ids: Vec<String>) -> Pending<u32> {
    backend.db(move |engine| notes::restore_notes(engine, &ids))
}

/// What the same search finds, or the whole trash.
pub fn restore_trash(backend: &Backend, search: String) -> Pending<u32> {
    backend.db(move |engine| notes::restore_trash(engine, &search))
}

/// Only notes already in the trash: nothing shortens the retention.
pub fn purge(backend: &Backend, ids: Vec<String>) -> Pending<u32> {
    backend.db(move |engine| notes::purge_notes(engine, &ids))
}

pub fn empty_trash(backend: &Backend) -> Pending<u32> {
    backend.db(notes::empty_trash)
}

/// `content` with its fields filled: the values typed, else the global variables, else the
/// defaults written in the text.
pub fn fill(
    backend: &Backend,
    content: String,
    values: std::collections::BTreeMap<String, String>,
) -> Pending<String> {
    backend.db(move |engine| notes::fill_placeholders(engine, &content, &values))
}

/// What was typed into a note's fields, kept; `updated_at` stays: filling is not editing.
pub fn set_field_values(
    backend: &Backend,
    id: String,
    values: std::collections::BTreeMap<String, String>,
) -> Pending<DisplayNote> {
    backend.db(move |engine| notes::set_placeholder_values(engine, &id, values))
}

/// Case and accents folded, as the core's search reads text. Pure, under a microsecond (D12).
pub fn fold(text: &str) -> String {
    engine::notes::view::fold(text)
}

/// Every tag of the library, with the notes carrying it; read from the index.
pub fn list_tags(backend: &Backend) -> Pending<Vec<TagUsage>> {
    backend.db(notes::list_tags)
}

/// The notes carrying any of `tags`, each once: what a change would touch.
pub fn count_tagged(backend: &Backend, tags: Vec<String>) -> Pending<u32> {
    backend.db(move |engine| notes::count_notes_tagged(engine, &tags))
}

/// Onto an existing tag, a merge. `updated_at` stays: a retag is aimed at no note.
pub fn rename_tags(backend: &Backend, tags: Vec<String>, into: String) -> Pending<u32> {
    backend.db(move |engine| notes::rename_tags(engine, &tags, &into))
}

pub fn delete_tags(backend: &Backend, tags: Vec<String>) -> Pending<u32> {
    backend.db(move |engine| notes::delete_tags(engine, &tags))
}

/// The copy, under the title the interface words.
pub fn duplicate(backend: &Backend, id: String, title: String) -> Pending<DisplayNote> {
    backend.db(move |engine| notes::duplicate_note(engine, &id, title))
}

/// Through `normalize_tags`, the one keeper of what a tag is.
pub fn tag(backend: &Backend, ids: Vec<String>, tag: String) -> Pending<Reversible> {
    backend.db(move |engine| notes::tag_notes(engine, &ids, &[tag]).map(Reversible::Tag))
}

pub fn untag(backend: &Backend, ids: Vec<String>, tag: String) -> Pending<Reversible> {
    backend.db(move |engine| notes::remove_tag(engine, &ids, tag).map(Reversible::Untag))
}

pub fn global_variables(backend: &Backend) -> Pending<std::collections::BTreeMap<String, String>> {
    backend.db(engine::notes::list_global_placeholders)
}

pub fn set_global_variables(
    backend: &Backend,
    values: std::collections::BTreeMap<String, String>,
) -> Pending<std::collections::BTreeMap<String, String>> {
    backend.db(move |engine| engine::notes::set_global_placeholders(engine, values))
}

/// What a `{{field}}` may be called, by the core's own rule: under a millisecond, on the frame.
pub fn is_field_name(name: &str) -> bool {
    let probe = std::collections::BTreeMap::from([(name.to_owned(), "x".to_owned())]);
    !engine::notes::placeholder::normalize_values(probe).is_empty()
}
