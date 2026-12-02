//! The live notes of the open library, decrypted and folded once and kept in memory: a search
//! reads them instead of opening every sealed body again. Nothing of it reaches the disk, and
//! an entry wipes its texts when it goes.
//!
//! Built after the unlock, newest first, a slice at a time on the db queue ([`fill`]), so a
//! command sent meanwhile runs between two slices.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rayon::prelude::*;
use zeroize::Zeroize;

use crate::db::{self, Library, iso8601, lock};
use crate::error::{AppError, StorageError};
use crate::folders::model::NoteFolder;
use crate::notes::kind::NoteKind;
use crate::notes::model::Note;
use crate::notes::store;
use crate::notes::view::{self, Card, Criteria, Decorations, Facets, Folded, NotesQuery};
use crate::{Engine, EngineEvent};

/// Notes read and opened per job of the queue.
#[cfg(not(test))]
const SLICE: i64 = 2_000;
#[cfg(test)]
const SLICE: i64 = 3;

/// A note as the index holds it. Never changed in place: a write replaces the `Arc`.
#[derive(Debug)]
pub struct IndexedNote {
    pub note: Note,
    pub folded: Folded,
}

impl IndexedNote {
    pub(crate) fn of(note: Note) -> Self {
        let folded = Folded::of(&note);
        Self { note, folded }
    }
}

impl Drop for IndexedNote {
    fn drop(&mut self) {
        let Note {
            title,
            content,
            source,
            tags,
            items,
            placeholder_values,
            ..
        } = &mut self.note;
        title.zeroize();
        content.zeroize();
        source.zeroize();
        tags.zeroize();
        for item in items.iter_mut() {
            item.text.zeroize();
        }
        wipe_values(placeholder_values);
        let Folded {
            title,
            tags,
            content,
            items,
            source,
        } = &mut self.folded;
        title.zeroize();
        tags.zeroize();
        content.zeroize();
        items.zeroize();
        source.zeroize();
    }
}

fn wipe_values(values: &mut BTreeMap<String, String>) {
    for (mut name, mut value) in std::mem::take(values) {
        name.zeroize();
        value.zeroize();
    }
}

/// What a write touched, for the index to read again (`Engine::write`).
#[derive(Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one flag a decoration the index keeps, read again whole"
)]
pub struct Changed {
    /// Notes whose row or side tables changed; one no longer live leaves the index.
    pub notes: Vec<String>,
    pub attachments: bool,
    pub folders: bool,
    pub globals: bool,
    /// Too many notes to name: the next read builds the index again.
    pub rebuild: bool,
}

impl Changed {
    pub fn notes(ids: impl IntoIterator<Item = String>) -> Self {
        Self {
            notes: ids.into_iter().collect(),
            ..Self::default()
        }
    }

    pub fn everything() -> Self {
        Self {
            rebuild: true,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct NoteIndex {
    /// The library it holds (`Library::number`); `None` before an unlock and after a switch.
    library: Option<u64>,
    notes: HashMap<String, Arc<IndexedNote>>,
    /// Where the next slice starts: the `updated_at` and id of the last note read. `None` once
    /// every note is in.
    next: Option<(String, String)>,
    complete: bool,
    /// A [`fill`] is bringing the rest: a list answers with what is in.
    filling: bool,
    attachment_counts: HashMap<String, u32>,
    /// Every folder of the library, by id, as a card's chip names it.
    folders: HashMap<String, NoteFolder>,
    /// The global `{{field}}` values, sealed on disk.
    globals: BTreeMap<String, String>,
    /// What [`Self::facets`] counted, by space, until a note changes: a count walks every note,
    /// and every list asks for one.
    counted: RefCell<HashMap<Option<String>, Facets>>,
}

impl Drop for NoteIndex {
    fn drop(&mut self) {
        wipe_values(&mut self.globals);
        wipe_folders(&mut self.folders);
    }
}

fn wipe_folders(folders: &mut HashMap<String, NoteFolder>) {
    for folder in folders.values_mut() {
        folder.name.zeroize();
        folder.path.zeroize();
    }
}

impl NoteIndex {
    /// Empties it: another library is opened, or a copy put back. The entries wipe themselves.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Starts on `library`, with its decorations and no note yet, unless it holds it already.
    pub(crate) fn start(&mut self, library: &mut Library) -> Result<(), StorageError> {
        if self.library == Some(library.number()) {
            return Ok(());
        }
        self.clear();
        self.attachment_counts = crate::attachments::store::counts(library.db())?;
        self.folders = crate::folders::store::by_id(library, None)?;
        self.globals = store::global_placeholder_values(library)?;
        self.library = Some(library.number());
        Ok(())
    }

    /// Reads the next slice; `false` once there is nothing left to read, or when `library` is
    /// not the one this index was started on.
    pub(crate) fn next_slice(&mut self, library: &mut Library) -> Result<bool, StorageError> {
        if self.complete || self.library != Some(library.number()) {
            return Ok(false);
        }
        let notes = store::newest(library, self.next.as_ref(), SLICE)?;
        let read = notes.len();
        if let Some(last) = notes.last() {
            self.next = Some((iso8601::format(last.updated_at), last.id.clone()));
        }
        let entries: Vec<IndexedNote> = notes.into_par_iter().map(IndexedNote::of).collect();
        for entry in entries {
            self.notes.insert(entry.note.id.clone(), Arc::new(entry));
        }
        self.counted.get_mut().clear();
        self.complete = i64::try_from(read).unwrap_or(i64::MAX) < SLICE;
        self.filling &= !self.complete;
        Ok(!self.complete)
    }

    /// Reads again what `changed` names. An index not started on `library` has nothing to
    /// keep true: the next read builds it whole.
    pub(crate) fn refresh(
        &mut self,
        library: &mut Library,
        changed: &Changed,
    ) -> Result<(), StorageError> {
        if self.library != Some(library.number()) {
            return Ok(());
        }
        if changed.rebuild {
            self.clear();
            return Ok(());
        }
        if changed.attachments {
            self.attachment_counts = crate::attachments::store::counts(library.db())?;
        }
        if changed.folders {
            wipe_folders(&mut self.folders);
            self.folders = crate::folders::store::by_id(library, None)?;
        }
        if changed.globals {
            wipe_values(&mut self.globals);
            self.globals = store::global_placeholder_values(library)?;
        }
        if !changed.notes.is_empty() {
            let fresh = store::live(library, &changed.notes)?;
            for id in &changed.notes {
                self.notes.remove(id);
            }
            for note in fresh {
                self.notes
                    .insert(note.id.clone(), Arc::new(IndexedNote::of(note)));
            }
            self.counted.get_mut().clear();
        }
        Ok(())
    }

    /// Whether this index holds what one built now from `library` would: the tests' check that
    /// no write forgot to say what it changed. One not started on `library` has nothing to be
    /// wrong about. `Err` says the first difference.
    #[doc(hidden)]
    pub fn matches(&self, library: &mut Library) -> Result<(), String> {
        if self.library != Some(library.number()) {
            return Ok(());
        }
        let mut fresh = Self::default();
        fresh.start(library).map_err(|error| error.to_string())?;
        while fresh
            .next_slice(library)
            .map_err(|error| error.to_string())?
        {}

        let mut ids: Vec<&String> = self.notes.keys().collect();
        let mut expected: Vec<&String> = fresh.notes.keys().collect();
        ids.sort();
        expected.sort();
        if ids != expected {
            return Err(format!("notes {ids:?}, expected {expected:?}"));
        }
        for (id, entry) in &fresh.notes {
            if self.notes[id].note != entry.note {
                return Err(format!("note {id} differs"));
            }
        }
        if self.attachment_counts != fresh.attachment_counts {
            return Err("attachment counts differ".to_string());
        }
        if self.folders != fresh.folders {
            return Err("folders differ".to_string());
        }
        if self.globals != fresh.globals {
            return Err("global values differ".to_string());
        }
        Ok(())
    }

    /// The whole index of `library`, whatever was read of it so far: a read waits for no slice.
    pub(crate) fn ready(&mut self, library: &mut Library) -> Result<(), StorageError> {
        self.start(library)?;
        while self.next_slice(library)? {}
        Ok(())
    }

    /// What a list needs before it answers: the first slice while a [`fill`] brings the rest,
    /// everything otherwise. Reading the rest here would keep the first cards for the last note.
    pub(crate) fn enough_to_list(&mut self, library: &mut Library) -> Result<(), StorageError> {
        if !self.filling {
            return self.ready(library);
        }
        if self.notes.is_empty() {
            self.next_slice(library)?;
        }
        Ok(())
    }

    /// What `notes::store::fetch` answers, from memory: the notes the space, the folders, the
    /// quick filter and the rails keep, edited last first, and the facets of the space.
    pub(crate) fn select(
        &self,
        query: &NotesQuery,
        folders: Option<&HashSet<String>>,
    ) -> (Vec<&Arc<IndexedNote>>, Facets) {
        let criteria = Criteria::from(query);
        let mut kept: Vec<&Arc<IndexedNote>> = self
            .notes
            .values()
            .filter(|entry| {
                let note = &entry.note;
                query
                    .space_id
                    .as_ref()
                    .is_none_or(|space| &note.space_id == space)
                    && folders.is_none_or(|ids| {
                        note.folder_id.as_ref().is_some_and(|id| ids.contains(id))
                    })
                    && criteria.passes_rails(note)
            })
            .collect();
        kept.sort_by(|a, b| {
            b.note
                .updated_at
                .cmp(&a.note.updated_at)
                .then_with(|| a.note.id.cmp(&b.note.id))
        });
        (kept, self.facets(query.space_id.as_deref()))
    }

    /// Counted as the SQL counted them, a space or every one. ⚠️ Tags that differ only in case
    /// are one, as under `COLLATE NOCASE`, named by their smallest spelling.
    pub(crate) fn facets(&self, space_id: Option<&str>) -> Facets {
        let space = space_id.map(str::to_owned);
        if let Some(counted) = self.counted.borrow().get(&space) {
            return counted.clone();
        }
        let counted = self.count_facets(space_id);
        self.counted.borrow_mut().insert(space, counted.clone());
        counted
    }

    fn count_facets(&self, space_id: Option<&str>) -> Facets {
        let mut tags: BTreeMap<String, (String, i64)> = BTreeMap::new();
        let mut languages: BTreeMap<&str, i64> = BTreeMap::new();
        let mut kinds: HashMap<&str, i64> = HashMap::new();
        let mut priorities: HashMap<&str, i64> = HashMap::new();
        let notes = self
            .notes
            .values()
            .map(|entry| &entry.note)
            .filter(|note| space_id.is_none_or(|space| note.space_id == space));
        for note in notes {
            for tag in &note.tags {
                let (spelling, count) = tags
                    .entry(tag.to_ascii_lowercase())
                    .or_insert_with(|| (tag.clone(), 0));
                if tag < spelling {
                    spelling.clone_from(tag);
                }
                *count += 1;
            }
            if note.kind == NoteKind::Snippet {
                *languages.entry(note.language.as_str()).or_default() += 1;
            }
            *kinds.entry(note.kind.as_str()).or_default() += 1;
            *priorities.entry(note.priority.as_str()).or_default() += 1;
        }
        let rows = |counts: HashMap<&str, i64>| -> Vec<(String, i64)> {
            counts
                .into_iter()
                .map(|(value, count)| (value.to_string(), count))
                .collect()
        };
        Facets {
            tags: view::count_tags(tags.into_values().collect()),
            languages: view::count_languages(
                &languages
                    .into_iter()
                    .map(|(value, count)| (value.to_string(), count))
                    .collect::<Vec<_>>(),
            ),
            kinds: view::count_kinds(&rows(kinds)),
            priorities: view::count_priorities(&rows(priorities)),
        }
    }

    /// What a card carries beside its note, for the whole library.
    pub(crate) fn decorations(&self) -> Arc<Decorations> {
        Arc::new(Decorations {
            attachment_counts: self.attachment_counts.clone(),
            folders: self.folders.clone(),
            globals: self.globals.clone(),
        })
    }

    pub fn len(&self) -> usize {
        self.notes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    pub fn get(&self, id: &str) -> Option<&Arc<IndexedNote>> {
        self.notes.get(id)
    }
}

/// The cards of `entries` that answer `needle`, in their order, each with the quote of a match
/// found elsewhere than in its title. Searched in parallel; nothing is copied.
pub(crate) fn search(entries: &[&Arc<IndexedNote>], needle: &str) -> Vec<Card> {
    let card = |entry: &Arc<IndexedNote>, hit| Card::new(Arc::clone(entry), hit);
    if needle.is_empty() {
        return entries.iter().map(|entry| card(entry, None)).collect();
    }
    entries
        .par_iter()
        .filter_map(|entry| {
            view::answers(&entry.note, &entry.folded, needle).map(|hit| card(entry, hit))
        })
        .collect()
}

/// Fills the index of the library just unlocked, a slice a job, saying how far it got. Stops
/// when the index is complete, or another library was opened meanwhile.
/// In the job that opens the library, before anything can ask for a list: a [`fill`] follows.
pub fn announce(engine: &Engine) -> Result<(), AppError> {
    let mut library = lock(&engine.db)?;
    let mut index = engine.index()?;
    index.start(&mut library)?;
    index.filling = true;
    Ok(())
}

fn give_up(engine: &Engine) {
    if let Ok(mut index) = engine.index() {
        index.filling = false;
    }
}

pub async fn fill(engine: Arc<Engine>) {
    let total = db::run(Arc::clone(&engine), |engine| {
        let mut library = lock(&engine.db)?;
        let total = store::count_live(&mut library)?;
        engine.index()?.start(&mut library)?;
        Ok(total)
    })
    .await;
    let Ok(total) = total else {
        give_up(&engine);
        return;
    };
    let total = u32::try_from(total).unwrap_or(u32::MAX);
    loop {
        let read = db::run(Arc::clone(&engine), |engine| {
            let mut library = lock(&engine.db)?;
            let mut index = engine.index()?;
            let more = index.next_slice(&mut library)?;
            if !more {
                library.map_less()?;
            }
            let done = u32::try_from(index.len()).unwrap_or(u32::MAX);
            Ok((more, done, index.is_complete()))
        })
        .await;
        match read {
            Ok((true, done, _)) => engine.emit(EngineEvent::IndexProgress { done, total }),
            Ok((false, _, complete)) => {
                if complete {
                    engine.emit(EngineEvent::IndexReady);
                }
                return;
            }
            Err(error) => {
                log::warn!("The notes index stopped filling: {}", error.for_log());
                give_up(&engine);
                return;
            }
        }
    }
}

#[cfg(test)]
mod oracle;

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeDelta, Utc};

    use super::*;
    use crate::attachments::model::Attachment;
    use crate::db::open_in_memory;
    use crate::notes::fixtures::{NOW, at};
    use crate::notes::language::Language;
    use crate::notes::model::{NoteDraft, NoteLifecycle, NotePatch};
    use crate::notes::priority::Priority;
    use crate::notes::view::{Grouping, NoteFilter, NoteOrder};

    struct Shelf {
        library: Library,
        space: String,
    }

    fn shelf() -> Shelf {
        let mut library = open_in_memory().unwrap();
        let space = crate::spaces::store::create(&mut library, "Work")
            .unwrap()
            .id;
        Shelf { library, space }
    }

    fn minutes(n: i64) -> DateTime<Utc> {
        at(NOW) + TimeDelta::minutes(n)
    }

    fn draft(space: &str, title: &str) -> NoteDraft {
        NoteDraft {
            space_id: space.into(),
            folder_id: None,
            title: title.into(),
            language: Language::Sh,
            content: format!("echo {title}"),
            source: String::new(),
            tags: Vec::new(),
            pinned: false,
            lifecycle: NoteLifecycle::Permanent,
            kind: NoteKind::Snippet,
            priority: Priority::None,
            items: Vec::new(),
        }
    }

    impl Shelf {
        /// A note edited `minutes` after the reference instant: the higher, the newer.
        fn note(&mut self, title: &str, minute: i64) -> String {
            let space = self.space.clone();
            store::create(&mut self.library, draft(&space, title), minutes(minute))
                .unwrap()
                .id
        }

        fn written(&mut self, draft: NoteDraft) -> String {
            store::create(&mut self.library, draft, minutes(0))
                .unwrap()
                .id
        }

        fn full_index(&mut self) -> NoteIndex {
            let mut index = NoteIndex::default();
            index.ready(&mut self.library).unwrap();
            index
        }
    }

    fn titles(index: &NoteIndex) -> Vec<String> {
        let mut titles: Vec<String> = index
            .notes
            .values()
            .map(|entry| entry.note.title.clone())
            .collect();
        titles.sort();
        titles
    }

    fn query(space: Option<&str>) -> NotesQuery {
        NotesQuery {
            space_id: space.map(str::to_owned),
            folder_id: None,
            search: String::new(),
            filter: NoteFilter::All,
            tags: Vec::new(),
            languages: Vec::new(),
            kinds: Vec::new(),
            priorities: Vec::new(),
            order: NoteOrder::default(),
            grouping: Grouping::default(),
            ranked: false,
            now: at(NOW),
            tz_offset_minutes: 0,
            pinned_first: true,
        }
    }

    fn selected(
        index: &NoteIndex,
        request: &NotesQuery,
        folders: Option<&HashSet<String>>,
    ) -> Vec<String> {
        index
            .select(request, folders)
            .0
            .iter()
            .map(|entry| entry.note.title.clone())
            .collect()
    }

    // --- Filling.

    #[test]
    fn starting_reads_the_decorations_and_no_note_yet() {
        let mut shelf = shelf();
        shelf.note("a", 0);
        store::replace_global_placeholder_values(
            &mut shelf.library,
            &[("host".to_string(), "db".to_string())].into(),
        )
        .unwrap();
        let mut index = NoteIndex::default();

        index.start(&mut shelf.library).unwrap();

        assert!(index.is_empty());
        assert!(!index.is_complete());
        assert_eq!(index.decorations().globals["host"], "db");
    }

    #[test]
    fn slices_read_the_newest_notes_first_until_one_comes_short() {
        let mut shelf = shelf();
        for minute in 1..=7 {
            shelf.note(&format!("n{minute}"), minute);
        }
        let mut index = NoteIndex::default();
        index.start(&mut shelf.library).unwrap();

        assert!(index.next_slice(&mut shelf.library).unwrap());
        assert_eq!(titles(&index), ["n5", "n6", "n7"]);
        assert!(index.next_slice(&mut shelf.library).unwrap());
        assert_eq!(index.len(), 6);
        assert!(!index.next_slice(&mut shelf.library).unwrap());
        assert_eq!(index.len(), 7);
        assert!(index.is_complete());
        assert!(!index.next_slice(&mut shelf.library).unwrap());
    }

    #[test]
    fn a_library_of_whole_slices_ends_on_an_empty_one() {
        let mut shelf = shelf();
        for minute in 1..=6 {
            shelf.note(&format!("n{minute}"), minute);
        }
        let mut index = NoteIndex::default();
        index.start(&mut shelf.library).unwrap();

        let answers: Vec<bool> = (0..3)
            .map(|_| index.next_slice(&mut shelf.library).unwrap())
            .collect();

        assert_eq!(answers, [true, true, false]);
        assert!(index.is_complete());
        assert_eq!(index.len(), 6);
    }

    #[test]
    fn notes_edited_in_the_same_instant_are_each_read_once() {
        let mut shelf = shelf();
        for n in 0..5 {
            shelf.note(&format!("n{n}"), 0);
        }

        let index = shelf.full_index();

        assert_eq!(titles(&index), ["n0", "n1", "n2", "n3", "n4"]);
    }

    #[test]
    fn a_trashed_note_is_not_indexed() {
        let mut shelf = shelf();
        let gone = shelf.note("gone", 0);
        shelf.note("kept", 1);
        store::trash::trash(&mut shelf.library, &gone, minutes(2)).unwrap();

        assert_eq!(titles(&shelf.full_index()), ["kept"]);
    }

    #[test]
    fn an_index_reads_nothing_of_a_library_it_was_not_started_on() {
        let mut first = shelf();
        let mut second = shelf();
        second.note("elsewhere", 0);
        let mut index = NoteIndex::default();
        index.start(&mut first.library).unwrap();

        assert!(!index.next_slice(&mut second.library).unwrap());
        assert!(index.is_empty());
    }

    #[test]
    fn starting_again_keeps_the_same_library_and_drops_another() {
        let mut first = shelf();
        first.note("a", 0);
        let mut second = shelf();
        let mut index = first.full_index();

        index.start(&mut first.library).unwrap();
        assert_eq!(index.len(), 1);

        index.start(&mut second.library).unwrap();
        assert!(index.is_empty());
    }

    #[test]
    fn a_list_asked_while_filling_answers_with_the_first_slice_alone() {
        let mut shelf = shelf();
        for minute in 1..=5 {
            shelf.note(&format!("n{minute}"), minute);
        }
        let mut index = NoteIndex::default();
        index.start(&mut shelf.library).unwrap();
        index.filling = true;

        index.enough_to_list(&mut shelf.library).unwrap();
        assert_eq!(index.len(), 3);
        index.enough_to_list(&mut shelf.library).unwrap();
        assert_eq!(index.len(), 3);

        index.filling = false;
        index.enough_to_list(&mut shelf.library).unwrap();
        assert_eq!(index.len(), 5);
    }

    #[test]
    fn the_last_slice_ends_the_filling() {
        let mut shelf = shelf();
        shelf.note("a", 0);
        let mut index = NoteIndex::default();
        index.start(&mut shelf.library).unwrap();
        index.filling = true;

        index.next_slice(&mut shelf.library).unwrap();

        assert!(!index.filling);
    }

    // --- Kept true after a write.

    #[test]
    fn a_note_named_as_changed_is_read_again_or_dropped() {
        let mut shelf = shelf();
        let edited = shelf.note("before", 0);
        let trashed = shelf.note("trashed", 0);
        let mut index = shelf.full_index();
        let retitle = NotePatch {
            title: Some("after".into()),
            ..NotePatch::default()
        };
        store::update(&mut shelf.library, &edited, &retitle, minutes(1)).unwrap();
        store::trash::trash(&mut shelf.library, &trashed, minutes(1)).unwrap();
        let created = shelf.note("new", 2);

        let changed = Changed::notes([edited, trashed, created]);
        index.refresh(&mut shelf.library, &changed).unwrap();

        assert_eq!(titles(&index), ["after", "new"]);
        assert_eq!(index.matches(&mut shelf.library), Ok(()));
    }

    #[test]
    fn the_decorations_named_as_changed_are_read_again() {
        let mut shelf = shelf();
        let id = shelf.note("a", 0);
        let mut index = shelf.full_index();
        let space = shelf.space.clone();
        crate::folders::store::create(&mut shelf.library, &space, None, "Infra", minutes(1))
            .unwrap();
        store::replace_global_placeholder_values(
            &mut shelf.library,
            &[("host".to_string(), "db".to_string())].into(),
        )
        .unwrap();
        let attachment = Attachment {
            id: "a-1".into(),
            note_id: id.clone(),
            file_name: "x.txt".into(),
            mime_type: "text/plain".into(),
            byte_size: 1,
            created_at: minutes(1),
        };
        let (db, vault) = shelf.library.split();
        crate::attachments::store::create(db, vault, &attachment).unwrap();

        let changed = Changed {
            attachments: true,
            folders: true,
            globals: true,
            ..Changed::default()
        };
        index.refresh(&mut shelf.library, &changed).unwrap();

        let decorations = index.decorations();
        assert_eq!(decorations.attachment_counts[&id], 1);
        assert_eq!(decorations.folders.len(), 1);
        assert_eq!(decorations.globals["host"], "db");
        assert_eq!(index.matches(&mut shelf.library), Ok(()));
    }

    #[test]
    fn a_change_too_wide_to_name_empties_the_index_for_the_next_read() {
        let mut shelf = shelf();
        shelf.note("a", 0);
        let mut index = shelf.full_index();

        index
            .refresh(&mut shelf.library, &Changed::everything())
            .unwrap();

        assert!(index.is_empty());
        assert!(!index.is_complete());
    }

    #[test]
    fn a_change_to_another_library_is_none_of_its_business() {
        let mut first = shelf();
        first.note("a", 0);
        let mut second = shelf();
        let mut index = first.full_index();

        index
            .refresh(&mut second.library, &Changed::everything())
            .unwrap();

        assert_eq!(index.len(), 1);
    }

    #[test]
    fn a_write_left_undeclared_is_told_by_its_first_difference() {
        let mut shelf = shelf();
        let id = shelf.note("before", 0);
        let index = shelf.full_index();
        let retitle = NotePatch {
            title: Some("after".into()),
            ..NotePatch::default()
        };
        store::update(&mut shelf.library, &id, &retitle, minutes(1)).unwrap();
        let mut other = self::shelf();

        assert_eq!(
            index.matches(&mut shelf.library),
            Err(format!("note {id} differs"))
        );
        assert_eq!(index.matches(&mut other.library), Ok(()));
    }

    #[test]
    fn a_decoration_left_undeclared_is_told_by_name() {
        let mut shelf = shelf();
        let id = shelf.note("a", 0);
        let space = shelf.space.clone();

        let index = shelf.full_index();
        crate::folders::store::create(&mut shelf.library, &space, None, "Infra", minutes(1))
            .unwrap();
        assert_eq!(
            index.matches(&mut shelf.library),
            Err("folders differ".to_string())
        );

        let index = shelf.full_index();
        store::replace_global_placeholder_values(
            &mut shelf.library,
            &[("host".to_string(), "db".to_string())].into(),
        )
        .unwrap();
        assert_eq!(
            index.matches(&mut shelf.library),
            Err("global values differ".to_string())
        );

        let index = shelf.full_index();
        let attachment = Attachment {
            id: "a-1".into(),
            note_id: id,
            file_name: "x.txt".into(),
            mime_type: "text/plain".into(),
            byte_size: 1,
            created_at: minutes(1),
        };
        let (db, vault) = shelf.library.split();
        crate::attachments::store::create(db, vault, &attachment).unwrap();
        assert_eq!(
            index.matches(&mut shelf.library),
            Err("attachment counts differ".to_string())
        );
    }

    #[test]
    fn a_note_missing_from_the_index_is_told_too() {
        let mut shelf = shelf();
        shelf.note("a", 0);
        let index = shelf.full_index();
        shelf.note("b", 1);

        assert!(
            index
                .matches(&mut shelf.library)
                .unwrap_err()
                .starts_with("notes ")
        );
    }

    // --- Reading it.

    #[test]
    fn a_selection_keeps_the_space_and_runs_from_the_last_edit_then_the_id() {
        let mut shelf = shelf();
        shelf.note("old", 0);
        let mut tie = [
            (shelf.note("b-new", 5), "b-new"),
            (shelf.note("a-new", 5), "a-new"),
        ];
        let elsewhere = crate::spaces::store::create(&mut shelf.library, "Home")
            .unwrap()
            .id;
        shelf.written(draft(&elsewhere, "home"));
        let index = shelf.full_index();
        let space = shelf.space.clone();
        tie.sort();

        let expected: Vec<&str> = tie.iter().map(|(_, title)| *title).chain(["old"]).collect();
        assert_eq!(selected(&index, &query(Some(&space)), None), expected);
        assert_eq!(selected(&index, &query(None), None).len(), 4);
    }

    #[test]
    fn a_selection_keeps_the_notes_filed_in_the_folders_given_and_the_rails() {
        let mut shelf = shelf();
        let space = shelf.space.clone();
        let folder =
            crate::folders::store::create(&mut shelf.library, &space, None, "Infra", minutes(0))
                .unwrap()
                .id;
        shelf.written(NoteDraft {
            folder_id: Some(folder.clone()),
            pinned: true,
            ..draft(&space, "filed")
        });
        shelf.written(draft(&space, "loose"));
        let index = shelf.full_index();
        let pinned = NotesQuery {
            filter: NoteFilter::Pinned,
            ..query(None)
        };

        assert_eq!(
            selected(&index, &query(None), Some(&[folder].into())),
            ["filed"]
        );
        assert_eq!(selected(&index, &pinned, None), ["filed"]);
    }

    #[test]
    fn facets_count_the_space_s_notes_by_folded_tag_alike_but_for_case_as_one() {
        let mut shelf = shelf();
        let space = shelf.space.clone();
        shelf.written(NoteDraft {
            tags: vec!["ops".into()],
            ..draft(&space, "a")
        });
        shelf.written(NoteDraft {
            tags: vec!["OPS".into(), "ci".into()],
            kind: NoteKind::Note,
            ..draft(&space, "b")
        });
        let elsewhere = crate::spaces::store::create(&mut shelf.library, "Home")
            .unwrap()
            .id;
        shelf.written(NoteDraft {
            tags: vec!["home".into()],
            ..draft(&elsewhere, "c")
        });
        let index = shelf.full_index();

        let facets = index.facets(Some(&space));

        let tags: Vec<_> = facets
            .tags
            .iter()
            .map(|tag| (tag.value.as_str(), tag.count))
            .collect();
        assert_eq!(tags, [("ci", 1), ("OPS", 2)]);
        assert_eq!(
            facets.languages,
            view::count_languages(&[("sh".to_string(), 1)])
        );
        assert_eq!(
            facets.kinds[1],
            view::FacetCount {
                value: NoteKind::Note,
                count: 1
            }
        );
        assert_eq!(index.facets(None).tags.len(), 3);
    }

    #[test]
    fn facets_follow_a_note_read_again() {
        let mut shelf = shelf();
        let id = shelf.note("a", 0);
        let mut index = shelf.full_index();
        assert!(index.facets(None).tags.is_empty());
        let tag = NotePatch {
            tags: Some(vec!["ops".into()]),
            ..NotePatch::default()
        };
        store::update(&mut shelf.library, &id, &tag, minutes(1)).unwrap();

        index
            .refresh(&mut shelf.library, &Changed::notes([id]))
            .unwrap();

        assert_eq!(index.facets(None).tags[0].value, "ops");
    }

    #[test]
    fn a_search_keeps_the_notes_that_answer_in_their_order_with_their_quote() {
        let mut shelf = shelf();
        shelf.note("psql", 2);
        shelf.note("redis", 1);
        let quoted = shelf.note("deploy", 0);
        let space = shelf.space.clone();
        store::update(
            &mut shelf.library,
            &quoted,
            &NotePatch {
                content: Some("psql -h db".into()),
                ..NotePatch::default()
            },
            minutes(0),
        )
        .unwrap();
        let index = shelf.full_index();
        let (entries, _) = index.select(&query(Some(&space)), None);

        let found = search(&entries, "psql");
        let everything = search(&entries, "");

        let titles: Vec<_> = found.iter().map(|card| card.title.clone()).collect();
        assert_eq!(titles, ["psql", "deploy"]);
        assert!(found[0].hit.is_none());
        assert_eq!(found[1].hit.as_ref().unwrap().excerpt, "psql -h db");
        assert_eq!(everything.len(), 3);
        assert!(everything.iter().all(|card| card.hit.is_none()));
    }

    #[test]
    fn a_note_is_found_by_its_id() {
        let mut shelf = shelf();
        let id = shelf.note("a", 0);
        let index = shelf.full_index();

        assert_eq!(
            index.get(&id).map(|entry| entry.note.title.as_str()),
            Some("a")
        );
        assert!(index.get("missing").is_none());
    }

    // --- Kept from the tests before.

    #[test]
    fn an_entry_holds_the_note_as_the_store_reads_it_and_its_folded_text() {
        let mut shelf = shelf();
        let id = shelf.note("Écrite", 0);
        let index = shelf.full_index();

        let entry = index.get(&id).unwrap();

        assert_eq!(entry.note, store::get(&mut shelf.library, &id).unwrap());
        assert_eq!(entry.folded.title, "ecrite");
    }

    /// Sorting itself, SQLite read every sealed body before the first row (1.76 s).
    #[test]
    fn a_slice_is_read_in_the_order_of_the_updated_at_index() {
        use diesel::prelude::*;

        #[derive(QueryableByName)]
        struct Step {
            #[diesel(sql_type = diesel::sql_types::Text)]
            detail: String,
        }

        let mut shelf = shelf();
        let plan: Vec<String> = diesel::sql_query(
            "EXPLAIN QUERY PLAN SELECT * FROM notes WHERE deleted_at IS NULL \
             AND (updated_at < '9' OR (updated_at = '9' AND id > 'a')) \
             ORDER BY updated_at DESC, id ASC LIMIT 2000",
        )
        .load::<Step>(shelf.library.db())
        .unwrap()
        .into_iter()
        .map(|step| step.detail)
        .collect();

        assert!(
            plan.iter().any(|step| step.contains("notes_updated_at")),
            "{plan:?}"
        );
        assert!(
            !plan
                .iter()
                .any(|step| step == "USE TEMP B-TREE FOR ORDER BY"),
            "{plan:?}"
        );
    }

    /// Nothing of the index reaches the disk, and what it held is wiped when it goes.
    #[test]
    fn a_value_map_let_go_is_left_empty() {
        let mut values = BTreeMap::from([("host".to_string(), "prod.example".to_string())]);

        wipe_values(&mut values);

        assert!(values.is_empty());
    }
}
