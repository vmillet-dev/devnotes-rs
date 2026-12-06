//! What a write to a note says in the log (D35): the parts it set, what was written in them
//! through [`Sensitive`].

use super::kind::NoteKind;
use super::model::{Note, NoteLifecycle, NotePatch};
use crate::logged::written;
use crate::sensitive::Sensitive;

/// The parts a patch sets on a note of `kind`, each with what it holds: `title « … », tags « … »`.
pub(crate) fn patched(patch: &NotePatch, kind: NoteKind) -> String {
    let mut parts = Vec::new();
    if let Some(title) = &patch.title {
        parts.push(format!("title {}", Sensitive(title)));
    }
    if let Some(content) = &patch.content {
        parts.push(body(content, kind));
    }
    if let Some(source) = &patch.source {
        parts.push(format!("source {}", Sensitive(source)));
    }
    if let Some(tags) = &patch.tags {
        parts.push(format!("tags {}", written(tags)));
    }
    if let Some(items) = &patch.items {
        let texts = items.iter().map(|item| item.text.as_str());
        parts.push(format!("{} items {}", items.len(), written(texts)));
    }
    if let Some(language) = patch.language {
        parts.push(format!("language {language}"));
    }
    if let Some(kind) = patch.kind {
        parts.push(format!("kind {kind}"));
    }
    if let Some(space) = &patch.space_id {
        parts.push(format!("space {space}"));
    }
    if let Some(pinned) = patch.pinned {
        parts.push(format!("pinned {pinned}"));
    }
    match &patch.lifecycle {
        Some(NoteLifecycle::Permanent) => parts.push("permanent".to_owned()),
        Some(NoteLifecycle::Expires { at }) => parts.push(format!("expires {at}")),
        None => {}
    }
    if patch.pictures.is_some() {
        parts.push("pictures".to_owned());
    }
    if parts.is_empty() {
        return "nothing".to_owned();
    }
    parts.join(", ")
}

/// What a note holds, the parts that are not empty: `title « … », content « … »`.
pub(crate) fn holding(note: &Note) -> String {
    let mut parts = vec![format!("title {}", Sensitive(&note.title))];
    if !note.content.is_empty() {
        parts.push(body(&note.content, note.kind));
    }
    if !note.source.is_empty() {
        parts.push(format!("source {}", Sensitive(&note.source)));
    }
    if !note.tags.is_empty() {
        parts.push(format!("tags {}", written(&note.tags)));
    }
    if !note.items.is_empty() {
        let texts = note.items.iter().map(|item| item.text.as_str());
        parts.push(format!("{} items {}", note.items.len(), written(texts)));
    }
    parts.join(", ")
}

/// A drawing's body is its scene, a JSON nobody reads in a terminal: its size alone.
fn body(content: &str, kind: NoteKind) -> String {
    match kind {
        NoteKind::Drawing => format!("scene of {} bytes", content.len()),
        _ => format!("content {}", Sensitive(content)),
    }
}
