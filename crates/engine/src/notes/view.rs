use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, TimeDelta, Utc};
use unicode_normalization::char::{decompose_canonical, is_combining_mark};

use super::kind::NoteKind;
use super::language::Language;
use super::model::{self, DisplayNote, Note, NoteLifecycle};
use super::priority::Priority;
use crate::count::saturating_u32;
use crate::folders::model::NoteFolder;
use crate::index::IndexedNote;

#[derive(Debug, Clone)]
pub struct NotesQuery {
    /// `None` = every space: a choice, not an absence of one.
    pub space_id: Option<String>,
    /// `None` = every folder, filed or not. No "unfiled" filter: the absence of a chip already
    /// says it.
    pub folder_id: Option<String>,
    pub search: String,
    pub filter: NoteFilter,
    /// A note passes if it carries at least one of these tags.
    pub tags: Vec<String>,
    pub languages: Vec<Language>,
    pub kinds: Vec<NoteKind>,
    pub priorities: Vec<Priority>,
    /// Left out by the palette: the modification date, newest first.
    pub order: NoteOrder,
    pub grouping: Grouping,
    /// The palette's order: how the title answers the search, the last edit breaking ties.
    pub ranked: bool,
    pub now: DateTime<Utc>,
    /// `Date#getTimezoneOffset()`, whose sign is the opposite of the offset (−120 for
    /// UTC+2). Sections reason in local days.
    pub tz_offset_minutes: i32,
    /// Their own section when the view is chronological, the head of the list when flat.
    pub pinned_first: bool,
}

/// What the list view is ordered by. The board keeps the places its cards were given.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoteOrder {
    pub key: SortKey,
    pub direction: SortDirection,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortKey {
    #[default]
    Modified,
    Created,
    Priority,
    /// The kind, then the language.
    Format,
    Title,
}

/// How the list view gathers its cards. A search or a facet still makes one flat list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Grouping {
    #[default]
    Date,
    Priority,
    Format,
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortDirection {
    #[default]
    Descending,
    Ascending,
}

/// `Untriaged` = notes with a deadline, those whose fate is not decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteFilter {
    All,
    Pinned,
    Untriaged,
}

/// What the search, the quick filter and the four rails ask of a note, normalised once: the
/// list view narrows on it and the board dims on it, so the two cannot disagree on a match.
#[derive(Debug, Clone)]
pub struct Criteria {
    needle: String,
    filter: NoteFilter,
    tags: Vec<String>,
    languages: Vec<Language>,
    kinds: Vec<NoteKind>,
    priorities: Vec<Priority>,
}

impl Criteria {
    pub fn new(
        search: &str,
        filter: NoteFilter,
        tags: &[String],
        languages: &[Language],
        kinds: &[NoteKind],
        priorities: &[Priority],
    ) -> Self {
        Self {
            needle: fold(search.trim()),
            filter,
            tags: model::normalize_tags(tags),
            languages: languages.to_vec(),
            kinds: kinds.to_vec(),
            priorities: priorities.to_vec(),
        }
    }

    /// The search, trimmed and folded; empty when nothing is searched.
    pub fn needle(&self) -> &str {
        &self.needle
    }

    /// Whether the search or a rail narrows the notes. Not the quick filter, under which the
    /// list view keeps its sections.
    pub fn narrows(&self) -> bool {
        !self.needle.is_empty()
            || !self.tags.is_empty()
            || !self.languages.is_empty()
            || !self.kinds.is_empty()
            || !self.priorities.is_empty()
    }

    pub fn passes(&self, note: &Note) -> bool {
        self.passes_rails(note) && (self.needle.is_empty() || matches_search(note, &self.needle))
    }

    /// Everything but the search: the quick filter and the rails.
    pub fn passes_rails(&self, note: &Note) -> bool {
        let filter = match self.filter {
            NoteFilter::All => true,
            NoteFilter::Pinned => note.pinned,
            NoteFilter::Untriaged => matches!(note.lifecycle, NoteLifecycle::Expires { .. }),
        };

        // ASCII only, like the `COLLATE NOCASE` the list view filters with in SQL.
        let tags = self.tags.is_empty()
            || self.tags.iter().any(|wanted| {
                note.tags
                    .iter()
                    .any(|carried| carried.eq_ignore_ascii_case(wanted))
            });

        let languages = self.languages.is_empty()
            || (note.kind.has_language() && self.languages.contains(&note.language));
        let kinds = self.kinds.is_empty() || self.kinds.contains(&note.kind);
        let priorities = self.priorities.is_empty() || self.priorities.contains(&note.priority);

        filter && tags && languages && kinds && priorities
    }
}

impl From<&NotesQuery> for Criteria {
    fn from(query: &NotesQuery) -> Self {
        Self::new(
            &query.search,
            query.filter,
            &query.tags,
            &query.languages,
            &query.kinds,
            &query.priorities,
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct Facets {
    pub tags: Vec<FacetCount<String>>,
    pub languages: Vec<FacetCount<Language>>,
    pub kinds: Vec<FacetCount<NoteKind>>,
    pub priorities: Vec<FacetCount<Priority>>,
}

impl Facets {
    #[must_use]
    pub fn tag_names(&self) -> Vec<String> {
        self.tags.iter().map(|tag| tag.value.clone()).collect()
    }

    #[must_use]
    pub fn language_names(&self) -> Vec<Language> {
        self.languages
            .iter()
            .map(|language| language.value)
            .collect()
    }
}

/// How many of the space's notes carry a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FacetCount<T> {
    pub value: T,
    pub count: u32,
}

/// Every value in its declared order, zeros included: a chip keeps its place when its count
/// falls to nothing. `rows` is the column grouped and counted; a value this build does not
/// know counts nowhere.
fn counted<T: Copy>(
    every: &[T],
    stored: impl Fn(T) -> &'static str,
    rows: &[(String, i64)],
) -> Vec<FacetCount<T>> {
    every
        .iter()
        .map(|&value| FacetCount {
            value,
            count: rows
                .iter()
                .find(|(name, _)| name == stored(value))
                .map_or(0, |(_, count)| saturating_u32(*count)),
        })
        .collect()
}

pub fn count_kinds(rows: &[(String, i64)]) -> Vec<FacetCount<NoteKind>> {
    counted(&NoteKind::ALL, NoteKind::as_str, rows)
}

pub fn count_priorities(rows: &[(String, i64)]) -> Vec<FacetCount<Priority>> {
    counted(&Priority::ALL, Priority::as_str, rows)
}

/// The tags present, in the order they were read, each with its notes.
pub fn count_tags(rows: Vec<(String, i64)>) -> Vec<FacetCount<String>> {
    rows.into_iter()
        .map(|(value, count)| FacetCount {
            value,
            count: saturating_u32(count),
        })
        .collect()
}

/// A stored language this build does not know has no facet to offer.
pub fn count_languages(rows: &[(String, i64)]) -> Vec<FacetCount<Language>> {
    rows.iter()
        .filter_map(|(stored, count)| {
            stored.parse().ok().map(|value| FacetCount {
                value,
                count: saturating_u32(*count),
            })
        })
        .collect()
}

/// Sections gathered by date, priority or format, or all in one; or one flat list of matches,
/// which offers the create card only as a place to create in rather than a list of matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// Split on the creation date when the list is sorted by it, on the last edit otherwise:
    /// the sections and the order cannot disagree.
    Dated {
        by_creation: bool,
    },
    ByPriority,
    ByFormat,
    Whole,
    Flat {
        create_ghost: bool,
    },
}

#[derive(Debug, Clone)]
pub struct NotesView {
    pub sections: Vec<NoteSection>,
    /// The space's, not the current filter's: facets drawn from filtered notes would empty
    /// the rail on the first selection.
    pub available_tags: Vec<String>,
    pub available_languages: Vec<Language>,
    pub kind_counts: Vec<FacetCount<NoteKind>>,
    pub priority_counts: Vec<FacetCount<Priority>>,
    /// The notes each tag and each format holds, in the space: `available_*` in their order.
    pub tag_counts: Vec<FacetCount<String>>,
    pub language_counts: Vec<FacetCount<Language>>,
    pub is_filtering: bool,
    pub matched: u32,
    /// What a card carries beside its note, read by [`Self::display`].
    pub decorations: Arc<Decorations>,
    now: DateTime<Utc>,
    today: NaiveDate,
    by_creation: bool,
    opened_folder: Option<String>,
}

/// A note of the view: the index's own entry, shared rather than copied, and the quote of what
/// the search found in it. What its card draws is [`NotesView::display`], for the cards shown.
#[derive(Debug, Clone)]
pub struct Card {
    pub note: Arc<IndexedNote>,
    /// `None` outside a search, and for a note found by its own title.
    pub hit: Option<SearchHit>,
    /// What its card draws, cut once for this view: a Calcul sheet evaluated, a Note read whole.
    preview: OnceLock<DisplayNote>,
}

impl Card {
    pub fn new(note: Arc<IndexedNote>, hit: Option<SearchHit>) -> Self {
        Self {
            note,
            hit,
            preview: OnceLock::new(),
        }
    }
}

impl std::ops::Deref for Card {
    type Target = Note;

    fn deref(&self) -> &Note {
        &self.note.note
    }
}

/// No `Title` variant: a note found by its own title needs no excerpt, which would repeat the
/// biggest thing on the card. That case is `SearchMatch::Title`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchField {
    Tag,
    Body,
    Item,
    /// The context under the title: `PostgreSQL / production`.
    Source,
}

/// What made a note match, and where.
#[derive(Debug, Clone)]
pub struct SearchHit {
    pub field: SearchField,
    /// The matching line, not the whole body: a card has room for one.
    pub excerpt: String,
}

#[derive(Debug, Clone)]
pub struct NoteSection {
    pub key: NoteSectionKey,
    /// Unique among the sections, where the key is not: every format section is `format`.
    pub id: String,
    /// What a priority or a format section gathers, which the front names.
    pub group: Option<SectionGroup>,
    pub has_expiring_notes: bool,
    pub cards: Vec<Card>,
    pub show_create_ghost: bool,
}

/// A translation key on the front-end side: no readable label crosses the bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteSectionKey {
    Pinned,
    Today,
    Week,
    Older,
    Results,
    Priority,
    Format,
    All,
}

impl NoteSectionKey {
    fn as_str(self) -> &'static str {
        match self {
            Self::Pinned => "pinned",
            Self::Today => "today",
            Self::Week => "week",
            Self::Older => "older",
            Self::Results => "results",
            Self::Priority => "priority",
            Self::Format => "format",
            Self::All => "all",
        }
    }
}

/// Declared in the order the format sections run: snippets by language, then the other kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SectionGroup {
    Language {
        language: Language,
    },
    /// A Note or a todo list, whose kind is its format.
    Kind {
        kind: NoteKind,
    },
    Priority {
        priority: Priority,
    },
}

impl SectionGroup {
    fn format_of(note: &Note) -> Self {
        if note.kind.has_language() {
            Self::Language {
                language: note.language,
            }
        } else {
            Self::Kind { kind: note.kind }
        }
    }

    fn key(self) -> NoteSectionKey {
        match self {
            Self::Priority { .. } => NoteSectionKey::Priority,
            Self::Language { .. } | Self::Kind { .. } => NoteSectionKey::Format,
        }
    }

    fn id(self) -> String {
        match self {
            Self::Language { language } => format!("format-{language}"),
            Self::Kind { kind } => format!("format-{kind}"),
            Self::Priority { priority } => format!("priority-{priority}"),
        }
    }
}

impl NotesQuery {
    /// The same normalisation as on write, or a typed `#urgent` misses `urgent`.
    pub(crate) fn selected_tags(&self) -> Vec<String> {
        model::normalize_tags(&self.tags)
    }

    /// Which chip a card keeps: none for the folder opened, whose breadcrumb already names it,
    /// and the deepest folder's for a note from below it.
    pub fn keeps_chip(&self, folder_id: Option<&str>) -> bool {
        keeps_chip(self.folder_id.as_deref(), folder_id)
    }
}

fn keeps_chip(opened: Option<&str>, folder_id: Option<&str>) -> bool {
    folder_id.is_some() && folder_id != opened
}

impl NotesView {
    /// What `card`'s card draws: its footer, fields, chip and counter, and its body cut to a
    /// preview. Computed for the cards shown only, once for this view: a frame only reads it.
    pub fn display<'a>(&self, card: &'a Card) -> &'a DisplayNote {
        card.preview.get_or_init(|| self.cut(card))
    }

    fn cut(&self, card: &Card) -> DisplayNote {
        let mut note = model::decorate(card.note.note.clone(), self.now);
        note.search_hit.clone_from(&card.hit);
        if self.by_creation {
            note.dated_by_creation();
        }
        note.cut_to_preview(self.today);
        self.decorations.apply([&mut note]);
        if !keeps_chip(self.opened_folder.as_deref(), note.folder_id.as_deref()) {
            note.folder = None;
        }
        note
    }

    /// Every card of every section, in their order.
    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.sections.iter().flat_map(|section| &section.cards)
    }

    /// A section keeps the card a note is created from: empty, the view is a place to create in,
    /// not a search that found nothing.
    pub fn offers_creation(&self) -> bool {
        self.sections
            .iter()
            .any(|section| section.show_create_ghost)
    }
}

/// What a card carries beside its note, read from other tables, and so apart from [`build`],
/// which reads no database. The canvas, the board and a single note all go through `apply`.
#[derive(Debug, Clone, Default)]
pub struct Decorations {
    pub attachment_counts: HashMap<String, u32>,
    /// Every folder of the view's space; which chips a card keeps is the view's to say.
    pub folders: HashMap<String, NoteFolder>,
    pub globals: BTreeMap<String, String>,
}

impl Decorations {
    pub fn apply<'a>(&self, notes: impl IntoIterator<Item = &'a mut DisplayNote>) {
        for note in notes {
            note.attachment_count = self.attachment_counts.get(&note.id).copied().unwrap_or(0);
            note.folder = note
                .folder_id
                .as_ref()
                .and_then(|id| self.folders.get(id))
                .cloned();
            model::apply_global_defaults(note, &self.globals);
        }
    }
}

/// The view of `notes` read from the database, every one folded here: the path the index
/// replaced, kept as its oracle. Undecorated: set [`NotesView::decorations`] after.
pub fn build(notes: Vec<Note>, facets: Facets, request: &NotesQuery) -> NotesView {
    let needle = Criteria::from(request).needle().to_string();
    let cards = notes
        .into_iter()
        .filter_map(|note| {
            let entry = IndexedNote::of(note);
            let hit = if needle.is_empty() {
                None
            } else {
                answers(&entry.note, &entry.folded, &needle)?
            };
            Some(Card::new(Arc::new(entry), hit))
        })
        .collect();

    arrange(cards, facets, request, Arc::default())
}

/// [`build`] past the search, over the cards that answered it: the index searches its own
/// folded text, then comes here.
pub(crate) fn arrange(
    mut cards: Vec<Card>,
    facets: Facets,
    request: &NotesQuery,
    decorations: Arc<Decorations>,
) -> NotesView {
    let criteria = Criteria::from(request);
    let needle = criteria.needle();

    // A quick filter keeps the view chronological; a search, a facet or an opened folder
    // switches to a flat list. `build_sections` knows nothing of folders: the inside of one is
    // already sorted by being there.
    if request.ranked && !needle.is_empty() {
        rank_cards(&mut cards, needle);
    } else {
        order_cards(&mut cards, request.order);
    }

    let inside_folder = request.folder_id.is_some();
    let is_filtering = criteria.narrows() || inside_folder;

    // The ghost card rides on a flat view only when the folder is its whole reason: a place to
    // create in, not a list of matches.
    let layout = if is_filtering {
        Layout::Flat {
            create_ghost: !criteria.narrows(),
        }
    } else {
        match request.grouping {
            Grouping::Date => Layout::Dated {
                by_creation: request.order.key == SortKey::Created,
            },
            Grouping::Priority => Layout::ByPriority,
            Grouping::Format => Layout::ByFormat,
            Grouping::None => Layout::Whole,
        }
    };
    let matched = saturating_u32(cards.len());

    let offset = offset_from_minutes(request.tz_offset_minutes);

    NotesView {
        sections: build_sections(cards, layout, request.pinned_first, request.now, offset),
        available_tags: facets.tag_names(),
        available_languages: facets.language_names(),
        kind_counts: facets.kinds,
        priority_counts: facets.priorities,
        tag_counts: facets.tags,
        language_counts: facets.languages,
        is_filtering,
        matched,
        decorations,
        now: request.now,
        today: request.now.with_timezone(&offset).date_naive(),
        by_creation: request.order.key == SortKey::Created,
        opened_folder: request.folder_id.clone(),
    }
}

/// How well a title answers the search, lower first: all of it, its start, the start of one
/// of its words, anywhere in it; then a note found by its tags, body, items or context.
fn title_rank(title: &str, needle: &str) -> u8 {
    if title == needle {
        0
    } else if title.starts_with(needle) {
        1
    } else if title
        .split(|character: char| !character.is_alphanumeric())
        .any(|word| word.starts_with(needle))
    {
        2
    } else if title.contains(needle) {
        3
    } else {
        4
    }
}

/// `psql` opened the note edited last that held it in its body, not « Connexion psql ».
fn rank_cards(cards: &mut [Card], needle: &str) {
    let ranks: HashMap<String, u8> = cards
        .iter()
        .map(|card| (card.id.clone(), title_rank(&card.note.folded.title, needle)))
        .collect();
    cards.sort_by(|a, b| {
        ranks[&a.id]
            .cmp(&ranks[&b.id])
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Ties fall on the modification date, newest first, then the id: a card never swaps places
/// with its neighbour between two refreshes, whichever way the list runs.
fn order_cards(cards: &mut [Card], order: NoteOrder) {
    cards.sort_by(|a, b| {
        let primary = match order.key {
            SortKey::Modified => a.updated_at.cmp(&b.updated_at),
            SortKey::Created => a.created_at.cmp(&b.created_at),
            SortKey::Priority => a.priority.cmp(&b.priority),
            SortKey::Format => a
                .kind
                .cmp(&b.kind)
                .then_with(|| a.language.as_str().cmp(b.language.as_str())),
            // Folded, so that case and accents do not scatter them.
            SortKey::Title => a.note.folded.title.cmp(&b.note.folded.title),
        };
        let directed = match order.direction {
            SortDirection::Descending => primary.reverse(),
            SortDirection::Ascending => primary,
        };

        directed.then_with(|| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        })
    });
}

/// `needle` is expected folded and trimmed. Folded in Rust, not SQL: without ICU, `LOWER()`
/// only handles ASCII. The items count like the content, a todo list having no body. The
/// board reuses this rather than growing a second, subtly different match.
pub fn matches_search(note: &Note, needle: &str) -> bool {
    answers(note, &Folded::of(note), needle).is_some()
}

/// What a search reads of a note, folded: per query on a note just read, once by the index.
/// The body is the text the note shows, never its Markdown marks or a drawing's scene.
#[derive(Debug, Default)]
pub struct Folded {
    pub title: String,
    pub tags: Vec<String>,
    pub content: String,
    pub items: Vec<String>,
    pub source: String,
}

impl Folded {
    pub fn of(note: &Note) -> Self {
        Self {
            title: fold(&note.title),
            tags: note.tags.iter().map(|tag| fold(tag)).collect(),
            content: fold(&note.readable_body()),
            items: note.items.iter().map(|item| fold(&item.text)).collect(),
            source: fold(&note.source),
        }
    }
}

/// `None` when the note does not answer `needle`; `Some(None)` when the card already shows
/// what did, its title; otherwise the quote of what matched.
pub fn answers(note: &Note, folded: &Folded, needle: &str) -> Option<Option<SearchHit>> {
    let hit = |field, text: &str| {
        Some(Some(SearchHit {
            field,
            excerpt: clip(text),
        }))
    };
    if folded.title.contains(needle) {
        return Some(None);
    }

    if let Some(at) = folded.tags.iter().position(|tag| tag.contains(needle)) {
        return hit(SearchField::Tag, &note.tags[at]);
    }

    if folded.content.contains(needle)
        && let Some(line) = note
            .readable_body()
            .lines()
            .find(|line| contains_folded(line, needle))
    {
        return hit(SearchField::Body, line.trim());
    }

    if let Some(at) = folded.items.iter().position(|item| item.contains(needle)) {
        return hit(SearchField::Item, &note.items[at].text);
    }

    if folded.source.contains(needle) {
        return hit(SearchField::Source, &note.source);
    }
    None
}

/// A card shows one line, and a body may hold a minified payload on one.
const EXCERPT_CHARS: usize = 160;

/// Characters, not bytes: `s[..160]` panics in the middle of a `é`.
fn clip(text: &str) -> String {
    let mut clipped: String = text.chars().take(EXCERPT_CHARS).collect();
    if text.chars().nth(EXCERPT_CHARS).is_some() {
        clipped.push('…');
    }
    clipped
}

/// Lowercase and accent-free, so `etape` finds `Étape`, and symmetric since both sides come
/// through here. Only what a canonical decomposition separates is folded: `ø` and `ß` stay.
/// Decomposed per character rather than through `nfd()` over the string, whose lookahead
/// buffering buys nothing when every mark is dropped; the ASCII branches are the common case.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }

    let mut folded = String::with_capacity(text.len());

    for character in text.chars() {
        if character.is_ascii() {
            folded.push(character.to_ascii_lowercase());
        } else {
            decompose_canonical(character, |part| {
                if !is_combining_mark(part) {
                    folded.extend(part.to_lowercase());
                }
            });
        }
    }

    folded
}

/// Not a fold-as-you-compare scan: `str::contains` runs Two-Way, O(n+m), where a window scan
/// is O(n·m), and most notes do not match.
fn contains_folded(haystack: &str, needle: &str) -> bool {
    fold(haystack).contains(needle)
}

const A_WEEK: TimeDelta = TimeDelta::days(7);

const MAX_TZ_OFFSET_MINUTES: u32 = 14 * 60;

/// ⚠️ The sign flips: JavaScript counts the minutes to add to local time to reach UTC (−120 for
/// UTC+2), chrono the offset east. The bound is checked before the multiplication overflows.
pub(crate) fn offset_from_minutes(tz_offset_minutes: i32) -> FixedOffset {
    let utc = FixedOffset::east_opt(0).expect("UTC is a valid offset");

    if tz_offset_minutes.unsigned_abs() > MAX_TZ_OFFSET_MINUTES {
        return utc;
    }

    FixedOffset::east_opt(-tz_offset_minutes * 60).unwrap_or(utc)
}

fn is_same_local_day(a: &DateTime<FixedOffset>, b: &DateTime<FixedOffset>) -> bool {
    a.year() == b.year() && a.month() == b.month() && a.day() == b.day()
}

fn is_within(date: &DateTime<FixedOffset>, now: &DateTime<FixedOffset>, window: TimeDelta) -> bool {
    let elapsed = now.signed_duration_since(*date);
    elapsed >= TimeDelta::zero() && elapsed <= window
}

fn section(
    key: NoteSectionKey,
    cards: Vec<Card>,
    show_create_ghost: bool,
    now: DateTime<Utc>,
) -> NoteSection {
    NoteSection {
        // The results of a filter are a count, not a list to triage.
        has_expiring_notes: key != NoteSectionKey::Results
            && cards.iter().any(|card| model::expires_soon(card, now)),
        key,
        id: key.as_str().to_string(),
        group: None,
        cards,
        show_create_ghost,
    }
}

fn gathered(
    group: SectionGroup,
    cards: Vec<Card>,
    show_create_ghost: bool,
    now: DateTime<Utc>,
) -> NoteSection {
    NoteSection {
        id: group.id(),
        group: Some(group),
        ..section(group.key(), cards, show_create_ghost, now)
    }
}

/// The partition is stable: at equal pinning, the order the list was sorted in holds.
fn hoisted(mut cards: Vec<Card>, pinned_first: bool) -> Vec<Card> {
    if pinned_first {
        cards.sort_by_key(|card| !card.pinned);
    }
    cards
}

/// From the most pressing down. "None" is always there: it hosts the create card, and it is
/// where a new note lands.
fn by_priority(cards: Vec<Card>, pinned_first: bool, now: DateTime<Utc>) -> Vec<NoteSection> {
    let mut groups: BTreeMap<std::cmp::Reverse<Priority>, Vec<Card>> = BTreeMap::new();
    groups.entry(std::cmp::Reverse(Priority::None)).or_default();
    for card in cards {
        groups
            .entry(std::cmp::Reverse(card.priority))
            .or_default()
            .push(card);
    }

    groups
        .into_iter()
        .map(|(std::cmp::Reverse(priority), cards)| {
            gathered(
                SectionGroup::Priority { priority },
                hoisted(cards, pinned_first),
                priority == Priority::None,
                now,
            )
        })
        .collect()
}

/// The create card rides the last section, or a section of its own when there is none.
fn by_format(cards: Vec<Card>, pinned_first: bool, now: DateTime<Utc>) -> Vec<NoteSection> {
    let mut groups: BTreeMap<SectionGroup, Vec<Card>> = BTreeMap::new();
    for card in cards {
        groups
            .entry(SectionGroup::format_of(&card))
            .or_default()
            .push(card);
    }
    if groups.is_empty() {
        return whole(Vec::new(), pinned_first, now);
    }

    let last = groups.len() - 1;
    groups
        .into_iter()
        .enumerate()
        .map(|(at, (group, cards))| gathered(group, hoisted(cards, pinned_first), at == last, now))
        .collect()
}

fn whole(cards: Vec<Card>, pinned_first: bool, now: DateTime<Utc>) -> Vec<NoteSection> {
    vec![section(
        NoteSectionKey::All,
        hoisted(cards, pinned_first),
        true,
        now,
    )]
}

fn results(
    cards: Vec<Card>,
    pinned_first: bool,
    create_ghost: bool,
    now: DateTime<Utc>,
) -> Vec<NoteSection> {
    vec![section(
        NoteSectionKey::Results,
        hoisted(cards, pinned_first),
        create_ghost,
        now,
    )]
}

fn build_sections(
    cards: Vec<Card>,
    layout: Layout,
    pinned_first: bool,
    now: DateTime<Utc>,
    offset: FixedOffset,
) -> Vec<NoteSection> {
    let local_now = now.with_timezone(&offset);
    let by_creation = match layout {
        Layout::Flat { create_ghost } => return results(cards, pinned_first, create_ghost, now),
        Layout::ByPriority => return by_priority(cards, pinned_first, now),
        Layout::ByFormat => return by_format(cards, pinned_first, now),
        Layout::Whole => return whole(cards, pinned_first, now),
        Layout::Dated { by_creation } => by_creation,
    };

    let mut pinned = Vec::new();
    let mut today = Vec::new();
    let mut this_week = Vec::new();
    let mut older = Vec::new();

    for card in cards {
        // Without the hoist the "pinned" section disappears rather than being empty.
        if pinned_first && card.pinned {
            pinned.push(card);
            continue;
        }

        let dated = if by_creation {
            card.created_at
        } else {
            card.updated_at
        }
        .with_timezone(&offset);
        if is_same_local_day(&dated, &local_now) {
            today.push(card);
        } else if is_within(&dated, &local_now, A_WEEK) {
            this_week.push(card);
        } else {
            older.push(card);
        }
    }

    let mut sections = Vec::new();

    if !pinned.is_empty() {
        sections.push(section(NoteSectionKey::Pinned, pinned, false, now));
    }
    if !today.is_empty() {
        sections.push(section(NoteSectionKey::Today, today, false, now));
    }

    // Always present: it hosts the "paste or create" ghost card.
    sections.push(section(NoteSectionKey::Week, this_week, true, now));

    if !older.is_empty() {
        sections.push(section(NoteSectionKey::Older, older, false, now));
    }

    sections
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::model::FolderColour;
    use crate::notes::checklist::ChecklistItem;
    use crate::notes::fixtures::{NOW, at, note};

    fn query() -> NotesQuery {
        NotesQuery {
            space_id: None,
            folder_id: None,
            search: String::new(),
            filter: NoteFilter::All,
            tags: Vec::new(),
            languages: Vec::new(),
            kinds: Vec::new(),
            priorities: Vec::new(),
            order: NoteOrder::default(),
            grouping: Grouping::Date,
            ranked: false,
            now: at(NOW),
            tz_offset_minutes: 0,
            pinned_first: true,
        }
    }

    fn searching(search: &str) -> NotesQuery {
        NotesQuery {
            search: search.into(),
            ..query()
        }
    }

    fn titled(id: &str, title: &str) -> Note {
        Note {
            id: id.into(),
            title: title.into(),
            ..note()
        }
    }

    fn edited(id: &str, iso: &str) -> Note {
        Note {
            id: id.into(),
            updated_at: at(iso),
            created_at: at(iso),
            ..note()
        }
    }

    fn view(notes: Vec<Note>, request: &NotesQuery) -> NotesView {
        build(notes, Facets::default(), request)
    }

    fn ids(view: &NotesView) -> Vec<String> {
        view.cards().map(|card| card.id.clone()).collect()
    }

    fn sections(view: &NotesView) -> Vec<(String, Vec<String>)> {
        view.sections
            .iter()
            .map(|section| {
                let cards = section.cards.iter().map(|card| card.id.clone()).collect();
                (section.id.clone(), cards)
            })
            .collect()
    }

    fn ghosts(view: &NotesView) -> Vec<bool> {
        view.sections
            .iter()
            .map(|section| section.show_create_ghost)
            .collect()
    }

    fn answered(target: &Note, needle: &str) -> bool {
        answers(target, &Folded::of(target), &fold(needle)).is_some()
    }

    /// `None` for a note found by its title, which needs no quote.
    fn hit_field(target: &Note, needle: &str) -> Option<(SearchField, String)> {
        answers(target, &Folded::of(target), &fold(needle))
            .expect("the note answers")
            .map(|found| (found.field, found.excerpt))
    }

    fn rails(filter: NoteFilter, tags: &[&str]) -> Criteria {
        let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_string()).collect();
        Criteria::new("", filter, &tags, &[], &[], &[])
    }

    // --- Folding.

    #[test]
    fn folding_lowers_the_case_and_takes_the_accents_away() {
        for (text, folded) in [
            ("PSQL Host", "psql host"),
            ("Étape Ça", "etape ca"),
            ("e\u{301}te\u{301}", "ete"),
            ("ÆØß", "æøß"),
            ("", ""),
        ] {
            assert_eq!(fold(text), folded, "{text}");
        }
    }

    // --- The criteria: search, quick filter and rails.

    #[test]
    fn the_needle_is_the_search_trimmed_and_folded() {
        let criteria = Criteria::new("  Étape ", NoteFilter::All, &[], &[], &[], &[]);

        assert_eq!(criteria.needle(), "etape");
    }

    #[test]
    fn the_search_and_each_rail_narrow_and_the_quick_filter_does_not() {
        let tags = ["ops".to_string()];
        let narrowing = [
            Criteria::new("x", NoteFilter::All, &[], &[], &[], &[]),
            Criteria::new("", NoteFilter::All, &tags, &[], &[], &[]),
            Criteria::new("", NoteFilter::All, &[], &[Language::Py], &[], &[]),
            Criteria::new("", NoteFilter::All, &[], &[], &[NoteKind::Note], &[]),
            Criteria::new("", NoteFilter::All, &[], &[], &[], &[Priority::High]),
        ];

        for criteria in narrowing {
            assert!(criteria.narrows(), "{criteria:?}");
        }
        assert!(!Criteria::new("   ", NoteFilter::Pinned, &[], &[], &[], &[]).narrows());
    }

    #[test]
    fn the_quick_filter_keeps_the_pinned_or_the_notes_with_a_deadline() {
        let pinned = Note {
            pinned: true,
            ..note()
        };
        let expiring = Note {
            lifecycle: NoteLifecycle::Expires { at: at(NOW) },
            ..note()
        };

        for (filter, target, passes) in [
            (NoteFilter::All, note(), true),
            (NoteFilter::Pinned, pinned.clone(), true),
            (NoteFilter::Pinned, note(), false),
            (NoteFilter::Untriaged, expiring, true),
            (NoteFilter::Untriaged, pinned, false),
        ] {
            assert_eq!(
                rails(filter, &[]).passes_rails(&target),
                passes,
                "{filter:?}"
            );
        }
    }

    #[test]
    fn a_tag_rail_keeps_a_note_carrying_any_of_its_tags_whatever_the_ascii_case() {
        let tagged = Note {
            tags: vec!["Ops".into(), "deploy".into()],
            ..note()
        };

        assert!(rails(NoteFilter::All, &["#ops"]).passes_rails(&tagged));
        assert!(rails(NoteFilter::All, &["ci", "DEPLOY"]).passes_rails(&tagged));
        assert!(!rails(NoteFilter::All, &["ci"]).passes_rails(&tagged));
    }

    /// `note_tags.tag` is `COLLATE NOCASE`, which folds ASCII and nothing else.
    #[test]
    fn a_tag_beyond_ascii_matches_only_in_its_own_case() {
        let tagged = Note {
            tags: vec!["étape".into()],
            ..note()
        };

        assert!(rails(NoteFilter::All, &["étape"]).passes_rails(&tagged));
        assert!(!rails(NoteFilter::All, &["Étape"]).passes_rails(&tagged));
    }

    #[test]
    fn a_tag_rail_reduced_to_nothing_narrows_nothing() {
        let criteria = rails(NoteFilter::All, &[" # "]);

        assert!(!criteria.narrows());
        assert!(criteria.passes(&Note {
            tags: vec![],
            ..note()
        }));
    }

    #[test]
    fn a_language_rail_keeps_only_snippets_of_those_languages() {
        let criteria = Criteria::new("", NoteFilter::All, &[], &[Language::Txt], &[], &[]);
        let text_snippet = note();
        let prose = Note {
            kind: NoteKind::Note,
            ..note()
        };

        assert!(criteria.passes_rails(&text_snippet));
        assert!(!criteria.passes_rails(&prose));
        assert!(
            !Criteria::new("", NoteFilter::All, &[], &[Language::Py], &[], &[])
                .passes_rails(&text_snippet)
        );
    }

    #[test]
    fn the_kind_and_priority_rails_keep_the_notes_of_those_values() {
        let urgent_list = Note {
            kind: NoteKind::Checklist,
            priority: Priority::Urgent,
            ..note()
        };
        let by_kind = |kinds: &[NoteKind]| Criteria::new("", NoteFilter::All, &[], &[], kinds, &[]);
        let by_priority =
            |priorities: &[Priority]| Criteria::new("", NoteFilter::All, &[], &[], &[], priorities);

        assert!(by_kind(&[NoteKind::Note, NoteKind::Checklist]).passes_rails(&urgent_list));
        assert!(!by_kind(&[NoteKind::Note]).passes_rails(&urgent_list));
        assert!(by_priority(&[Priority::Urgent]).passes_rails(&urgent_list));
        assert!(!by_priority(&[Priority::Low]).passes_rails(&urgent_list));
    }

    #[test]
    fn a_note_passes_when_every_rail_and_the_search_keep_it() {
        let tags = ["auth".to_string()];
        let both = Criteria::new("content", NoteFilter::All, &tags, &[], &[], &[]);
        let wrong_search = Criteria::new("absent", NoteFilter::All, &tags, &[], &[], &[]);
        let wrong_rail = Criteria::new("content", NoteFilter::Pinned, &tags, &[], &[], &[]);

        assert!(both.passes(&note()));
        assert!(!wrong_search.passes(&note()));
        assert!(!wrong_rail.passes(&note()));
    }

    // --- What a search answers, and the quote it gives.

    #[test]
    fn a_note_found_by_its_title_needs_no_quote() {
        assert_eq!(hit_field(&titled("n", "Connexion PSQL"), "psql"), None);
    }

    #[test]
    fn a_note_found_elsewhere_quotes_where_in_the_order_tag_body_item_source() {
        let everywhere = Note {
            title: "Nothing".into(),
            tags: vec!["Postgres-prod".into()],
            content: "first line\n  psql -h postgres  \nlast".into(),
            items: vec![ChecklistItem {
                text: "Back Postgres up".into(),
                done: false,
            }],
            source: "Postgres / production".into(),
            ..note()
        };
        let without_tag = Note {
            tags: vec![],
            ..everywhere.clone()
        };
        let without_body = Note {
            content: String::new(),
            ..without_tag.clone()
        };
        let source_only = Note {
            items: vec![],
            ..without_body.clone()
        };

        assert_eq!(
            hit_field(&everywhere, "postgres"),
            Some((SearchField::Tag, "Postgres-prod".into()))
        );
        assert_eq!(
            hit_field(&without_tag, "postgres"),
            Some((SearchField::Body, "psql -h postgres".into()))
        );
        assert_eq!(
            hit_field(&without_body, "postgres"),
            Some((SearchField::Item, "Back Postgres up".into()))
        );
        assert_eq!(
            hit_field(&source_only, "postgres"),
            Some((SearchField::Source, "Postgres / production".into()))
        );
    }

    #[test]
    fn a_note_that_holds_the_search_nowhere_does_not_answer() {
        assert!(!answered(&note(), "absent"));
        assert!(!matches_search(&note(), "absent"));
        assert!(matches_search(&note(), "content"));
    }

    #[test]
    fn a_search_reads_the_words_a_note_shows_and_not_its_markup_or_scene() {
        let prose = Note {
            kind: NoteKind::Note,
            title: "t".into(),
            content: "Ship **today**".into(),
            ..note()
        };
        let drawing = Note {
            kind: NoteKind::Drawing,
            title: "t".into(),
            content: r#"{"scene":{"objects":[{"type":"textbox","text":"Gateway"}]}}"#.into(),
            ..note()
        };

        assert_eq!(
            hit_field(&prose, "ship today"),
            Some((SearchField::Body, "Ship today".into()))
        );
        assert!(!answered(&prose, "**"));
        assert_eq!(
            hit_field(&drawing, "gateway"),
            Some((SearchField::Body, "Gateway".into()))
        );
        assert!(!answered(&drawing, "textbox"));
    }

    #[test]
    fn a_search_finds_accented_words_either_way() {
        let accented = Note {
            content: "Étape suivante".into(),
            ..note()
        };

        let plain = Note {
            content: "etape".into(),
            ..note()
        };

        assert!(answered(&accented, "etape"));
        assert!(answered(&plain, "ÉTAPE"));
    }

    /// What the rich editor escaped when it wrote the Markdown is searched as it shows.
    #[test]
    fn a_note_is_found_across_the_escapes_its_markdown_holds() {
        for (stored, searched, quoted) in [
            ("read list\\[0] first", "list[0]", "read list[0] first"),
            (
                "def \\_\\_init\\_\\_(self)",
                "__init__",
                "def __init__(self)",
            ),
            ("call(\\*args)", "*args", "call(*args)"),
        ] {
            let prose = Note {
                kind: NoteKind::Note,
                content: stored.into(),
                ..note()
            };

            assert_eq!(
                hit_field(&prose, searched),
                Some((SearchField::Body, quoted.into())),
                "{searched}"
            );
        }
    }

    #[test]
    fn a_quote_keeps_160_characters_and_marks_what_it_cut() {
        let quote = |source: String| {
            let found = Note { source, ..note() };
            hit_field(&found, "ø").expect("a quote").1
        };

        assert_eq!(quote("ø".repeat(160)), "ø".repeat(160));
        assert_eq!(quote("ø".repeat(161)), format!("{}…", "ø".repeat(160)));
    }

    // --- The order of a list.

    #[test]
    fn a_list_runs_from_the_last_edit_by_default() {
        let notes = vec![
            edited("old", "2026-07-01T00:00:00.000Z"),
            edited("new", "2026-07-25T08:00:00.000Z"),
            edited("mid", "2026-07-20T00:00:00.000Z"),
        ];
        let flat = NotesQuery {
            grouping: Grouping::None,
            ..query()
        };

        assert_eq!(ids(&view(notes, &flat)), ["new", "mid", "old"]);
    }

    #[test]
    fn each_sort_key_orders_its_way_and_ascending_turns_it_round() {
        let at_ = |iso: &str| at(iso);
        let notes = vec![
            Note {
                id: "a".into(),
                title: "zèbre".into(),
                created_at: at_("2026-01-03T00:00:00.000Z"),
                priority: Priority::Low,
                kind: NoteKind::Note,
                ..note()
            },
            Note {
                id: "b".into(),
                title: "Écran".into(),
                created_at: at_("2026-01-01T00:00:00.000Z"),
                priority: Priority::Urgent,
                kind: NoteKind::Snippet,
                language: Language::Sql,
                ..note()
            },
            Note {
                id: "c".into(),
                title: "ecrou".into(),
                created_at: at_("2026-01-02T00:00:00.000Z"),
                priority: Priority::None,
                kind: NoteKind::Snippet,
                language: Language::Py,
                ..note()
            },
        ];

        for (key, ascending) in [
            (SortKey::Created, ["b", "c", "a"]),
            (SortKey::Priority, ["c", "a", "b"]),
            (SortKey::Format, ["c", "b", "a"]),
            (SortKey::Title, ["b", "c", "a"]),
        ] {
            let request = |direction| NotesQuery {
                grouping: Grouping::None,
                order: NoteOrder { key, direction },
                ..query()
            };
            let up = ids(&view(notes.clone(), &request(SortDirection::Ascending)));
            let down = ids(&view(notes.clone(), &request(SortDirection::Descending)));

            assert_eq!(up, ascending, "{key:?}");
            assert_eq!(
                down,
                ascending.iter().rev().copied().collect::<Vec<_>>(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_tie_falls_on_the_last_edit_then_the_id_whichever_way_the_list_runs() {
        let notes = vec![
            edited("b", "2026-07-20T00:00:00.000Z"),
            edited("c", "2026-07-21T00:00:00.000Z"),
            edited("a", "2026-07-20T00:00:00.000Z"),
        ];

        for direction in [SortDirection::Ascending, SortDirection::Descending] {
            let request = NotesQuery {
                grouping: Grouping::None,
                order: NoteOrder {
                    key: SortKey::Priority,
                    direction,
                },
                ..query()
            };

            assert_eq!(
                ids(&view(notes.clone(), &request)),
                ["c", "a", "b"],
                "{direction:?}"
            );
        }
    }

    #[test]
    fn a_ranked_search_puts_the_title_that_answers_best_first() {
        let notes = vec![
            Note {
                content: "psql in the body".into(),
                ..titled("body", "Other")
            },
            titled("inside", "mypsqlrc"),
            titled("word", "Connexion psql"),
            titled("start", "psql connexion"),
            titled("exact", "PSQL"),
        ];
        let request = NotesQuery {
            ranked: true,
            ..searching("psql")
        };

        assert_eq!(
            ids(&view(notes, &request)),
            ["exact", "start", "word", "inside", "body"]
        );
    }

    #[test]
    fn an_equal_rank_falls_on_the_last_edit_then_the_id() {
        let notes = vec![
            Note {
                title: "psql".into(),
                ..edited("b", "2026-07-20T00:00:00.000Z")
            },
            Note {
                title: "psql".into(),
                ..edited("c", "2026-07-21T00:00:00.000Z")
            },
            Note {
                title: "psql".into(),
                ..edited("a", "2026-07-20T00:00:00.000Z")
            },
        ];
        let request = NotesQuery {
            ranked: true,
            ..searching("psql")
        };

        assert_eq!(ids(&view(notes, &request)), ["c", "a", "b"]);
    }

    // --- The sections of the list.

    #[test]
    fn by_date_the_list_runs_pinned_today_this_week_older() {
        let notes = vec![
            edited("today", "2026-07-25T01:00:00.000Z"),
            edited("week", "2026-07-20T00:00:00.000Z"),
            edited("older", "2026-07-01T00:00:00.000Z"),
            Note {
                pinned: true,
                ..edited("pinned", "2026-07-01T00:00:00.000Z")
            },
        ];

        assert_eq!(
            sections(&view(notes, &query())),
            [
                ("pinned".to_string(), vec!["pinned".to_string()]),
                ("today".to_string(), vec!["today".to_string()]),
                ("week".to_string(), vec!["week".to_string()]),
                ("older".to_string(), vec!["older".to_string()]),
            ]
        );
    }

    #[test]
    fn by_date_only_this_week_stays_when_empty_and_holds_the_create_card() {
        let shown = view(vec![], &query());

        assert_eq!(sections(&shown), [("week".to_string(), vec![])]);
        assert_eq!(ghosts(&shown), [true]);
        assert!(shown.offers_creation());
    }

    #[test]
    fn every_note_lands_in_exactly_one_dated_section() {
        let notes: Vec<Note> = (0..24 * 10)
            .map(|hour| {
                let mut dated = edited(&format!("{hour:03}"), NOW);
                dated.updated_at = at(NOW) - TimeDelta::hours(hour) + TimeDelta::hours(12);
                dated.pinned = hour % 7 == 0;
                dated
            })
            .collect();

        for tz_offset_minutes in [-840, -120, 0, 300, 840] {
            let request = NotesQuery {
                tz_offset_minutes,
                ..query()
            };
            let mut seen = ids(&view(notes.clone(), &request));
            seen.sort();

            let mut expected: Vec<String> = notes.iter().map(|note| note.id.clone()).collect();
            expected.sort();
            assert_eq!(seen, expected, "{tz_offset_minutes}");
        }
    }

    #[test]
    fn this_week_is_the_seven_days_before_now_both_ends_included() {
        let notes = vec![
            edited("edge", "2026-07-18T09:00:00.000Z"),
            edited("past", "2026-07-18T08:59:59.000Z"),
            edited("future", "2026-07-27T00:00:00.000Z"),
        ];

        assert_eq!(
            sections(&view(notes, &query())),
            [
                ("week".to_string(), vec!["edge".to_string()]),
                (
                    "older".to_string(),
                    vec!["future".to_string(), "past".to_string()]
                ),
            ]
        );
    }

    #[test]
    fn today_is_the_local_day_of_the_offset_given() {
        // 23:30 UTC the day before is 01:30 today at UTC+2 (an offset of −120).
        let late = edited("late", "2026-07-24T23:30:00.000Z");

        let at_utc = view(vec![late.clone()], &query());
        let at_plus_two = view(
            vec![late],
            &NotesQuery {
                tz_offset_minutes: -120,
                ..query()
            },
        );

        assert_eq!(at_utc.sections[0].id, "week");
        assert_eq!(at_plus_two.sections[0].id, "today");
    }

    #[test]
    fn an_offset_past_fourteen_hours_is_read_as_utc() {
        for (minutes, east) in [
            (-120, 7_200),
            (840, -50_400),
            (-840, 50_400),
            (841, 0),
            (i32::MIN, 0),
            (i32::MAX, 0),
        ] {
            assert_eq!(
                offset_from_minutes(minutes).local_minus_utc(),
                east,
                "{minutes}"
            );
        }
    }

    #[test]
    fn sorted_by_creation_the_sections_split_on_the_creation_date() {
        let made_long_ago = Note {
            created_at: at("2026-01-01T00:00:00.000Z"),
            ..edited("n", "2026-07-25T08:00:00.000Z")
        };
        let request = NotesQuery {
            order: NoteOrder {
                key: SortKey::Created,
                direction: SortDirection::Descending,
            },
            ..query()
        };

        assert_eq!(
            view(vec![made_long_ago.clone()], &query()).sections[0].id,
            "today"
        );
        assert_eq!(view(vec![made_long_ago], &request).sections[1].id, "older");
    }

    #[test]
    fn without_pinned_first_a_pinned_note_stays_in_its_date_section() {
        let pinned = Note {
            pinned: true,
            ..edited("p", "2026-07-25T08:00:00.000Z")
        };
        let request = NotesQuery {
            pinned_first: false,
            ..query()
        };

        assert_eq!(
            sections(&view(vec![pinned], &request)),
            [
                ("today".to_string(), vec!["p".to_string()]),
                ("week".to_string(), vec![])
            ]
        );
    }

    #[test]
    fn by_priority_the_sections_run_from_urgent_down_and_none_is_always_there() {
        let notes = vec![
            Note {
                priority: Priority::Low,
                ..titled("low", "a")
            },
            Note {
                priority: Priority::Urgent,
                ..titled("urgent", "b")
            },
        ];
        let request = NotesQuery {
            grouping: Grouping::Priority,
            ..query()
        };

        let shown = view(notes, &request);

        assert_eq!(
            sections(&shown),
            [
                ("priority-urgent".to_string(), vec!["urgent".to_string()]),
                ("priority-low".to_string(), vec!["low".to_string()]),
                ("priority-none".to_string(), vec![]),
            ]
        );
        assert_eq!(ghosts(&shown), [false, false, true]);
        assert_eq!(
            shown.sections[0].group,
            Some(SectionGroup::Priority {
                priority: Priority::Urgent
            })
        );
        assert_eq!(shown.sections[0].key, NoteSectionKey::Priority);
    }

    #[test]
    fn by_format_snippets_come_by_language_then_the_other_kinds_the_create_card_last() {
        let mut languages = [Language::Sql, Language::Py];
        languages.sort();
        let notes = vec![
            Note {
                kind: NoteKind::Checklist,
                ..titled("list", "a")
            },
            Note {
                kind: NoteKind::Note,
                ..titled("prose", "b")
            },
            Note {
                language: Language::Sql,
                ..titled("sql", "c")
            },
            Note {
                language: Language::Py,
                ..titled("py", "d")
            },
        ];
        let request = NotesQuery {
            grouping: Grouping::Format,
            ..query()
        };

        let shown = view(notes, &request);

        let expected: Vec<String> = languages
            .iter()
            .map(|language| format!("format-{language}"))
            .chain(["format-note".to_string(), "format-checklist".to_string()])
            .collect();
        let found: Vec<String> = shown
            .sections
            .iter()
            .map(|section| section.id.clone())
            .collect();
        assert_eq!(found, expected);
        assert_eq!(ghosts(&shown), [false, false, false, true]);
        assert!(
            shown
                .sections
                .iter()
                .all(|section| section.key == NoteSectionKey::Format)
        );
    }

    #[test]
    fn by_format_with_nothing_to_show_is_one_section_to_create_in() {
        let request = NotesQuery {
            grouping: Grouping::Format,
            ..query()
        };

        let shown = view(vec![], &request);

        assert_eq!(sections(&shown), [("all".to_string(), vec![])]);
        assert_eq!(ghosts(&shown), [true]);
    }

    #[test]
    fn ungrouped_the_list_is_one_section_its_pinned_notes_first() {
        let notes = vec![
            edited("new", "2026-07-25T08:00:00.000Z"),
            Note {
                pinned: true,
                ..edited("pinned", "2026-07-01T00:00:00.000Z")
            },
        ];
        let request = NotesQuery {
            grouping: Grouping::None,
            ..query()
        };

        let shown = view(notes, &request);

        assert_eq!(
            sections(&shown),
            [(
                "all".to_string(),
                vec!["pinned".to_string(), "new".to_string()]
            )]
        );
        assert_eq!(ghosts(&shown), [true]);
    }

    #[test]
    fn hoisting_the_pinned_notes_keeps_the_order_among_each_side() {
        let notes = vec![
            Note {
                priority: Priority::High,
                pinned: true,
                ..edited("p-old", "2026-07-01T00:00:00.000Z")
            },
            Note {
                priority: Priority::High,
                ..edited("new", "2026-07-25T08:00:00.000Z")
            },
            Note {
                priority: Priority::High,
                pinned: true,
                ..edited("p-new", "2026-07-24T00:00:00.000Z")
            },
            Note {
                priority: Priority::High,
                ..edited("old", "2026-07-02T00:00:00.000Z")
            },
        ];
        let request = NotesQuery {
            grouping: Grouping::Priority,
            ..query()
        };

        assert_eq!(
            sections(&view(notes, &request))[0].1,
            ["p-new", "p-old", "new", "old"]
        );
    }

    #[test]
    fn a_search_or_a_rail_makes_one_flat_list_of_results_without_the_create_card() {
        let request = NotesQuery {
            tags: vec!["auth".into()],
            grouping: Grouping::Priority,
            ..query()
        };

        let shown = view(vec![note()], &request);

        assert_eq!(
            sections(&shown),
            [("results".to_string(), vec!["n-1".to_string()])]
        );
        assert_eq!(ghosts(&shown), [false]);
        assert!(shown.is_filtering);
        assert_eq!(shown.matched, 1);
    }

    #[test]
    fn an_opened_folder_alone_is_a_flat_list_to_create_in() {
        let inside = NotesQuery {
            folder_id: Some("f-1".into()),
            ..query()
        };
        let searched_inside = NotesQuery {
            search: "content".into(),
            ..inside.clone()
        };

        let shown = view(vec![note()], &inside);

        assert_eq!(shown.sections[0].key, NoteSectionKey::Results);
        assert!(shown.is_filtering);
        assert_eq!(ghosts(&shown), [true]);
        assert_eq!(ghosts(&view(vec![note()], &searched_inside)), [false]);
    }

    #[test]
    fn the_quick_filter_keeps_the_sections() {
        let request = NotesQuery {
            filter: NoteFilter::Pinned,
            ..query()
        };

        let shown = view(vec![], &request);

        assert!(!shown.is_filtering);
        assert_eq!(shown.sections[0].id, "week");
    }

    #[test]
    fn a_search_keeps_only_the_notes_that_answer_and_counts_them() {
        let notes = vec![
            titled("a", "psql"),
            titled("b", "redis"),
            titled("c", "psql 2"),
        ];

        let shown = view(notes, &searching("PSQL"));

        assert_eq!(ids(&shown), ["a", "c"]);
        assert_eq!(shown.matched, 2);
    }

    #[test]
    fn a_search_that_finds_nothing_is_still_a_search_with_no_match() {
        let shown = view(vec![note()], &searching("no-such-thing"));

        assert!(shown.is_filtering);
        assert_eq!(shown.matched, 0);
        assert!(!shown.offers_creation());
    }

    #[test]
    fn a_card_is_cut_once_for_its_view_and_a_frame_only_reads_it() {
        let shown = view(vec![note()], &query());
        let card = shown.cards().next().unwrap();

        assert!(std::ptr::eq(shown.display(card), shown.display(card)));
    }

    #[test]
    fn a_section_says_it_holds_a_note_about_to_expire_but_results_do_not() {
        let expiring = Note {
            lifecycle: NoteLifecycle::Expires { at: at(NOW) },
            ..edited("x", "2026-07-25T08:00:00.000Z")
        };

        let dated = view(
            vec![expiring.clone(), edited("y", "2026-07-01T00:00:00.000Z")],
            &query(),
        );
        let searched = view(vec![expiring], &searching("content"));

        let flags: Vec<_> = dated
            .sections
            .iter()
            .map(|section| (section.id.as_str(), section.has_expiring_notes))
            .collect();
        assert_eq!(flags, [("today", true), ("week", false), ("older", false)]);
        assert!(!searched.sections[0].has_expiring_notes);
    }

    // --- Facets.

    #[test]
    fn kinds_and_priorities_are_counted_each_in_its_order_zeros_included() {
        let rows = [
            ("note".to_string(), 2),
            ("kanban".to_string(), 9),
            ("snippet".to_string(), 5),
        ];

        let kinds: Vec<_> = count_kinds(&rows)
            .iter()
            .map(|facet| (facet.value, facet.count))
            .collect();
        let priorities = count_priorities(&[("high".to_string(), 3)]);

        assert_eq!(
            kinds,
            [
                (NoteKind::Snippet, 5),
                (NoteKind::Note, 2),
                (NoteKind::Checklist, 0),
                (NoteKind::Calc, 0),
                (NoteKind::Drawing, 0),
            ]
        );
        assert_eq!(priorities.len(), Priority::ALL.len());
        assert_eq!(
            priorities[3],
            FacetCount {
                value: Priority::High,
                count: 3
            }
        );
    }

    #[test]
    fn tags_and_languages_are_counted_as_read_an_unknown_language_left_out() {
        let tags = count_tags(vec![("ops".to_string(), 2), ("ci".to_string(), 1)]);
        let languages = count_languages(&[
            ("sql".to_string(), 4),
            ("brainfuck".to_string(), 1),
            ("py".to_string(), 2),
        ]);

        assert_eq!(
            tags,
            [
                FacetCount {
                    value: "ops".to_string(),
                    count: 2
                },
                FacetCount {
                    value: "ci".to_string(),
                    count: 1
                },
            ]
        );
        assert_eq!(
            languages,
            [
                FacetCount {
                    value: Language::Sql,
                    count: 4
                },
                FacetCount {
                    value: Language::Py,
                    count: 2
                },
            ]
        );
    }

    #[test]
    fn a_view_offers_the_facets_of_the_space_not_of_its_results() {
        let facets = Facets {
            tags: count_tags(vec![("ops".to_string(), 2)]),
            languages: count_languages(&[("sql".to_string(), 1)]),
            ..Facets::default()
        };

        let shown = build(vec![], facets, &searching("nothing matches"));

        assert_eq!(shown.available_tags, ["ops"]);
        assert_eq!(shown.available_languages, [Language::Sql]);
        assert_eq!(shown.tag_counts[0].count, 2);
    }

    // --- What a card draws.

    fn folder(id: &str) -> NoteFolder {
        NoteFolder {
            id: id.into(),
            name: "Infra".into(),
            colour: FolderColour::Blue,
            path: vec!["Infra".into()],
        }
    }

    #[test]
    fn decorations_give_a_card_its_attachments_its_folder_and_the_global_defaults() {
        let filed = Note {
            folder_id: Some("f-1".into()),
            content: "{{host}}".into(),
            ..note()
        };
        let decorations = Decorations {
            attachment_counts: [("n-1".to_string(), 3)].into(),
            folders: [("f-1".to_string(), folder("f-1"))].into(),
            globals: [("host".to_string(), "db".to_string())].into(),
        };
        let mut shown = [
            model::decorate(filed, at(NOW)),
            model::decorate(note(), at(NOW)),
        ];
        shown[1].note.id = "n-2".into();

        decorations.apply(&mut shown);

        assert_eq!(shown[0].attachment_count, 3);
        assert_eq!(shown[0].folder.as_ref().map(|f| f.id.as_str()), Some("f-1"));
        assert_eq!(shown[0].placeholders[0].default_value, "db");
        assert_eq!(shown[1].attachment_count, 0);
        assert!(shown[1].folder.is_none());
    }

    #[test]
    fn a_folder_the_decorations_do_not_know_gives_no_chip() {
        let mut shown = [model::decorate(
            Note {
                folder_id: Some("gone".into()),
                ..note()
            },
            at(NOW),
        )];

        Decorations::default().apply(&mut shown);

        assert!(shown[0].folder.is_none());
    }

    #[test]
    fn a_card_keeps_its_folder_s_chip_unless_that_folder_is_the_one_opened() {
        let opened = NotesQuery {
            folder_id: Some("f-1".into()),
            ..query()
        };

        assert!(query().keeps_chip(Some("f-1")));
        assert!(!opened.keeps_chip(Some("f-1")));
        assert!(opened.keeps_chip(Some("f-child")));
        assert!(!query().keeps_chip(None));
    }

    #[test]
    fn a_card_draws_its_note_cut_its_quote_and_its_chip_as_the_view_says() {
        let filed = |id: &str, folder_id: &str| Note {
            id: id.into(),
            folder_id: Some(folder_id.into()),
            content: "1\n2\n3\n4\n5\n6 content".into(),
            ..note()
        };
        let request = NotesQuery {
            folder_id: Some("f-1".into()),
            search: "6 content".into(),
            ..query()
        };
        let mut shown = view(vec![filed("here", "f-1"), filed("below", "f-2")], &request);
        shown.decorations = Arc::new(Decorations {
            folders: [
                ("f-1".to_string(), folder("f-1")),
                ("f-2".to_string(), folder("f-2")),
            ]
            .into(),
            ..Decorations::default()
        });

        let drawn = |id: &str| {
            let card = shown.cards().find(|card| card.id == id).expect("shown");
            shown.display(card).clone()
        };
        let here = drawn("here");

        assert_eq!(here.content, "1\n2\n3\n4\n5");
        assert!(here.truncated);
        assert_eq!(here.search_hit.as_ref().unwrap().excerpt, "6 content");
        assert!(here.folder.is_none());
        assert_eq!(drawn("below").folder.unwrap().id, "f-2");
    }

    #[test]
    fn sorted_by_creation_a_card_s_age_counts_from_its_creation() {
        let request = NotesQuery {
            order: NoteOrder {
                key: SortKey::Created,
                direction: SortDirection::Descending,
            },
            ..query()
        };
        let shown = view(vec![note()], &request);

        let card = shown.cards().next().unwrap();

        assert_eq!(
            shown.display(card).footer,
            model::NoteFooter::Created { at: at(NOW) }
        );
    }

    #[test]
    fn a_selected_tag_is_brought_to_the_rule_of_a_stored_one() {
        let request = NotesQuery {
            tags: vec!["#Ops ".into(), "ops".into()],
            ..query()
        };

        assert_eq!(request.selected_tags(), ["Ops"]);
    }
}
