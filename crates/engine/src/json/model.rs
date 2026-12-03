//! What the JSON visualiser shows, decided here: the front draws it.

use std::collections::{BTreeSet, VecDeque};

use super::parse::{JsonError, Node, Span, Value};
use super::read::{JsonNotice, StructureFormat, read};
use crate::notes::view::fold;

/// Past this, arrays are folded and the tree is proposed: every node sent is one drawn.
pub const MAX_NODES: usize = 2000;
/// What a graph may draw in all, rows included: one array of fifty thousand numbers is one node.
const MAX_ROWS: usize = 20_000;
/// A node longer than this shows its first rows and says how many it left out.
const ROWS_PER_NODE: usize = 200;
/// A document this small opens whole; a larger one opens on its first level.
const OPEN_WHOLE_UP_TO: usize = 64;
const MAX_TREE_LINES: usize = 5000;
const MAX_MATCHES: usize = 1000;
/// A value is shown on one row, cut to this many characters.
const VALUE_CHARS: usize = 40;

/// Grid units: a column is a character of the monospace font, a row one line of a node.
const COLUMN_GAP: u32 = 6;
const NODE_GAP: u32 = 1;
const MIN_WIDTH: u32 = 16;
const MAX_WIDTH: u32 = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonOpening {
    /// Whole when small, its first level otherwise.
    Initial,
    All,
    /// `JSONPath`s, the root being always open: a path whose parent is closed stays closed.
    /// `reveal` opens every container above one more path — a match stepped to — so the front
    /// never has to take a path apart.
    Paths {
        paths: Vec<String>,
        reveal: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonQuery {
    pub text: String,
    pub format: StructureFormat,
    pub search: String,
    pub opening: JsonOpening,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonKind {
    Object,
    Array,
    String,
    Number,
    Boolean,
    Null,
    Datetime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonRow {
    /// `id`, or `[0]` in an array.
    pub key: String,
    pub path: String,
    pub kind: JsonKind,
    /// `"paid"`, `4900`, `{ … }`, `[ 3 ]`: cut to one line.
    pub value: String,
    /// A string's own text, whole and unquoted: what « Copier la valeur » copies.
    pub text: Option<String>,
    /// Keys or items of a container, open or not; 0 for a scalar.
    pub size: u32,
    pub span: Span,
    /// The node drawn for this value, when it is a container and open.
    pub child: Option<u32>,
    /// Whether the value is a container, open or not.
    pub opens: bool,
    pub hit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonNode {
    pub id: u32,
    pub parent: Option<u32>,
    pub path: String,
    /// `$`, the key it is under, or `[0]`.
    pub label: String,
    pub kind: JsonKind,
    /// Keys or items, all of them: `rows` may hold fewer.
    pub size: u32,
    pub rows: Vec<JsonRow>,
    /// Past `ROWS_PER_NODE`.
    pub hidden_rows: u32,
    pub span: Span,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    /// The header line, one per row, one more for the rows left out.
    pub height: u32,
    pub hit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonGraph {
    pub nodes: Vec<JsonNode>,
    pub width: u32,
    pub height: u32,
    /// Opening everything asked was more than the front can draw: arrays stayed folded.
    pub folded: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonLine {
    pub depth: u32,
    pub key: String,
    pub path: String,
    pub kind: JsonKind,
    pub value: String,
    pub text: Option<String>,
    pub size: u32,
    pub span: Span,
    pub opens: bool,
    pub open: bool,
    pub hit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonStats {
    pub keys: u32,
    /// Container levels below the root: `{"a": {"b": 1}}` is 1.
    pub depth: u32,
    pub bytes: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonView {
    /// `None` is "JSON valide"; the rest is then empty.
    pub error: Option<JsonError>,
    pub stats: JsonStats,
    pub graph: JsonGraph,
    pub tree: Vec<JsonLine>,
    pub tree_truncated: bool,
    /// Every entry the search found, in the document's order, open or not.
    pub matches: Vec<String>,
    pub match_count: u32,
    /// What the reader read differently from the text: only the first document of a stream.
    pub notices: Vec<JsonNotice>,
}

pub fn explore(query: &JsonQuery) -> JsonView {
    let bytes = count(query.text.len());
    let (root, notices) = match read(&query.text, query.format) {
        Ok(read) => (read.root, read.notices),
        Err(error) => return JsonView::invalid(error, bytes),
    };

    let needle = fold(query.search.trim());
    let entries = Entry::flatten(&root, &needle);
    let (open, folded) = opened(&entries, &query.opening);
    let hits: Vec<&Entry> = entries.iter().filter(|entry| entry.hit).collect();
    let (tree, tree_truncated) = tree(&entries, &open);

    JsonView {
        error: None,
        stats: stats(&entries, bytes),
        graph: graph(&entries, &open, folded),
        tree,
        tree_truncated,
        matches: hits
            .iter()
            .take(MAX_MATCHES)
            .map(|entry| entry.path.clone())
            .collect(),
        match_count: count(hits.len()),
        notices,
    }
}

impl JsonView {
    fn invalid(error: JsonError, bytes: u32) -> Self {
        Self {
            error: Some(error),
            stats: JsonStats {
                keys: 0,
                depth: 0,
                bytes,
            },
            graph: JsonGraph {
                nodes: Vec::new(),
                width: 0,
                height: 0,
                folded: false,
            },
            tree: Vec::new(),
            tree_truncated: false,
            matches: Vec::new(),
            match_count: 0,
            notices: Vec::new(),
        }
    }
}

/// Every value of the document, in its order, flattened once: the graph, the tree, the search
/// and the counts all read this.
struct Entry {
    parent: Option<usize>,
    depth: u32,
    key: String,
    path: String,
    kind: JsonKind,
    value: String,
    text: Option<String>,
    size: u32,
    span: Span,
    in_array: bool,
    is_key: bool,
    children: Vec<usize>,
    hit: bool,
}

impl Entry {
    fn flatten(root: &Node, needle: &str) -> Vec<Self> {
        let mut entries = Vec::new();
        visit(
            root,
            None,
            "$".to_string(),
            "$".to_string(),
            false,
            &mut entries,
            needle,
        );
        entries
    }

    fn container(&self) -> bool {
        matches!(self.kind, JsonKind::Object | JsonKind::Array)
    }
}

fn visit(
    node: &Node,
    parent: Option<usize>,
    key: String,
    path: String,
    in_array: bool,
    entries: &mut Vec<Entry>,
    needle: &str,
) {
    let index = entries.len();
    let depth = parent.map_or(0, |parent| entries[parent].depth + 1);
    let (kind, value, size, searched) = describe(&node.value);
    let hit = parent.is_some()
        && !needle.is_empty()
        && (fold(&key).contains(needle)
            || searched.is_some_and(|text| fold(text).contains(needle)));

    entries.push(Entry {
        parent,
        depth,
        key,
        path,
        kind,
        value,
        text: match &node.value {
            Value::String(text) => Some(text.clone()),
            _ => None,
        },
        size,
        span: node.span,
        in_array,
        is_key: parent.is_some() && !in_array,
        children: Vec::new(),
        hit,
    });
    if let Some(parent) = parent {
        entries[parent].children.push(index);
    }

    match &node.value {
        Value::Object(members) => {
            for (name, child) in members {
                let path = member_path(&entries[index].path, name);
                visit(
                    child,
                    Some(index),
                    name.clone(),
                    path,
                    false,
                    entries,
                    needle,
                );
            }
        }
        Value::Array(items) => {
            for (position, child) in items.iter().enumerate() {
                let label = format!("[{position}]");
                let path = format!("{}{label}", entries[index].path);
                visit(child, Some(index), label, path, true, entries, needle);
            }
        }
        _ => {}
    }
}

/// The kind, what a row shows, the size, and what the search reads of a scalar.
fn describe(value: &Value) -> (JsonKind, String, u32, Option<&str>) {
    match value {
        Value::Object(members) => (
            JsonKind::Object,
            "{ … }".to_string(),
            count(members.len()),
            None,
        ),
        Value::Array(items) => (
            JsonKind::Array,
            format!("[ {} ]", items.len()),
            count(items.len()),
            None,
        ),
        Value::String(text) => (
            JsonKind::String,
            format!("\"{}\"", cut(text)),
            0,
            Some(text),
        ),
        Value::Number(raw) => (JsonKind::Number, cut(raw), 0, Some(raw)),
        Value::Bool(true) => (JsonKind::Boolean, "true".to_string(), 0, Some("true")),
        Value::Bool(false) => (JsonKind::Boolean, "false".to_string(), 0, Some("false")),
        Value::Null => (JsonKind::Null, "null".to_string(), 0, Some("null")),
        Value::Datetime(raw) => (JsonKind::Datetime, cut(raw), 0, Some(raw)),
    }
}

/// One line, however many the value had: a row is one line high.
fn cut(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(VALUE_CHARS + 1)
        .collect();
    if line.chars().count() > VALUE_CHARS {
        format!(
            "{}…",
            line.chars().take(VALUE_CHARS - 1).collect::<String>()
        )
    } else {
        line
    }
}

/// `$.data.lines`, or `$['a key']` for a key that is no identifier.
pub(crate) fn member_path(parent: &str, key: &str) -> String {
    let identifier = key
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if identifier {
        format!("{parent}.{key}")
    } else {
        format!(
            "{parent}['{}']",
            key.replace('\\', "\\\\").replace('\'', "\\'")
        )
    }
}

fn stats(entries: &[Entry], bytes: u32) -> JsonStats {
    let keys = entries.iter().filter(|entry| entry.is_key).count();
    let depth = entries
        .iter()
        .filter(|entry| entry.container())
        .map(|entry| entry.depth)
        .max()
        .unwrap_or(0);

    JsonStats {
        keys: count(keys),
        depth,
        bytes,
    }
}

/// Which containers are open, in breadth-first order so a cap keeps the levels nearest the
/// root, and whether the cap folded any.
fn opened(entries: &[Entry], opening: &JsonOpening) -> (BTreeSet<usize>, bool) {
    let containers = entries.iter().filter(|entry| entry.container()).count();
    let asked: Option<BTreeSet<&str>> = match opening {
        JsonOpening::Paths { paths, .. } => Some(paths.iter().map(String::as_str).collect()),
        _ => None,
    };
    let revealed = revealed(entries, opening);
    let wants = |index: usize, entry: &Entry| -> bool {
        match opening {
            JsonOpening::All => true,
            JsonOpening::Initial => containers <= OPEN_WHOLE_UP_TO || entry.depth <= 1,
            JsonOpening::Paths { .. } => {
                index == 0
                    || revealed.contains(&index)
                    || asked
                        .as_ref()
                        .is_some_and(|asked| asked.contains(entry.path.as_str()))
            }
        }
    };

    let breadth_first = |skip_array_items: bool| -> (BTreeSet<usize>, bool) {
        let mut open = BTreeSet::new();
        let mut rows = 0;
        let mut capped = false;
        let mut queue = VecDeque::from([0]);
        while let Some(index) = queue.pop_front() {
            let entry = &entries[index];
            if !entry.container() || !wants(index, entry) {
                continue;
            }
            if skip_array_items && entry.in_array && index != 0 {
                capped = true;
                continue;
            }
            let shown = entry.children.len().min(ROWS_PER_NODE);
            if open.len() == MAX_NODES || rows + shown > MAX_ROWS {
                capped = true;
                continue;
            }
            open.insert(index);
            rows += shown;
            queue.extend(entry.children.iter().copied().take(ROWS_PER_NODE));
        }
        (open, capped)
    };

    let (open, capped) = breadth_first(false);
    if capped && matches!(opening, JsonOpening::All) {
        let (folded, _) = breadth_first(true);
        return (folded, true);
    }
    (open, capped)
}

/// The containers above the path to reveal, which open whatever the paths say.
fn revealed(entries: &[Entry], opening: &JsonOpening) -> BTreeSet<usize> {
    let JsonOpening::Paths {
        reveal: Some(target),
        ..
    } = opening
    else {
        return BTreeSet::new();
    };
    let mut above = BTreeSet::new();
    let mut next = entries
        .iter()
        .find(|entry| entry.path == *target)
        .and_then(|entry| entry.parent);
    while let Some(index) = next {
        above.insert(index);
        next = entries[index].parent;
    }
    above
}

fn graph(entries: &[Entry], open: &BTreeSet<usize>, folded: bool) -> JsonGraph {
    let ids: Vec<usize> = open.iter().copied().collect();
    let id_of = |index: usize| ids.binary_search(&index).ok().map(count);

    let mut nodes: Vec<JsonNode> = ids
        .iter()
        .map(|&index| {
            let entry = &entries[index];
            let rows: Vec<JsonRow> = entry
                .children
                .iter()
                .take(ROWS_PER_NODE)
                .map(|&child| {
                    let row = &entries[child];
                    JsonRow {
                        key: row.key.clone(),
                        path: row.path.clone(),
                        kind: row.kind,
                        value: row.value.clone(),
                        text: row.text.clone(),
                        size: row.size,
                        span: row.span,
                        child: id_of(child),
                        opens: row.container(),
                        hit: row.hit,
                    }
                })
                .collect();
            let hidden_rows = count(entry.children.len().saturating_sub(ROWS_PER_NODE));

            JsonNode {
                id: id_of(index).unwrap_or_default(),
                parent: entry.parent.and_then(id_of),
                path: entry.path.clone(),
                label: entry.key.clone(),
                kind: entry.kind,
                size: entry.size,
                width: width(entry, &rows),
                height: 1 + count(rows.len()) + u32::from(hidden_rows > 0),
                rows,
                hidden_rows,
                span: entry.span,
                x: 0,
                y: 0,
                hit: entry.hit,
            }
        })
        .collect();

    let (width, height) = super::layout::place(&mut nodes, COLUMN_GAP, NODE_GAP);
    JsonGraph {
        nodes,
        width,
        height,
        folded,
    }
}

/// Wide enough for its widest row, within bounds: the front cuts what still overflows.
/// Counted in characters, padding and gaps included: a row's two sides, the space between
/// key and value, and the marker of a value that opens.
fn width(entry: &Entry, rows: &[JsonRow]) -> u32 {
    let header = entry.key.chars().count() + 12;
    let widest = rows
        .iter()
        .map(|row| {
            row.key.chars().count() + row.value.chars().count() + if row.opens { 8 } else { 5 }
        })
        .max()
        .unwrap_or(0);

    count(header.max(widest)).clamp(MIN_WIDTH, MAX_WIDTH)
}

fn tree(entries: &[Entry], open: &BTreeSet<usize>) -> (Vec<JsonLine>, bool) {
    let mut lines = Vec::new();
    let mut stack = vec![0];
    while let Some(index) = stack.pop() {
        if lines.len() == MAX_TREE_LINES {
            return (lines, true);
        }
        let entry = &entries[index];
        let is_open = open.contains(&index);
        lines.push(JsonLine {
            depth: entry.depth,
            key: entry.key.clone(),
            path: entry.path.clone(),
            kind: entry.kind,
            value: entry.value.clone(),
            text: entry.text.clone(),
            size: entry.size,
            span: entry.span,
            opens: entry.container(),
            open: is_open,
            hit: entry.hit,
        });
        if is_open {
            stack.extend(entry.children.iter().rev());
        }
    }
    (lines, false)
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::super::parse::JsonErrorReason;
    use super::*;

    const INVOICE: &str = r#"{
  "id": "evt_1PqX4c",
  "type": "invoice.paid",
  "livemode": false,
  "data": {
    "object": {
      "amount_paid": 4900,
      "customer": { "name": "Ana Duval", "email": "ana@exemple.fr" },
      "lines": [
        { "description": "Pro · mensuel", "period": { "start": 1, "end": 2 } },
        { "description": "Stockage" }
      ]
    }
  }
}"#;

    /// Every container of the invoice, in the document's order.
    const CONTAINERS: [&str; 8] = [
        "$",
        "$.data",
        "$.data.object",
        "$.data.object.customer",
        "$.data.object.lines",
        "$.data.object.lines[0]",
        "$.data.object.lines[0].period",
        "$.data.object.lines[1]",
    ];

    fn query(text: &str, search: &str, opening: JsonOpening) -> JsonQuery {
        JsonQuery {
            text: text.to_string(),
            format: StructureFormat::Json,
            search: search.to_string(),
            opening,
        }
    }

    fn explored(text: &str) -> JsonView {
        explore(&query(text, "", JsonOpening::Initial))
    }

    fn opening(text: &str, opening: JsonOpening) -> JsonView {
        explore(&query(text, "", opening))
    }

    fn paths(paths: &[&str]) -> JsonOpening {
        JsonOpening::Paths {
            paths: paths.iter().map(|path| (*path).to_string()).collect(),
            reveal: None,
        }
    }

    fn searched(search: &str) -> JsonView {
        explore(&query(INVOICE, search, JsonOpening::Initial))
    }

    /// The nodes drawn, by path.
    fn drawn(view: &JsonView) -> Vec<&str> {
        view.graph
            .nodes
            .iter()
            .map(|node| node.path.as_str())
            .collect()
    }

    fn node<'a>(view: &'a JsonView, path: &str) -> &'a JsonNode {
        let found = view.graph.nodes.iter().find(|node| node.path == path);
        found.unwrap_or_else(|| panic!("no node at {path}"))
    }

    fn numbers(count: usize) -> String {
        let numbers: Vec<String> = (0..count).map(|i| i.to_string()).collect();
        format!("[{}]", numbers.join(","))
    }

    /// `count` objects in one array.
    fn objects(count: usize) -> String {
        let items: Vec<String> = (0..count).map(|i| format!(r#"{{"i": {i}}}"#)).collect();
        format!("[{}]", items.join(","))
    }

    /// `count` arrays of `each` objects, in one object.
    fn arrays(count: usize, each: usize) -> String {
        let arrays: Vec<String> = (0..count)
            .map(|i| format!(r#""a{i}": {}"#, objects(each)))
            .collect();
        format!("{{{}}}", arrays.join(","))
    }

    // ── What is open ──

    #[test]
    fn a_small_document_opens_whole() {
        let view = explored(INVOICE);

        assert_eq!(drawn(&view), CONTAINERS);
        assert!(view.error.is_none() && !view.graph.folded);
    }

    /// Sixty-four containers, then one more: the root, its arrays, their objects.
    #[test]
    fn a_document_past_what_opens_whole_opens_on_its_first_level() {
        let (whole, past) = (explored(&arrays(3, 20)), explored(&arrays(2, 31)));

        assert_eq!(whole.graph.nodes.len(), OPEN_WHOLE_UP_TO);
        assert_eq!(drawn(&past), ["$", "$.a0", "$.a1"]);
    }

    #[test]
    fn the_paths_asked_open_and_none_under_a_closed_one() {
        let view = opening(INVOICE, paths(&["$.data", "$.data.object.customer"]));

        assert_eq!(drawn(&view), ["$", "$.data"]);
        assert_eq!(node(&view, "$.data").rows[0].child, None);
    }

    /// Its rows count what they hold.
    #[test]
    fn no_path_asked_opens_the_root_alone() {
        let view = opening(INVOICE, paths(&[]));

        assert_eq!(drawn(&view), ["$"]);
        let data = &node(&view, "$").rows[3];
        assert_eq!(
            (data.path.as_str(), data.child, data.size),
            ("$.data", None, 1)
        );
    }

    #[test]
    fn a_path_revealed_opens_everything_above_it() {
        let reveal = |path: &str| JsonOpening::Paths {
            paths: Vec::new(),
            reveal: Some(path.to_string()),
        };

        let view = opening(INVOICE, reveal("$.data.object.lines[1].description"));
        let expected = [
            "$",
            "$.data",
            "$.data.object",
            "$.data.object.lines",
            "$.data.object.lines[1]",
        ];
        assert_eq!(drawn(&view), expected);
        assert_eq!(drawn(&opening(INVOICE, reveal("$.gone"))), ["$"]);
    }

    /// 3,021 containers, each array within a node's rows: the arrays stay folded, and it is said.
    #[test]
    fn opening_everything_folds_arrays_past_what_can_be_drawn() {
        let view = opening(&arrays(20, 150), JsonOpening::All);

        assert!(view.graph.folded);
        assert_eq!(view.graph.nodes.len(), 21);
        let first = &view.graph.nodes[1];
        assert!(
            first
                .rows
                .iter()
                .all(|row| row.opens && row.child.is_none())
        );
    }

    /// The cap keeps the levels nearest the root, and nothing says the arrays were folded.
    #[test]
    fn opening_by_paths_stops_at_what_can_be_drawn() {
        let text = arrays(20, 150);
        let every: Vec<String> = explore(&query(&text, "i", JsonOpening::All))
            .matches
            .iter()
            .filter_map(|path| path.strip_suffix(".i").map(str::to_string))
            .chain((0..20).map(|i| format!("$.a{i}")))
            .collect();

        let view = opening(
            &text,
            JsonOpening::Paths {
                paths: every,
                reveal: None,
            },
        );

        let arrays = view
            .graph
            .nodes
            .iter()
            .filter(|node| node.kind == JsonKind::Array);
        assert_eq!(arrays.count(), 20);
        assert!(view.graph.nodes.len() <= MAX_NODES);
    }

    #[test]
    fn no_more_rows_are_drawn_than_a_graph_can_hold() {
        // 120 arrays of 200 numbers: 24,000 rows asked, 120 nodes.
        let arrays: Vec<String> = (0..120).map(|_| numbers(ROWS_PER_NODE)).collect();
        let view = opening(&format!("[{}]", arrays.join(",")), JsonOpening::All);

        let rows: usize = view.graph.nodes.iter().map(|node| node.rows.len()).sum();
        assert!(rows <= MAX_ROWS, "{rows}");
        assert!(view.graph.folded);
    }

    #[test]
    fn only_the_rows_shown_can_open() {
        let view = opening(&objects(MAX_NODES + 50), JsonOpening::All);

        assert!(!view.graph.folded);
        assert_eq!(view.graph.nodes.len(), 1 + ROWS_PER_NODE);
    }

    // ── A node ──

    #[test]
    fn a_node_lists_its_values_as_rows_of_one_line() {
        let text = r#"{"s": "paid", "n": 4900, "t": true, "f": false, "z": null, "o": {"a": 1}, "l": [1, 2, 3]}"#;
        let view = explored(text);

        let rows: Vec<_> = node(&view, "$")
            .rows
            .iter()
            .map(|row| {
                (
                    row.key.as_str(),
                    row.value.as_str(),
                    row.kind,
                    row.size,
                    row.opens,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("s", "\"paid\"", JsonKind::String, 0, false),
                ("n", "4900", JsonKind::Number, 0, false),
                ("t", "true", JsonKind::Boolean, 0, false),
                ("f", "false", JsonKind::Boolean, 0, false),
                ("z", "null", JsonKind::Null, 0, false),
                ("o", "{ … }", JsonKind::Object, 1, true),
                ("l", "[ 3 ]", JsonKind::Array, 3, true),
            ]
        );
    }

    #[test]
    fn a_node_says_what_it_is_under_and_links_the_rows_it_opened() {
        let view = explored(INVOICE);
        let (root, data, lines) = (
            node(&view, "$"),
            node(&view, "$.data"),
            node(&view, "$.data.object.lines"),
        );

        assert_eq!(
            (root.label.as_str(), root.kind, root.size, root.parent),
            ("$", JsonKind::Object, 4, None)
        );
        assert_eq!(
            (data.parent, root.rows[3].child),
            (Some(root.id), Some(data.id))
        );
        assert_eq!(
            (lines.label.as_str(), lines.kind, lines.size),
            ("lines", JsonKind::Array, 2)
        );
        assert_eq!(node(&view, "$.data.object.lines[0]").label, "[0]");
        assert_eq!(lines.rows[1].key, "[1]");
    }

    #[test]
    fn a_long_array_shows_its_first_rows_and_counts_the_rest() {
        for (count, rows, hidden, height) in [
            (ROWS_PER_NODE, 200, 0, 201),
            (ROWS_PER_NODE + 1, 200, 1, 202),
            (500, 200, 300, 202),
        ] {
            let view = explored(&numbers(count));
            let root = node(&view, "$");
            assert_eq!(
                (root.rows.len(), root.hidden_rows, root.height),
                (rows, hidden, height)
            );
        }
    }

    #[test]
    fn a_value_keeps_where_it_is_in_the_text() {
        let view = explored(INVOICE);
        let row = &node(&view, "$").rows[0];

        assert_eq!(
            &INVOICE[row.span.start as usize..row.span.end as usize],
            "\"evt_1PqX4c\""
        );
    }

    /// « Copier la valeur » put `"Lyon"` in the clipboard, its quotes with it (COD-23).
    #[test]
    fn a_string_carries_its_own_text_unquoted_and_nothing_else_does() {
        let view = explored(r#"{"ville": "Ly\"oné", "n": 4, "o": {"a": 1}}"#);

        let texts: Vec<_> = node(&view, "$")
            .rows
            .iter()
            .map(|row| row.text.as_deref())
            .collect();
        assert_eq!(texts, [Some("Ly\"oné"), None, None]);
        let lines: Vec<_> = view.tree.iter().map(|line| line.text.as_deref()).collect();
        assert_eq!(lines, [None, Some("Ly\"oné"), None, None, None]);
    }

    #[test]
    fn a_value_is_cut_to_one_line_of_what_a_row_holds() {
        let shown = |text: &str| {
            node(&explored(&format!("[{text}]")), "$").rows[0]
                .value
                .clone()
        };
        let long = |count: usize| format!("\"{}\"", "x".repeat(count));

        assert_eq!(shown(r#""a\nb\tc""#), "\"a b c\"");
        assert_eq!(shown(&long(VALUE_CHARS)), long(VALUE_CHARS));
        assert_eq!(
            shown(&long(VALUE_CHARS + 1)),
            format!("\"{}…\"", "x".repeat(VALUE_CHARS - 1))
        );
        assert_eq!(
            shown(&"1".repeat(60)),
            format!("{}…", "1".repeat(VALUE_CHARS - 1))
        );
    }

    #[test]
    fn a_key_that_is_no_identifier_is_quoted_in_its_path() {
        let view = explored(
            r#"{"a key": 1, "it's": 2, "b\\s": 3, "1a": 4, "ok_1": 5, "$x": 6, "_": 7, "é": 8, "": 9}"#,
        );

        let paths: Vec<&str> = node(&view, "$")
            .rows
            .iter()
            .map(|row| row.path.as_str())
            .collect();
        assert_eq!(
            paths,
            [
                "$['a key']",
                r"$['it\'s']",
                r"$['b\\s']",
                "$['1a']",
                "$.ok_1",
                "$.$x",
                "$._",
                "$['é']",
                "$['']"
            ]
        );
    }

    // ── The layout ──

    #[test]
    fn levels_go_left_to_right_each_as_wide_as_its_widest_node() {
        let view = explored(INVOICE);
        let column = |path: &str| (node(&view, path).x, node(&view, path).width);

        let (root, data) = (column("$"), column("$.data"));
        assert_eq!(root.0, 0);
        assert_eq!(data.0, root.1 + COLUMN_GAP);
        let (customer, lines) = (
            column("$.data.object.customer"),
            column("$.data.object.lines"),
        );
        assert_eq!(customer.0, lines.0);
        assert_eq!(
            column("$.data.object.lines[0]").0,
            customer.0 + customer.1.max(lines.1) + COLUMN_GAP
        );
        let period = column("$.data.object.lines[0].period");
        assert_eq!(view.graph.width, period.0 + period.1);
    }

    /// Under its header line, beside the row that opens it, whenever the nodes above leave room.
    #[test]
    fn a_child_is_beside_its_row_and_below_the_one_before_it() {
        let view = explored(INVOICE);
        let (data, customer, lines) = (
            node(&view, "$.data"),
            node(&view, "$.data.object.customer"),
            node(&view, "$.data.object.lines"),
        );

        assert_eq!(data.y, 1 + 3);
        assert_eq!(customer.y, node(&view, "$.data.object").y + 1 + 1);
        assert_eq!(lines.y, customer.y + customer.height + NODE_GAP);
        let bottom = view
            .graph
            .nodes
            .iter()
            .map(|node| node.y + node.height)
            .max();
        assert_eq!(Some(view.graph.height), bottom);
    }

    #[test]
    fn a_node_is_as_wide_as_its_widest_row_within_bounds() {
        let width = |text: &str| node(&explored(text), "$").width;

        assert_eq!(width(r#"{"a": 1}"#), MIN_WIDTH);
        assert_eq!(width(r#"{"a key of some length": 1234}"#), 20 + 4 + 5);
        assert_eq!(width(r#"{"a key of some length": {}}"#), 20 + 5 + 8);
        assert_eq!(
            width(&format!(r#"{{"key": "{}"}}"#, "x".repeat(200))),
            MAX_WIDTH
        );
        let long = explored(r#"{"a label longer than its rows": {"a": 1}}"#);
        assert_eq!(long.graph.nodes[1].width, 28 + 12);
    }

    // ── The search ──

    #[test]
    fn a_search_finds_keys_and_values_folded_like_every_search() {
        for (search, found) in [
            ("mensuel", "$.data.object.lines[0].description"),
            ("EXEMPLE", "$.data.object.customer.email"),
            (" Period ", "$.data.object.lines[0].period"),
            ("4900", "$.data.object.amount_paid"),
            ("false", "$.livemode"),
        ] {
            let view = searched(search);
            assert_eq!(view.matches, [found], "{search}");
            assert_eq!(view.match_count, 1);
        }
    }

    #[test]
    fn a_search_of_nothing_or_of_the_root_finds_nothing() {
        for search in ["", "  ", "$", "nowhere"] {
            assert_eq!(searched(search).match_count, 0, "{search:?}");
        }
    }

    #[test]
    fn what_a_search_found_is_marked_in_the_graph_and_the_tree() {
        let view = searched("period");

        assert!(node(&view, "$.data.object.lines[0].period").hit);
        assert!(node(&view, "$.data.object.lines[0]").rows[1].hit);
        assert!(!node(&view, "$.data.object.lines[0]").rows[0].hit);
        let marked: Vec<&str> = view
            .tree
            .iter()
            .filter(|line| line.hit)
            .map(|line| line.key.as_str())
            .collect();
        assert_eq!(marked, ["period"]);
    }

    /// Stepping to one opens its ancestors.
    #[test]
    fn a_search_covers_what_is_not_open_in_the_document_s_order() {
        let view = explore(&query(INVOICE, "description", paths(&[])));

        let expected = [
            "$.data.object.lines[0].description",
            "$.data.object.lines[1].description",
        ];
        assert_eq!(view.matches, expected);
        assert_eq!(view.graph.nodes.len(), 1);
    }

    #[test]
    fn the_matches_listed_are_capped_and_all_counted() {
        let text = objects(MAX_MATCHES + 10);

        let view = explore(&query(&text, "i", JsonOpening::Initial));

        assert_eq!((view.matches.len(), view.match_count), (MAX_MATCHES, 1010));
    }

    // ── The tree, the counts ──

    #[test]
    fn the_tree_lists_what_is_open_in_the_document_s_order() {
        let view = opening(INVOICE, paths(&["$.data"]));

        let lines: Vec<_> = view
            .tree
            .iter()
            .map(|line| (line.depth, line.key.as_str(), line.opens, line.open))
            .collect();
        assert_eq!(
            lines,
            [
                (0, "$", true, true),
                (1, "id", false, false),
                (1, "type", false, false),
                (1, "livemode", false, false),
                (1, "data", true, true),
                (2, "object", true, false),
            ]
        );
        assert!(!view.tree_truncated);
    }

    #[test]
    fn the_tree_stops_at_what_a_list_can_hold() {
        let whole = opening(&numbers(MAX_TREE_LINES - 1), JsonOpening::All);
        let cut = opening(&numbers(MAX_TREE_LINES), JsonOpening::All);

        assert_eq!(
            (whole.tree.len(), whole.tree_truncated),
            (MAX_TREE_LINES, false)
        );
        assert_eq!((cut.tree.len(), cut.tree_truncated), (MAX_TREE_LINES, true));
    }

    #[test]
    fn the_keys_the_levels_and_the_bytes_are_counted() {
        for (text, keys, depth) in [
            (INVOICE, 15, 5),
            ("42", 0, 0),
            ("[]", 0, 0),
            (r#"{"a": {"b": 1}}"#, 2, 1),
            (r#"[{"é": [[1]]}]"#, 1, 3),
        ] {
            let stats = explored(text).stats;
            assert_eq!(
                (stats.keys, stats.depth, stats.bytes as usize),
                (keys, depth, text.len()),
                "{text}"
            );
        }
    }

    #[test]
    fn an_invalid_document_says_where_and_draws_nothing() {
        let view = explored("{\"a\": }");

        let error = view.error.unwrap();
        assert_eq!((error.line, error.column), (1, 7));
        assert!(view.graph.nodes.is_empty() && view.tree.is_empty() && view.matches.is_empty());
        assert_eq!(
            view.stats,
            JsonStats {
                keys: 0,
                depth: 0,
                bytes: 7
            }
        );
    }

    #[test]
    fn a_scalar_document_is_one_line_and_no_node() {
        let view = explored("42");

        assert!(view.graph.nodes.is_empty());
        assert_eq!((view.tree.len(), view.tree[0].value.as_str()), (1, "42"));
        assert_eq!((view.graph.width, view.graph.height), (0, 0));
    }

    /// One model, a reader per format: the caps are the model's.
    #[test]
    fn another_format_is_explored_in_the_same_model_under_the_same_caps() {
        let yaml = |text: &str, opening| {
            explore(&JsonQuery {
                format: StructureFormat::Yaml,
                ..query(text, "", opening)
            })
        };
        let items = (0..150)
            .map(|i| format!("  - i: {i}\n"))
            .collect::<Vec<_>>()
            .concat();
        let lists = (0..20)
            .map(|i| format!("a{i}:\n{items}"))
            .collect::<Vec<_>>()
            .concat();

        let capped = yaml(&lists, JsonOpening::All);
        assert_eq!((capped.graph.folded, capped.graph.nodes.len()), (true, 21));

        let small = yaml("name: api\nports: [80]\n---\nb: 1\n", JsonOpening::Initial);
        let tree: Vec<&str> = small.tree.iter().map(|line| line.path.as_str()).collect();
        assert_eq!(tree, ["$", "$.name", "$.ports", "$.ports[0]"]);
        assert_eq!(small.notices, [JsonNotice::FirstDocumentOnly]);

        let broken = yaml("a: [1\n", JsonOpening::Initial);
        assert_eq!(
            broken.error.map(|error| error.reason),
            Some(JsonErrorReason::Malformed)
        );
    }

    #[test]
    fn a_date_is_a_kind_of_its_own() {
        let view = explore(&JsonQuery {
            format: StructureFormat::Toml,
            ..query("d = 1979-05-27\n", "1979", JsonOpening::Initial)
        });

        let row = &node(&view, "$").rows[0];
        assert_eq!(
            (row.kind, row.value.as_str(), row.hit),
            (JsonKind::Datetime, "1979-05-27", true)
        );
    }
}
