# The JSON explorer and visualiser

A structured snippet (or an HTTP answer) explored as a graph or a tree: the model Rust answers,
and how the interface draws it. [Home](../README.md) · [Tools](tools.md)

**In short**

- `json::model::explore` takes a **text**, a search and an opening (`JsonQuery`), and answers
  everything to draw (`JsonView`).
- JSON, YAML, TOML and XML each have a reader into one tree; everything below is shared.
- The interface keeps no set of its own: it sends the paths it was given, and Rust decides.
- Caps keep any document drawable: 256 levels, 2 000 nodes, 20 000 rows.

## Exploring a JSON snippet

A snippet whose language has a reader (`json::read::explorable_format`: JSON, YAML, TOML, XML) has a
band of its own: **Code / Graph / Tree**, « Side by side », and « valid » or where the draft stops
parsing.

- **The explorer reads no global state** (`widgets::json_explorer`: the explorer, its graph and its
  tree), so an HTTP answer shows one too. Its state is the caller's `Explorer`, kept by the editor
  (`overlays::editor::json_view`); the answer is `ExploredState`'s, a `QueryCell` on `compute`, with
  the text it was made of, whose spans point into it rather than into the draft typed since.
- **The draft is explored as it is typed**, debounced; a note just opened is explored at once.
- **Side by side**: the code on the left, the visualiser on the right, split by
  `widgets::split_handle`; the layout and share are `json_view::Layout`, kept for the session.
  Under 700 px of body it is not squeezed. The two select in step: a node chosen selects its span in
  the code and lights its lines (`EditorView::lit_lines`); the caret selects `entry_at` its offset.
- **What is open is read back from each answer**: the interface sends the paths of the nodes it was
  given, plus or minus the one clicked, and Rust decides what that opens, caps included. Stepping to
  a match sends it as `reveal`, and Rust opens what is above it.
- **The graph draws in the layout's units**: a node's `x` and `width` in columns of the monospace
  font, its `y` in lines, times the zoom; edges are cubic curves. Only the nodes on the ground are
  drawn.
- ⚠️ **One gesture for both**: a press on a node moves it, anywhere else it pans; the wheel pans;
  the zoom is three buttons. Every node, header and row takes its id from its path
  (`widgets::region`), or a drag would lose its node when the culling changes. The keyboard twin: a
  cursor on the ground, the one tab stop — arrows walk the rows, Enter opens or closes, Alt and an
  arrow move a node, Escape goes up.
- An entry's AccessKit node carries its path as its description and a container's state as
  `expanded`: what kittest and the journeys find it by.
- « Show in the code » goes back to Code with the value **selected**, its UTF-16 span turned into the
  rope's characters (`utf16_slice`, `span_of`).

## The JSON visualiser's model

`json::model::explore`, asked through `api::json::explore`, takes no lock and runs on `compute`: a
document of a few megabytes is not the window's thread's to parse.

- **One model, a reader per format** (`json/read.rs`): a reader turns its text into one tree of values
  with spans; entries, opening, caps, layout and search are shared. A new format is a reader and a
  line in `StructureFormat`. A reader's refusals are words that never cross: it answers `malformed`
  and where (`json/position.rs`).

| Format | Reader                                   | What it does that the others do not                                                                  |
| ------ | ---------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| JSON   | `json/parse.rs`, its own                 | `serde_json` forgets where a value sits; offsets in UTF-16 units. ⚠️ Nesting capped at 256, or `[[[[…` would overflow the stack |
| YAML   | `json/yaml.rs`, `yaml-rust2`'s events    | the first document of a stream (said); an alias read as what it names; ⚠️ aliases are copies, counted, so a bomb stops (`tooLarge`) |
| TOML   | `json/toml.rs`, the `toml` crate's spans | ⚠️ the crate's map is sorted: members put back in the text's order by their span; numbers and datetimes as written |
| XML    | `json/xml.rs`, `quick-xml`               | the converter's convention (`@name`, `#text`, a repeated element as a list); the converter and the diff read XML through it (`xml::to_value`) |

- **Entries, flattened once** (`json/model.rs`): every value with its key, its JSONPath
  (`$.data.lines[0]`, `$['a key']`), a one-line display cut to 40 characters, and whether the search
  hits it (`view::fold`). The graph, the tree, the matches and the counts read that list.
- **The opening is one set for both views**: `initial` (the whole document up to 64 containers, its
  first level past that), `all`, or the paths held open. « Collapse all » is the opening with no
  path; a selection the folded view no longer draws falls back to the nearest entry holding it.
- ⚠️ **Nothing is sent that cannot be drawn**: at most 2 000 nodes and 20 000 rows, filled
  breadth-first so a cap keeps the levels nearest the root; past it, `all` folds arrays and says so
  (`folded`). A node shows its first 200 rows; the tree stops at 5 000 lines.
- **Placed in Rust** (`json/layout.rs`), in grid units: one column per level, each as wide as its
  widest node.
- **The matches cover the whole document**, open or not: stepping to one opens its ancestors.
- **A node can be moved; the layout stays Rust's**: an offset per node, by path, in the `Explorer` —
  never in the note — so an edited document keeps every node whose path survives. A gesture commits
  on release, the pointer taken only past 4 px. « Reset the layout » drops them all.
