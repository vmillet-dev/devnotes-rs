//! The images a Note shows of its attachments: read by id where they are shown, decoded off the
//! UI thread from D28's closed list, uploaded once, and kept for the last ones shown. It is
//! library content: it lives in `LibraryCaches`.

use std::collections::{HashMap, VecDeque};

use egui::{ColorImage, TextureHandle, TextureOptions};

use super::attachments::{is_shown_type, picture};
use crate::api;
use crate::backend::{Backend, Pending};
use crate::widgets::rich::Embedded;

/// How many stay uploaded: a photograph weighs many drawings' pictures.
const KEPT: usize = 32;

enum Entry {
    Reading(Pending<(String, Vec<u8>)>),
    Decoding(Pending<Option<ColorImage>>),
    /// No such attachment, or one that shows nothing.
    Missing,
    Shown(TextureHandle),
}

#[derive(Default)]
pub struct AttachedImages {
    entries: HashMap<String, Entry>,
    /// Oldest first: what goes when more than `KEPT` are done.
    done: VecDeque<String>,
}

impl AttachedImages {
    /// `None` when it was never asked for.
    pub fn get(&self, id: &str) -> Option<Embedded> {
        Some(match self.entries.get(id)? {
            Entry::Reading(_) | Entry::Decoding(_) => Embedded::Waiting,
            Entry::Missing => Embedded::Missing,
            Entry::Shown(texture) => Embedded::Shown(texture.clone()),
        })
    }

    pub fn texture(&self, id: &str) -> Option<&TextureHandle> {
        match self.entries.get(id)? {
            Entry::Shown(texture) => Some(texture),
            _ => None,
        }
    }

    pub fn ask(&mut self, backend: &Backend, id: String) {
        if self.entries.contains_key(&id) {
            return;
        }
        let reading = api::attachments::read(backend, id.clone());
        self.entries.insert(id, Entry::Reading(reading));
    }

    /// The attachment was removed: the text that still names it says it is missing.
    pub fn forget(&mut self, id: &str) {
        self.entries.remove(id);
        self.done.retain(|done| done != id);
    }

    /// Once a frame: each image under way goes to its next step.
    pub fn update(&mut self, ctx: &egui::Context, backend: &Backend) {
        let mut finished = Vec::new();
        for (id, entry) in &mut self.entries {
            if let Some(next) = advance(ctx, backend, id, entry) {
                *entry = next;
                if matches!(entry, Entry::Missing | Entry::Shown(_)) {
                    finished.push(id.clone());
                }
            }
        }
        self.done.extend(finished);
        while self.done.len() > KEPT {
            if let Some(oldest) = self.done.pop_front() {
                self.entries.remove(&oldest);
            }
        }
    }
}

/// What an entry becomes once what it waits for has answered.
fn advance(ctx: &egui::Context, backend: &Backend, id: &str, entry: &mut Entry) -> Option<Entry> {
    Some(match entry {
        Entry::Reading(pending) => match pending.poll()? {
            Ok((mime, bytes)) if is_shown_type(&mime) => {
                Entry::Decoding(backend.compute(move |_| Ok(picture(&mime, &bytes))))
            }
            Ok(_) => Entry::Missing,
            Err(error) => {
                log::warn!("An image of a Note was not read: {:?}", error.code);
                Entry::Missing
            }
        },
        Entry::Decoding(pending) => match pending.poll()?.ok().flatten() {
            Some(image) => {
                let name = format!("attached-image-{id}");
                Entry::Shown(ctx.load_texture(name, image, TextureOptions::LINEAR))
            }
            None => Entry::Missing,
        },
        Entry::Missing | Entry::Shown(_) => return None,
    })
}
