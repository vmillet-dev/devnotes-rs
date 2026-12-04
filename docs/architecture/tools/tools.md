# Tools

The Tools area: the one contract every tool keeps, the catalogue and its home, and what each
group of tools decides in Rust. [Home](../README.md) · [The identity tool](identity.md) ·
[The JSON explorer](json.md)

**In short**

- A tool is a **pure Rust function** (`engine::tools::<module>`) **and a drawing**
  (`ui::tools::catalogue::<id>`); everything around it is written once.
- It runs on the `compute` queue: no lock, never the window's thread.
- `result` is an output, never an input: a key, a password or a token typed into a tool cannot
  reach a note.
- What a tool holds lives for the session, in memory; a secret dies when the tool is left.

## The tools: one contract, and the rest written once

The area (`ui::tools`) is a home, a rail and a frame, and a tool is what the frame draws. The
catalogue in its panels, the search, the recent and starred tools, the breadcrumb and « Clear » are
written once, and know a tool only through the `Tool` trait (`tools/mod.rs`):

| Method       | Does                                                                                                         |
| ------------ | ------------------------------------------------------------------------------------------------------------ |
| `update()`   | once a frame on screen: what its inputs ask now, and the answers that came                                   |
| `ui()`       | its body in the frame, from the kit `tools/ui/`                                                              |
| `result()`   | what « Save as a note » keeps (`ToolResult`, with an optional `warning` the dialog says). ⚠️ An output, never an input |
| `imported()` | what a note gave an input the catalogue lists in `from_note`, copied in once                                 |
| `sample()`   | « Example »: test data that replaces the inputs; never a real secret                                         |
| `clear()`    | « Clear »                                                                                                     |
| `left()`     | the tool leaves the screen: a secret held is zeroed                                                          |

- **The catalogue is one list** (`tools/catalogue.rs`), a tool a file beside it: an id, a category,
  keywords, the inputs a note can fill, what makes its session. The name and the line are read from
  the id (`tools.<id>.name`, `.description`).
- **What a tool holds lives for the session** (`tools::View`, made the first time it is opened):
  left for another tool or the notes, it is found as it was. In memory only, gone when the library
  changes. ⚠️ A secret is never kept in a session.
- **Every tool calls Rust the same way** (`tools::live::Live`, a `QueryCell` on `compute`): the
  request as the inputs change, debounced (`motion::TYPING`), compared by value, the previous answer
  on screen until the next lands. A tool's own failure (a line that does not parse) is part of its
  answer, drawn in place. ⚠️ What describes the answer on screen reads `answered()` — the request it
  was computed from — never the inputs as they stand, which already describe the next one.
- **An input can be filled from a note** (`ToolEntry::from_note`): the kinds and languages a note
  may have (`NoteInput`); the picker asks Rust (`query_notes`, every space), reads the note whole,
  and copies it in once — nothing ties the tool to the note afterwards. An input declared nowhere
  has no button, so a key, a password, a token or a card number never takes a note.
- **« Save as a note » belongs to the frame** (`http::save_as_note`, the same dialog as an HTTP
  answer): a title the tool proposes, a space and a folder (those open by default), tags; the kind
  and language are the tool's; the source « Tools / <tool> ».
- **A tool reading a file takes its path** (`tools/files.rs`): Rust reads the bytes where they lie,
  up to `MAX_SENT_BYTES` (10 MB) for what is shown; a missing file is part of the answer
  (`FileProblem`). Bytes that are no text are written to a file, never to a note.
- **Randomness is the system's** (`getrandom`) for what is secret, drawn by rejection so no
  character comes up more often; a system without randomness is an `AppError`, never a weaker
  fallback. A generation that is no secret is drawn from a seed (`SplitMix64`), said and reusable.

### The home, the search, the recents

- **Searching folds in the core and matches on screen** (`api::tools::fold`, called directly, D12):
  the names and lines are translations Rust does not know. A tool is found by its name, its line,
  its keywords and **its category's name** (« generator » finds the three generators).
- **The search reads inside the references too**, in a second group: a row an entry, what it is
  called and where it lives (« 418 I'm a teapot — HTTP status codes »), four a reference then
  « n more ». The tables are built by the first thing typed, once a language; a single character
  searches no reference. Choosing a row opens the reference on it (`Tool::opened`,
  `Opening::OnRow`), lit until searched by hand.
- **The keyboard reaches the results**: Enter opens the first (a tool before a reference's row);
  ↓ goes into them and the arrows walk them; Escape empties the search, a second one leaves the
  field. `Ctrl+Shift+T` opens the home on its search from any area.
- **Recent and starred tools are application preferences** (`recentTools`, `favouriteTools`): ids
  and instants, nothing typed. Sixteen recents are kept (`KEPT_RECENTS`) and five shown
  (`SHOWN_RECENTS`). « Favourites » is a section above « Recent » and an entry of the rail that
  narrows the home as a category does (`Filter`); a search still answers over the whole catalogue.
  An id the catalogue no longer has is skipped by whoever lists it.
- **The home's panels are stacks in columns** (`column_count` at 260 px, `stack_in_columns`), the
  tallest as short as it can be.

### Adding a tool

1. `crates/engine/src/tools/<module>.rs`: the function, its request and answer types, its tests.
2. `ui/src/api/tools.rs`: one function through `backend.compute`.
3. `ui/src/tools/catalogue/<id>.rs`: a struct implementing `Tool`; in `catalogue.rs`, an entry and a
   `mod`. A reference is `Reference::of(table)` and a line of `REFERENCES`.
4. `tools.<id>.*` in both locales, a kittest over a real core, a row in journey 8's table; the
   captures walk the catalogue by themselves.

What every tool draws alike is the kit, `tools/ui/`: `columns`, `line`, `section_head`,
`text_area`, `card`, `ResultRow`, `OutputRow`, `CopyValue`, `notice`, `code_output`. Past
`LONG_RESULT` characters a result takes the card's width under its name and scrolls past eight
lines; a results card puts its rows two abreast once it holds two of `ROW_MIN`.

## What each tool decides in Rust

| Tools                    | Module                       | The rule                                                                                                    |
| ------------------------ | ---------------------------- | ----------------------------------------------------------------------------------------------------------- |
| case converter, slug     | `text.rs`                    | words split at separators, a capital after a lower case or a digit, an acronym's end; code cases strip accents on request, a French title keeps its small words low |
| text statistics          | `stats.rs`                   | characters as grapheme clusters, code points, UTF-16 units, UTF-8 bytes, words by UAX #29; invisible characters named |
| identifiers              | `identifiers.rs`             | UUID v4 and v7, ULID (counting up within a millisecond), NanoID, CUID2, `ObjectId`, KSUID, each held to its published vectors; a pasted one gives back its instant and its drawn part |
| bases                    | `bases.rs`, `image.rs`       | Base64, Base64 URL, Base32, hex, binary, decimal at once; a paste read by its shape, narrowest first; a decoding that is a picture (PNG, JPEG, GIF, WebP, SVG — nothing in an SVG runs) is shown, past 2 MB named only |
| hashes, HMAC             | `hash.rs`                    | a file hashed a block at a time; a pasted signature compared with every algorithm; ⚠️ the HMAC key zeroed when the tool leaves and once used |
| passwords                | `random.rs`                  | the system's randomness, by rejection; a note keeping one is warned against (`ToolResult.warning`) |
| QR code                  | `qr.rs`                      | the payload (Wi-Fi, `mailto:`, a vCard 3.0 folded at 75 octets) in byte mode; ⚠️ white plate, black modules in both themes; the PNG and SVG from the same modules |
| CIDR                     | `cidr.rs`                    | on a `u128`, both families; the IANA special ranges; ⚠️ counts cross as decimal text (`::/0` holds 2¹²⁸); splits, an address plan, a list merged into the fewest blocks |
| colour                   | `colour.rs`                  | four notations, OKLab, OKLCH (out of gamut, chroma given up), the WCAG ratio, and the nearest fix that reaches the next level |
| converter                | `convert.rs`                 | every format through one `serde_json::Value` (⚠️ `preserve_order` on); YAML by `yaml-rust2` with `<<` merged by hand; XML by one convention (`@name`, `#text`); what a format cannot hold answered with its JSONPath |
| JSON generator           | `generate.rs`                | from a schema (the keywords it draws from, `UNDERSTOOD`; others listed back) or a model; ⚠️ an example read as a schema is said and draws nothing (`schema::reads_as_a_schema`); a seed of any text (`generate::fnv1a`) |
| cron                     | `cron.rs`                    | read by hand field by field (a refusal names its field), then by `croner`; runs listed or **counted by the day** between two moments (`CronWindow`, `runs_a_day`); `@midnight` expanded here; the sentence built from translation keys in the interface |
| diff                     | `text_diff.rs`, `diff.rs`    | text by lines, then words or characters inside; values by key and by longest common sequence, a JSONPath a change, an RFC 6902 patch; ⚠️ a side read as YAML that is one plain scalar is `NotStructured` |
| dates, durations, zones  | `dates.rs`, `durations.rs`, `zones.rs` | an instant by its magnitude or shape, ISO 8601 parsed by hand to say where it stops; ⚠️ `within_range` before chrono panics; a gap by the calendar and by the clock; the IANA database compiled in (`chrono-tz`), the zone list the one thing a tool keeps on disk (`timeZones`) |
| numbers, sizes, transfer | `numbers.rs`, `sizes.rs`, `transfer.rs` | exact decimals (`rust_decimal`); a size counted in bits, so `1 GB` is exactly `1000000000` bytes; `gb` is bytes, `Gb` bits |
| permissions              | `permissions.rs`             | octal, `ls -l` letters and the grid; a mode that is likely a mistake named as a typed warning |
| check digits             | `checks.rs`                  | Luhn, a card's network as a hint, an IBAN's mod 97 and its country's format (`iban_validate`), a French RIB key; ⚠️ a card number or an IBAN dies with the tool |
| JWT                      | `jwt.rs`                     | decoded without a JWT crate; times read against now; HS256/384/512 verified in constant time, others named, `alg: none` flagged; ⚠️ the token and secret zeroed once answered |
| references               | `catalogue/<id>.rs`          | a table to search: the facts in Rust or `catalogue/facts/<id>.json`, the words in `crates/i18n/translations/references/<id>.{fr,en}.json`, read with `i18n::as_written` (⚠️ never `translate`: the Mustache sheet speaks of `{{ }}`) |
| line breaks              | (interface)                  | ⚠️ a paste is read from the native clipboard, which alone keeps CRLF and CR                                |

The percentages are lines of a Calcul note (`notes::calc`), not a tool.
