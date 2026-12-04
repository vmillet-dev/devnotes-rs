# Tools

The tools and their one contract, and the JSON explorer and visualiser. [Home](../README.md)

## The tools: one contract, and the rest written once

The Outils area (`ui/src/tools/`) is a home, a rail and a frame, and a tool is what the frame draws.
**A tool is a pure Rust function and a drawing**; everything around it — the catalogue in its
panels, the search, the recent and starred tools, the breadcrumb, Vider — is written once, and
knows a tool only through the `Tool` trait (`tools/mod.rs`):

- `update()`, once a frame on screen: what its inputs ask now, and the answers that came.
- `ui()`, its body in the frame, built from `tools/ui/`: two columns, fields, result and output
  rows, a copy button, the reference table.
- `result()`, what "Enregistrer comme note" keeps, through the dialog an HTTP answer uses. ⚠️ An
  output, never an input: an HMAC key or a password typed into a tool cannot reach a note, because
  nothing in the contract carries one.
- `imported()`, what a note gave an input the catalogue lists in `from_note`, copied in once. A
  key, a password, a token or a card number is never one: its field offers no import.
- `sample()`, which « Exemple » calls: the tool fills its inputs with test data, and replaces
  what was there. Never a real secret (a token signed with « secret », the published example
  IBAN). Optional: a tool with nothing to fill offers no button.
- `clear()`, which Vider calls.

**The catalogue is one list** (`tools/catalogue.rs`), each tool in a file beside it: an id, a
category, keywords, the inputs a note can fill, and what makes its session. The name and the line
are read from the id (`tools.<id>.name`, `.description`).

**What a tool holds lives for the session** (`tools::View`, a session a tool, made the first time
it is opened): left for another tool or for the notes, it is found as it was. In memory only —
never on disk — and gone when the library changes. ⚠️ A secret is never kept in a session: a key
or a generated password dies with the tool when it is left.

**Every tool calls Rust the same way** (`tools::live::Live`, over a `QueryCell`, on the `compute`
queue): the request as the inputs change, debounced as a deadline, compared by value, and the
previous answer on screen until the next lands; `None` asks nothing. A tool's own failure, a line
that does not parse, is part of its answer and drawn in place; `Live` reports only the unexpected.

⚠️ Since the previous answer stays on screen, whatever describes it — a label, a note's language
or title, a direction — reads `answered()`, the request that answer was computed from, and never
the inputs as they stand: for a debounce and a round trip they already describe the next one, and
a plain digest would read "HMAC-SHA256" — on screen, in a copy, in a note.

**Searching the catalogue folds in the core and matches on screen** (`api::tools::fold`, called
directly, D12): it matches the translated names and lines, and Rust knows no string the user
reads. A tool is found by its name, its line, its keywords and **the name of its category**:
« generateur » finds the three tools filed under « Générateurs ».

**The search reads inside the references too**, in a second group under the tools that match
(« Dans les références »): a row an entry, what it is called, what it means and where it lives
(« 418 I'm a teapot — Codes de statut HTTP »), four a reference then « n autres ».

- **A reference is data apart from its drawing** (`catalogue/<id>.rs`): the facts in a table of
  its own, or in `catalogue/facts/<id>.json` when a row has more to say than a line holds (a long
  table of same-shaped Rust literals reads as duplication), its words in each language, the rows built from them, what a row is called away from
  its table (`ReferenceRow::found_as`), and its own matcher when it reads a query its own way. The
  reference's table draws those rows and the home searches them (`Table::found`, the list
  `catalogue::REFERENCES`): one function builds, one matcher finds, so « too many » finds the
  same rows from either field.
- **Built by the first thing typed, not by the home opening** (`home/hits.rs`): the nine tables
  in the language on screen, once a language. A single character searches no reference — it is
  nearly every row of each.
- **Choosing a row opens the reference on it** (`Tool::opened`, `Opening::OnRow`): its own search
  emptied, the row brought into view once and lit, until the reference is searched by hand.
  « n autres » opens it searched for what was typed on the home (`Opening::Searched`).

**The keyboard reaches the results**: Enter in the field opens the first — a tool before a
reference's row, marked `↵` — the down arrow goes into them and the arrows walk them in the
order they are read, back up to the field; Escape empties the search, a second one leaves the
field.

**The recent tools are an application preference** (`devnotes.recentTools`): which and when,
nothing typed into them. Sixteen are kept (`KEPT_RECENT_TOOLS`) and five shown
(`MAX_RECENT_TOOLS`): the home shows the five opened last, and the rail of an open tool the
first five that its section above does not already list — no tool twice in one rail, and five
all the same. A favourite is left out of the home's recents: it has its chip above them.

**A tool is starred, and that is kept with the application too** (`devnotes.favouriteTools`):
ids in the order they were starred, read like any input — an id
the catalogue no longer has is dropped by whoever lists them, never
written out of the file for it. The same exception to « the tools keep nothing on disk » that
the recents and the zones are: an id, never what a tool holds.

- **The star is a toggle** in the frame's header, and on each row of the home: shown on the row's
  hover and on its own focus, always once on — full, in amber, so that on is not said by a colour
  alone. It is a control of its own laid over the row's end, as a note's card is two layers.
- **« Favoris » is a section of the home above « Récents »**, the same chips, and an entry of
  the rail above « Tous les outils » with its count; both are absent while there is none.
- **The entry narrows the home as a category does** (`Filter`: a category, or the favourites):
  the starred tools in their own panels. Unstarring the last one widens the home again. A search
  still answers over the whole catalogue, in its order — a favourite does not outrank a better
  match. Ctrl+Shift+T opens the home on its search from any area.

**"Enregistrer comme note" belongs to the frame**: one dialog for every tool and for an HTTP
response (`http/save_as_note.rs`). It asks for a title (the tool proposes one), a space and a
folder (those open in the notes by default) and tags; the kind and the language are the tool's
own. It takes the result as it stood on the click, and creates the note like any other, with the
source its caller names — "Outils / <tool>", "HTTP / <request>".

**An input can be filled from a note** (`ToolEntry::from_note`, in the catalogue): the tool names
its inputs a note may fill and which notes may — kinds, and for a snippet its languages
(`NoteInput`). The tool places `note_import` beside such an input: an input declared nowhere has
no button, so a key, a password, a token or a card number never takes a note.

- **The picker asks Rust** for the kinds and languages declared (`query_notes`, every space) and
  says what it lists (« Snippets JSON, YAML, TOML ou XML »). The note chosen is read whole by id,
  and a todo list gives the Markdown copying it gives.
- **A copy, taken once**: the tool's input is set as typing would set it, and nothing ties the
  tool to the note afterwards — editing or deleting the note leaves the tool as it was. The
  converter reads a snippet in its own format; the diffs show the note's title over the side.

**In Rust, a tool is a module of `engine/src/tools/`** (`text`, `url_parts`, …): pure functions
and their types, tested in place, called from `ui/src/api/tools.rs` on the `compute` queue — no
lock, and never on the window's thread.

**A tool reading a file takes its path** (`tools/files.rs`): Rust reads the bytes where they
lie. What a tool shows of a file is refused past 10 MB
(`MAX_SENT_BYTES`), and a missing or unreadable file is part of the answer (`FileProblem`),
not an `AppError`. Bytes that are no text — a Base64 decoding — are written to a file the user
chooses, never to a note.

⚠️ **The HMAC key never outlives the tool**: `Tool::left` zeroes it when the tool leaves the
screen, and Rust zeroes its copy once the digests are computed. The switch alone is remembered. A file is hashed a block at a time, so its size has no limit, and a pasted
signature is compared with every algorithm in both encodings, whichever are shown. With nothing
to hash it is still read, by its length alone (`DigestShape`): 64 hex characters are SHA-256 or
SHA3-256, and an HMAC has the shape of the hash it uses.

**Randomness is the system's** (`getrandom`), never a seeded generator: a character is drawn by
rejection, so none comes up more often than another, and a system that gives no randomness is
an `AppError` rather than a weaker fallback. Generated passwords are the answer of a
`Live` and die with the tool. They may be kept as a note — the choice made for v0.9.0 —
but the tool's `ToolResult.warning` makes the dialog say why they had better not be, and its
button read "Enregistrer quand même".

**A tool whose answer is one line is merged into a neighbour or enriched** (#564): the slug is a row
of the case converter, answered in the same call, and the URL codec and parser are one tool.

**A case is written from words** (`tools/text.rs`): split at separators, at a capital after a
lower case or a digit, at the end of an acronym. The code cases strip accents when asked (`été` →
`ete`, `ß` stays a letter: transliterating is the slug's), the text cases keep them, and keep the
apostrophe binding an elided word to the next (`l'été`, `don't`). A French title leaves its small
words in lower case but the first, and capitalises after an elision (`de l'Été`).

**A text is counted as a reader counts it and as a program does** (`tools/stats.rs`,
`unicode-segmentation`): characters as grapheme clusters (an accent written apart, a flag, a skin
tone are one), code points, UTF-16 units (JavaScript's `length`), UTF-8 bytes, words by UAX #29.
The frequencies are of those same characters, the invisible ones named rather than drawn blank.

**Identifiers are drawn the same way** (`tools/identifiers.rs`): UUID v4 and v7, ULID, NanoID,
CUID2, `ObjectId` and KSUID, each a few lines held to its published vectors rather than a crate
each. A ULID batch drawn within one millisecond counts up, as its spec asks, so it sorts as drawn.
A pasted identifier is recognised by its shape and gives back the instant it carries and the part
of it that was drawn, with its bits; NanoID and CUID2 carry none, and are only named as possible.
The page dims a UUID's hyphens and picks out its version digit by position alone: the 8-4-4-4-12
layout is fixed, so this is presentation, not a rule.

**Bytes are written in six bases at once** (`tools/bases.rs`): Base64 padded, Base64 URL not
(the JWT convention), Base32 by hand to RFC 4648, hexadecimal, binary and decimal. A pasted text
is read by its shape, narrowest alphabet first — binary, hexadecimal (each group whole bytes, so
`67 97 102` is decimal), decimal, Base32 in capitals, Base64 URL by a `-` or a `_`, Base64 — and
the other readings its shape allows are named, any of them forced on request. A file keeps the
two Base64 alone.

**A decoding that is a picture is shown** (`tools/image.rs`, read by `bases::decode`): PNG,
JPEG, GIF, WebP and SVG are known by their first bytes and sized by their header, and the answer
carries the picture. ⚠️ An SVG is drawn as a picture, nothing in it runs. Past 2 MB
(`PREVIEW_LIMIT`) the picture is still named and sized, and the page says it is not drawn rather
than drawing nothing.
« Enregistrer comme fichier » proposes the extension of what was recognised. A
`data:image/png;base64,…` URI pasted whole is read by its header — its payload is Base64
whatever reading was asked — and a refusal inside it still counts characters from the text as
given.

**A QR code is Rust's, the window draws its pixels** (`tools/qr.rs`, the `qrcode` crate): the
form becomes a payload there (Wi-Fi in the ZXing format, `mailto:`, a vCard 3.0 folded at 75
octets), always in byte mode, so the capacity reads in the bytes typed. `qr::rgba` gives the
preview's texture, drawn `NEAREST` so that a module stays a square; the SVG and PNG files are
written from the same modules, so a download is the preview. ⚠️ The plate is white and the modules
black in both themes: an inverted code is not read by every scanner. The Wi-Fi password dies with
the tool (`Tool::left`), and a note keeping it is warned against, as a password is.

**A CIDR block is computed on a `u128`** (`tools/cidr.rs`, `ipnet` for the reading): an IPv4
address sits in its low 32 bits, so one set of arithmetic serves both families. A block is read
from `a/prefix`, `a mask` (a mask with holes refused) or a bare address, its host bits cleared and
said; a forced family reads IPv4 as its IPv4-mapped IPv6 block and back. What the block is comes
from the IANA special-purpose ranges, the most specific holding it, or « mixed » when it is wider
than one. ⚠️ Counts cross as decimal digits: an IPv6 one passes 2⁵³, and `::/0` holds 2¹²⁸, one
more than a `u128` — the page groups them with `BigInt`. A split offers the next three prefixes and
lists the first 256 subnets. Beside the block, in the same answer (`cidr/`): the address as one
integer, in full and under `in-addr.arpa` / `ip6.arpa` (past a `/24`, RFC 2317's classless zone);
the masks of the family, a choice applying its prefix to the address _as typed_, so going back finds
the same block; an address plan, needs placed the largest first so that each subnet starts on its
own boundary with nothing lost between two, what is left given as the fewest blocks; and a list —
blocks, addresses, `a - b` ranges — merged per family into the fewest blocks covering exactly the
same addresses, with the one block holding them all and what it holds beyond them.

**A colour is Rust's to read** (`tools/colour.rs`): the four notations, `OKLab` and `OKLCH`,
the gamut, and the WCAG ratio — with the `0.03928` of `scripts/palette.test.mjs`, so the tool
and the palette's own check agree. The page paints the swatch Rust hands it. An `OKLCH` colour
sRGB cannot show gives up chroma, at the same lightness and hue, until it can, and says so. A
contrast that falls short is offered a fix: the nearest text colour reaching the next level for
body text, its OKLCH lightness alone moved toward black or white — whichever moves it less —
checked after rounding to the bytes its HEX writes, or said to be out of reach.

**A conversion goes through one value** (`tools/convert.rs`): each format is read into a
`serde_json::Value` and written out of it, so any format reaches any other. ⚠️ `serde_json`
has `preserve_order` on: without it a `Map` sorts its keys, and a converted document would
come back in alphabetical order. YAML is `yaml-rust2`, maintained and pure Rust — `serde_yaml`
is archived; it expands aliases but not YAML 1.1 merge keys, so `<<` is applied in
`convert::merged` (the own keys win), for the conversion and the Diff alike — and XML is read
and written by hand around `quick-xml`, to one convention the tool states beside its result
(`@name`, `#text`, a repeated element as a list). What a format cannot hold — a TOML `null` in a list, a list at a TOML root, two XML roots, a name XML
refuses — is an answer carrying its `JSONPath`, never a guess. A key holding `null` is the one
exception: TOML leaves it out and the answer names it, since dropping it moves nothing else. The
two sides never hold the same format.

**A generation is drawn from a seed** (`tools/generate.rs`, a `SplitMix64` — never for a
secret): the same seed and source give the same documents, and a generation without one draws a
seed and says which, so it can be kept. From a JSON Schema, the keywords it draws from are one
list (`UNDERSTOOD`); any other is listed back with its path, so a document that ignores a
`pattern` is never passed off as one that honours it. From an example — « Modèle », on screen —
each value is redrawn in its kind — a UUID, an email, an instant, a URL, words — at its
magnitude.

- ⚠️ **An example read as a schema is said to be one, and draws nothing** (`AnExample`,
  `schema::reads_as_a_schema`). Its keys were taken for keywords nobody knows, and a schema
  with no known keyword allows anything: three strings of lorem ipsum, and a warning about
  `email` and `createdAt`. An object reads as a schema when one of its keys is a keyword
  **holding what that keyword holds** — `"type": "string"`, not `"type": "user"`; `properties`
  over schemas, `required` over names — or when it holds nothing but the vocabulary
  (`UNDERSTOOD` and `NOT_DRAWN`); `{}` is the schema that allows anything. The page offers to
  read the text as a model, the same text under the other switch.
- **Each mode says what it expects** in a line under the switch, and « Exemple » fills the
  sample of the mode on screen: a schema under « Schéma », a document under « Modèle ». The
  mode is called « Modèle » because the button that loads a sample is « Exemple ».
- **The seed has one place, its field**: the one just drawn is said beside it (« · 3634897658
  utilisée ») with a pin, a toggle, that writes it there; pinned, « Régénérer » stays offered
  and a line says it gives the same documents. « Régénérer » is the one name of that action in
  the four tools that draw (JSON, Lorem ipsum, the passwords, the identifiers). The JSON
  generator's seed is any text, handed to Rust as typed: a number up to `u32::MAX` is itself,
  any other text its FNV-1a hash (`generate::fnv1a`, the identity tool's too).

**A cron expression's runs are listed between two moments, and counted** (`tools/cron.rs`,
`croner`): « À partir de » and « jusqu'à », read in the zone chosen like the date that is
checked. A start alone lists the ten from there; both ends answer `CronWindow::Counted` — the
total, and every run up to fifty or the first and the last five past it — or why not (an end that does not read or
that a change of clocks skipped, an end before its start, more than ten years).

- ⚠️ **The count is not the length of a list**, and not a walk either: a year at every minute
  is half a million runs. It goes **by the day** (`count`): a day that lies whole in the window
  and that no change of clocks cuts holds the same number of runs whenever it holds one — the
  time fields know nothing of the date (`runs_a_day`) — so the search jumps from one matching
  day to the next. Only the two ends and a day the clocks change on are walked run by run,
  where `croner` alone knows what a skipped or a repeated hour does. A test holds it to the
  walk, expression by expression, over both changes of clocks.
- **The shortcuts are typed for the user** (« aujourd'hui », « ce week-end », « vendredi
  après-midi »): plain arithmetic on the date Rust says it is in the zone (`Read::now`), which
  fills the two fields; no zone is computed in the page.
- **A date that does not match says the nearest run on either side** (`CronCheck::Checked`'s
  `before` and `after`): a window of one minute is that question, and « no » leaves one asking
  when, then.

**The Diff compares texts, or values** (`tools/text_diff.rs`, `tools/diff.rs`). Its text mode
pairs lines on what they are compared as — the options strip what they ignore from that key alone,
so every line is drawn as typed — and a modified line is diffed again by words or characters to
mark what changed inside it. Both modes share their two texts; when both parse as JSON the text
mode offers the structured one rather than switching to it.

**The structured mode compares values** (`tools/diff.rs`): objects key by key, lists by a longest
common sequence of their elements — one element inserted at the top is one change, not a change
of every element below it. Each change carries its `JSONPath`, the patch is RFC 6902 from A to
B (checked in the tests by applying it), and the two documents come back as aligned rows,
pretty-printed with B's keys in A's order when order is ignored, so the same keys meet on the
same row. The unified view is the same rows read one after the other, on the front. Each side
is read in its own format — by its shape (`convert::detect`) unless one is forced — through the
converter's readers, so a YAML and its JSON twin compare equal and the rows show both as JSON;
against XML, which has no types, `5432` and `"5432"` are the same value.

**An instant is read from whatever was typed** (`tools/dates.rs`): a number by its magnitude
(seconds below 10¹¹, then milliseconds, microseconds, nanoseconds — each unit read from 1973
on), unless a unit is forced; a text by its shape. ISO 8601, week and ordinal dates included, is
parsed by hand so that a refusal says at which character it stops; RFC 2822 is chrono's. A date
written without an offset is read in the machine's zone (`chrono::Local`, handed in as a
`TimeZone` so the tests fix one): a local time the clocks skipped is said, one they went through
twice is read as the earlier. ⚠️ chrono panics on a local time past its range, which an offset
can push its edges into — `within_range` refuses it first. How long ago or how far off is the
front's (`spanRef`), so it ages with the clock.

**A gap between two dates is counted twice** (`tools/durations.rs`), each read by `dates::parse`
in the machine's IANA zone: by the calendar — whole months first, a day past a month's end
landing on its last (31 January plus a month is 28 February), then the wall clock — and by the
clock, in real seconds. The two part when the zone's offset differs at either end; the answer
then names the last change, found a day at a time back from the later date, then to the second.
An ISO 8601 duration is parsed by hand, so a refusal is located; « 1h30 » or « 90 min » are read
too and written back in ISO. Sixty seconds are carried into a minute and sixty minutes into an
hour (« 90 min » is `PT1H30M`), never hours into a day, which the clocks can make 23 or 25 hours
long. A month or a year has no length in seconds: such a duration has no
total. The words that spell either aloud are the front's, from typed parts.

**A zone is the IANA database's**, compiled into the binary (`tools/zones.rs`, `chrono-tz`):
nothing is read from the system but the name of its own zone (`iana-time-zone`), so Windows and
Linux answer alike. A time is read by `dates::parse` and placed in the zone it was typed in: one
the clocks skipped says between which offsets, one they went through twice gives both readings
and places the one chosen. The machine's zone and the one typed in are always listed, whatever
the list holds. An abbreviation the database writes as an offset (`+0545`) is no name. ⚠️ The
list is the one thing a tool keeps on disk (`timeZones`, an application preference): a list of
zones is a preference, not something typed. It is read back name by name, and a zone Rust says it
does not know leaves it. An abbreviation several zones use lists them all rather than guessing.

**A cron expression is read twice** (`tools/cron.rs`): by hand, field by field, so that a
refusal names its field and its token and the page can light the field under the caret; then by
`croner`, which counts the next runs in a zone and checks a date. Rust answers what each field
holds (`Piece`), never a sentence: `catalogue/cron/sentence.rs` builds it from translation keys — times
written as times when the minute and the hour are plain values, one clause per field otherwise.
When both day fields are set, either one matching is enough, as in cron, and the tool says so.
`@midnight` is expanded here, since `croner` does not know it.

**A number is read exactly** (`tools/numbers.rs`, `rust_decimal`, never a float): a point or a
comma before the decimals whatever the language — the last mark when both appear, a repeated one
grouping thousands — spaces or underscores between thousands, an exponent. **A data size is
counted in bits** (`tools/sizes.rs`), every unit divided out of that one figure, so `1 GB` is
`1000000000` bytes and never nearly: each value comes back exact and rounded to the decimals
asked. The page writes the digits in its language (`formatDecimal`) and copies the exact value
(`app-result-row`'s `copied`); a value its rounding would write as 0 is written as a power of
ten instead (`formatScientific`). An all-lowercase `gb` is read as bytes, `Gb` as bits. A
transfer is the same bits over a rate (`tools/transfer.rs`), slowed by an efficiency held
between 50 and 100 %, answered to the second as typed parts and in days past a year; the common
connections it is also given for are Rust constants, their names translation keys. The
percentages are lines of a Calcul note now (`notes::calc`), not a tool.

**A Unix mode has three ways in** (`tools/permissions.rs`): the octal digits, the letters `ls -l`
prints (its file-type letter read and named, `s`/`S` and `t`/`T` telling a special bit with and
without the execute one), and the grid of boxes. A field shows what was typed in it, or else
Rust's writing of the mode; a box flips one bit and writes the mode back as octal, which Rust
reads again — the page keeps no mode of its own. A mode that is probably a mistake — the others
richer than the group, anyone writing without the sticky bit, a setuid with no execute to act on —
is named by Rust as a typed warning and phrased by the page.

**Check digits are Rust's** (`tools/checks.rs`): Luhn in a few lines, a card's network named from
its prefix and length as a hint, and an IBAN's mod 97 with its country's BBAN format checked by
`iban_validate`. That crate keeps its formats to itself, so the length each country expects is
a table summed from its registry, held to it by a test. A French or Monégasque IBAN is read in its
parts — bank, branch, account — and its RIB key checked apart from the IBAN's own. ⚠️ A card
number or an IBAN is a secret: it dies with the tool, which has nothing to save as a note.

**A JWT is taken apart in Rust** (`tools/jwt.rs`), without a JWT crate — `jsonwebtoken` brings
`ring`: its header and payload decoded, `exp`, `nbf`, `iat` and `auth_time` read against now,
and its signature verified for HS256, HS384 and HS512 alone, in constant time
(`Mac::verify_slice`); the other families are named and left unverified, `alg: none` is flagged.
⚠️ The token and the secret die with the tool, and are zeroed in Rust once the answer is made; a note
keeps the decoded header and payload as one JSON document, after a warning, never the token.

**The diff's « Données » tab compares documents, and says when a text is none**
(`tools/diff.rs`). ⚠️ Nearly any text is valid YAML — one plain scalar — so YAML accepted what
the other formats refused: an nginx file was announced « lu comme YAML » and compared as one
string changed into another. A side **read by its shape** that comes out as one value and no
object nor list is answered `NotStructured`, with the way back to the text tab, whose two
texts are the same two (`diff.a`, `diff.b`); a format **chosen by hand** is taken at its word.
The detection answers the narrowest format that fits (`convert::detect`): every JSON document
is YAML too, and one that parses as JSON is said to be JSON. « Exemple » belongs to the tab on
screen and fills both sides, each read by its shape again.

**A reference is a table to search, and its words are a file of its own**
(`crates/i18n/translations/references/<id>.{fr,en}.json`, read as `tools.<id>.words.…`), the
facts beside its `catalogue/<id>.rs`: nothing is computed and nothing is kept as a note. `Reference` holds
the query and builds the rows once a language; `ReferenceTable` (`tools/ui/`) is the rest: the
search, folded like the catalogue's, the groups, the count, each row's key to copy. A row is
searched by its group's heading too (« redirection » finds every 3xx). Each group is a card, and
the cards flow into as many columns as the width holds, each never narrower than the reference's
`card_width`.

⚠️ A reference's words are read with `i18n::as_written`, never `translate`: the Mustache sheet speaks
of `{{ }}`, which an interpolation would replace with nothing.

**A fictitious identity is drawn from one list of names and a profile a country** — decided by
a spike before any list was written, because the obvious way was refused: a few thousand names
a country, hard-coded, is a megabyte of test data in the binary.

- ⚠️ **One list of names, with no origin and no country attached to any.** The given names of
  women, those of men and the surnames are a list each, in one file, in alphabetical order:
  every country draws from it, and any name may come out anywhere. The spike had first sorted
  them into « pools » an origin, a country drawing from a weighted mix of pools, with tests
  holding each origin to its share. **That was withdrawn**: sorting people's names by where
  they come from, or by the country they live in, is not something this tool does. Nothing
  says it of a name any more — not the data, not a file's name, not the order of a file, not
  a test. **A country is a profile** of what is its own: about twenty-five places (postcode,
  city, region), thirty street names, and its formats — postcode, phone, the order of an
  address, its account number and its identifiers. One more country costs a profile and its
  places, not a list of names.
- **The budget is 100 KB for every list together**, held by a test that sums the files: about
  2 500 names at seven bytes a name, 18 KB, and thirteen countries of 25 places and 30
  streets, 18 KB — 36 KB in all, so the 150 KB first put forward was four times what is
  needed and 100 KB leaves room for the countries that follow.
- **What was ruled out, and on what.** One pack a country (150 given names a sex, 150 surnames,
  40 places): about 5 KB a country, the same names written again under every country — and
  names sorted by country, which is not done. Made-up names (syllables, Markov chains) cost
  nothing and look like nobody: kept for nothing. The `fake` crate: about ten locales, none
  of the identifiers this tool exists for, and its own generator beside the seeded `Draw` the
  tools already have. ⚠️ Its cost in the binary was **not** measured: that needs a dependency
  added, which is not done unasked.
- **Plain text, read once.** A list is a text file — its bytes and nothing more — split when
  read. The same names as a Rust table of `&str` cost sixteen bytes a name on top of the
  text, half as much again. The spike took them into the binary with `include_str!`; they
  are **files shipped beside the application** since, read where they are (below).
- ⚠️ **Where the lists come from.** Written by hand, from what is commonly known of the most
  frequent names and of the larger towns of each country: no dataset and no library was
  copied. The script that would cut the open data of the statistics offices (INSEE, ONS,
  Destatis, the US Census) to its most frequent names is **not written**: it downloads files,
  which is asked for first. Until then a name's frequency is a judgement, not a figure.
- **Latin script only**, said plainly: a name from a language written otherwise is written as
  it is romanised. Names in their own script wait for a romanisation beside them — the second
  one feeding the e-mail address.
- **Valid means computed, and derived from the person where the number encodes them**: an
  identifier is never drawn beside the identity it belongs to. The IBAN's mod 97 everywhere,
  and the national key inside it where there is one (France's RIB key, Belgium, Spain, Italy,
  Portugal). France: SIREN and SIRET (Luhn), the VAT key from the SIREN, the NIR with its
  key — sex, year, month and department taken from the person. Belgium: national and company
  numbers (mod 97). Germany: Steuer-ID and USt-IdNr (ISO 7064). Spain: DNI, NIE, NIF (the
  letter of the remainder). Italy: codice fiscale — from the name, the birth and the place —
  and partita IVA. The Netherlands: BSN (the « elfproef »). Portugal: NIF (mod 11).
  Switzerland: AHV (EAN-13). Poland: PESEL, the date and the sex in it. Sweden:
  personnummer (Luhn). The United Kingdom: NINO and VAT. Canada: SIN (Luhn). ⚠️ A number
  that passes its key may belong to someone: no range is reserved for fiction but for a few
  phone numbers and an e-mail domain, and the tool says so.
- **First version: France**, complete. **Then**: Belgium, Germany, Spain, Italy, Portugal, the
  Netherlands, Switzerland, the United Kingdom, Poland, Sweden, the United States and Canada.
  All thirteen are in the tool, their list written in its note; the budget still holds
  more than half of itself for the ones that follow.

**The identity tool is that design, for thirteen countries** (`tools/identity.rs`;
`ui/src/tools/catalogue/identity.rs`). A pure function of the options and a seed.
Four files under `tools/identity/`, each one thing:

| File         | What it holds                                                                                               |
| ------------ | ----------------------------------------------------------------------------------------------------------- |
| `data.rs`    | The lists — one file of names, a file of places and streets a country — compiled in and held whole by tests |
| `profile.rs` | A country in a few lines: the order of an address, the shape of a phone number, a firm — nothing of a name  |
| `numbers.rs` | The keys, a function each, each held to an example its country publishes                                    |
| `papers.rs`  | The numbers of a person, a firm and an account, a country at a time, built on `numbers.rs`                  |

The lists weigh **36 KB** for the thirteen countries, held under `BUDGET` by a test that
sums the files.

⚠️ **The lists are compiled into the application** (`include_str!` in `data.rs`), decided by the
owner after the standalone executable of 1.0.0 answered « Liste introuvable »: it is one file,
with no folder beside it. For a while they were files beside the executable, so that a name could
be corrected without a build; that is given up.

- **The files are the source**: `crates/engine/resources/identity/` (`names.txt`,
  `places/*.txt`), one `include_str!` each; nothing is installed beside the binary and nothing
  is read from a folder at run time.
- **Read once, kept for the session** (`data::library`, a `LazyLock`): the texts are parsed at
  the first card, every name drawn afterwards pointing into them.
- ⚠️ **A list is held whole by a test, not checked at run time**: the names have a list of each
  kind, a country has places — every part of each — and streets under each place's own tag
  (`every_list_compiled_in_is_whole`). A build that passed its tests cannot meet a list that
  is not whole, so the tool has no « unreadable » answer. Windows line endings, which a checkout
  may leave, are read through.
- **What is compiled in is the whole folder**: a test holds the folder to one file of names and
  a file a country, and nothing else.
- **Not done**: lists of the user's own beside the shipped ones.

- **The seed is text** — « devnotes » is one — hashed to the number the tools' `Draw` takes;
  none given, one is drawn and said, and typing it back gives that person again. ⚠️ Only the
  **year** of today is read: the ages are the ones reached during it, so the same seed gives
  the same person all year rather than a birth date that moves with the day.
- ⚠️ **Every draw is made in one order whatever the options**: a sex that is imposed still
  costs its draw, the given names are three draws however many are kept. Changing an option
  changes what it names and nothing else of the person.
- **A place says what its country needs of it** (`Place`): a code — the INSEE code of a
  French commune, the land-registry code an Italian codice fiscale ends on, a state's two
  letters —, a postcode that may leave characters to draw (`#` a digit, `@` a letter, from
  the letters the United Kingdom, the Netherlands and Canada all allow), the prefix of its
  phone numbers, and a tag where a country speaks several languages: Brussels takes French
  streets and « SRL », Antwerp Dutch ones and « BV ». **An address is written in the
  country's order** (`Address::formatted`): « Hauptstraße 12, 10115 Berlin », « 12 High
  Street, Manchester M1 4BT », « 12 Main Street, Chicago, IL 60601 ».
- ⚠️ **A surname in `-ski`, `-cki` or `-dzki` follows the person** (`data::borne`): a
  woman's ends in `-a`. The grammar of the name, read off its ending and nothing else — it
  sorts no one. **The same seed gives the same names whatever the country** — a test holds
  it: the names are drawn before anything a country has of its own.
- **One implementation generates and verifies**: the IBAN's two digits and the Luhn digit are
  `tools/checks.rs`'s own functions, and the test asks the checks tool whether each IBAN is
  valid — its length for the country and, in France, the RIB key — in every country that has
  one. The national key inside the account is computed where there is one: France, Belgium,
  Spain, Italy's CIN, Portugal, the Dutch « elfproef », the digit of a Polish branch.
- **A number that encodes its bearer is read off them** (`papers::Bearer`), never drawn
  beside them: France's social security number (sex, year, month, commune, Corsica's `2A`
  counted as 19 for the key), Belgium's national number (birth, and a serial odd for a man —
  read behind a `2` for a birth from 2000 on), the codice fiscale (the names, the birth, a
  woman's day forty higher, the commune), the PESEL (the century in the month), the
  personnummer (a `+` for a hyphen from a hundred years on). The others are a drawn body and
  its key: Steuer-ID and USt-IdNr (ISO 7064), DNI and a company's NIF, partita IVA, the
  Portuguese NIF and NIPC, BSN, AHV (EAN-13) and UID, the British VAT number, NIP and REGON,
  organisationsnummer, the Canadian SIN.
- ⚠️ **What has no key is said, not dressed up** (`papers::UNKEYED`,
  `IdentityAnswer::unkeyed`): a National Insurance number, a company number, a KvK-nummer, a
  sort code and an account number are formats, and each the card shows carries « sans clé »
  on its row, its title saying why. A country whose firms have no number with a key — the United States, Canada —
  answers none, and the block says so rather than show a field made up.
- **Harmless where a range is kept for it**: `example.com`, `.org`, `.net` everywhere; a
  phone number in the block the regulator keeps for fiction in **France** (ARCEP's blocks, one
  a zone, written with each place), the **United Kingdom** (Ofcom's, a block a large town and
  `01632 960` for the others, `07700 900` for a mobile), the **United States** and **Canada**
  (`555-01xx` in the place's area code); the ten social security numbers the United States
  keeps for advertisements (`987-65-4320` to `4329`), and a Canadian number starting with a
  `0`, which Canada gives nobody. ⚠️ Elsewhere a phone number of the right shape may ring at
  someone's (`Profile::fiction_phones`): the phone and the mobile carry « peut sonner » on their
  rows. No range exists for an IBAN or a tax number: one that passes its key may be someone's.
- **Said where it changes something, not in a note under the card**: the tool is for
  developers, and a band of warnings — the data is for tests, what « valide » means, the
  countries, the JSON's fields — said what the card, the country menu and the JSON already
  say. Two facts change what is done with a value, and they are marks on its row.
- ⚠️ **Written from memory, not from a register**: the towns' codes — INSEE, the Italian land
  registry —, the area codes and the banks' codes were not checked against their official
  tables, which would mean fetching them. A wrong one leaves a number that still passes its
  key, and names another town.
- ⚠️ **The card evokes one and imitates none**: a monogram where a photo would be, no emblem,
  no flag bar, no machine-readable zone, and nothing printed across it. A number that
  is the person's own is on the card, **under the name its country gives it** — « Codice
  fiscale », « BSN », « Sort code » are names, written the same in both languages; the rest
  is three blocks — contact, bank, company — each value copied with a click.
- **Out**: « Copier en JSON » and the note take the JSON Rust wrote (`IdentityAnswer::json`,
  the field names of `Identity`, which an export shares); a batch of one to a hundred people
  is a file, JSON or CSV, written by Rust where the file dialog says and starting from the
  person on screen. **Several countries take their turn in one file** (`PeopleBatch`), the
  card's own first; a CSV holds the numbers of a person in one column, `kind:value` and a bar
  between, since they differ from a country to the next. A CSV opens on a UTF-8 BOM, or a spreadsheet reads
  `Şimşek` in its own code page, and is separated by what the export chose (`CsvSeparator`:
  `;` for a French spreadsheet), kept as the application's `csvSeparator`.

**Adding a tool**, the whole of it:

1. `crates/engine/src/tools/<module>.rs`: the function, its request and answer types, its tests.
2. `ui/src/api/tools.rs`: one function through `backend.compute`.
3. `ui/src/tools/catalogue/<id>.rs`: a struct implementing `Tool`, its `make()`; `catalogue.rs`: an
   entry and a `mod`. A reference is `Reference::of(table)` and a line of `REFERENCES`.
4. `tools.<id>.*` in both locales, its kittest over a real core, a row in journey 8's table, and its
   state in `app::captures` by itself: `the_tools` walks the catalogue.

What every tool draws alike is the kit, `tools/ui/`: `columns`, `line`, `section_head`, `text_area`,
`card`, `ResultRow`, `OutputRow`, `CopyValue`, `notice`, `code_output`. ⚠️ A row of a results card
gives its value two thirds of the card beside its name, which a long one turned into a strip
running down the page: past `LONG_RESULT` characters a value takes the card's width **under** its
name, held to eight lines it scrolls in, and its icon stays at its top. A results card
(`result_rows`) puts its rows two abreast once it holds two of `ROW_MIN`.

The home's panels are stacks in columns: as many as `column_count` fits at 260 px, the panels cut
into consecutive stacks by `stack_in_columns`, the tallest as short as it can be: one tall panel
(the references) would leave the last columns of a large screen empty otherwise. A panel's height
is counted in rows, near enough to share the columns out.

⚠️ **The line breaks tool never reads its text through a field**: a paste keeps its CRLF and CR
only from the native clipboard, so Coller reads it there, and the text is drawn with its endings.

## Exploring a JSON snippet

A snippet whose language Rust has a reader for — JSON, YAML, TOML, XML (not HTML) — has a band of its own: **Code /
Graphe / Arbre**, « Côte à côte », and « YAML valide » or where the draft stops parsing. The model is Rust's —
see [The JSON visualiser's model](#the-json-visualisers-model); the interface draws it. Which
languages have a reader is one table, `json::read::explorable_format`; the explorer takes the
format for its messages, and nothing else in it is per format.

- **The explorer reads no global state** (`ui::widgets::json_explorer`: the explorer, its graph and
  its tree), so an HTTP response can show one too. Its state is the caller's `Explorer`, kept by
  the **editor** (`overlays/editor/json_view.rs`) — two documents may be explored at once — and
  the answer is `ExploredState`'s, a `QueryCell` on `compute` keyed on the opening: the view and
  the text it was made of, whose spans point into it rather than into the draft typed since.
- **The draft is explored as it is typed**, debounced (250 ms), so the band answers for what is
  on screen; a note just opened is explored at once, from its first level. The editor asks only
  when the query changed: an action is a repaint, and asking every frame never settles.
- **Côte à côte**: the code on the left, the visualiser on the right, the line between them
  `widgets::split_handle` (← → as its keyboard twin). The layout, the code hidden or not and the
  share are `json_view::Layout`, kept by the notes area for the application's session and written
  nowhere. Under 700 px of body it is not squeezed — the toggle is disabled and says so. The two
  select in step: a node chosen selects its span in the code without taking the keys and lights
  its lines (`EditorView::lit_lines`); the caret, moved by a key or a click, selects `entry_at`
  its offset — never a selection the explorer set. Narrower than 600 px, the selection panel goes
  under the graph with the path and its actions alone. A string is copied by its own text,
  unquoted (`JsonRow.text`, `JsonLine.text`); anything else as it is written.
- **What is open is read back from each answer.** The interface keeps no set of its own: it sends
  the paths of the nodes it was given, plus or minus the one clicked, and Rust decides what
  that opens, caps included. Opening a container opens one level. Stepping to a match sends
  it as `reveal`, and Rust opens what is above it — the interface never takes a path apart.
- **The graph draws in the layout's units**: a node's `x` and `width` in columns of the
  monospace font at 11.5 px, its `y` in lines of 24 px, times the zoom; the edges are cubic
  curves in the same units. Only the nodes on the ground are drawn and named: the e2e driver
  presses « Ajuster à l'écran » before counting them.
- ⚠️ **One gesture for both**: a press that starts on a node moves it, anywhere else it pans,
  and the wheel pans too; the zoom is three buttons. Every node, header and row takes its id from
  its path (`widgets::region`), or a drag would lose its node when the culling changes. The
  keyboard twin is a cursor and the ground the one tab stop: the arrows walk a node's rows, into a
  child and back up, Enter opens or closes, Alt with an arrow moves the node, and Escape goes
  up — at the root it lets go, and the editor closes. egui matches a key with extra Shift or Alt,
  so Shift and Alt with an arrow are read first.
- An entry's AccessKit node carries its path as its description and a container's state as
  `expanded`: what kittest and the e2e driver find it by, untouched by translation.
- "Voir dans le code" goes back to Code with the value **selected** — its span is in UTF-16
  units, turned into the rope's characters (`utf16_cu_to_char`) — and the code takes the keys.

## The JSON visualiser's model

`explore_json` takes a **text**, not a note id — an HTTP response is explored the same way —
with a search and an _opening_, and answers what to draw: `json/` decides it all, and the
front draws. It takes no lock, but runs on the blocking pool: a document of a few megabytes
is not the WebView's thread's to parse.

- **One model, a reader per format** (`json/read.rs`): a reader turns its text into the same
  tree of values with spans, and everything below — entries, opening, caps, layout, search — is
  the same for every format. A new format is a reader and a line in `StructureFormat`.
  `json/position.rs` turns a reader's bytes, or lines and columns of characters, into UTF-16
  offsets and an error's line and column. A reader's own refusals are words, which never cross:
  it answers `malformed` and where.
- **YAML** (`json/yaml.rs`, on `yaml-rust2`'s events): the first document of a stream, said
  with a notice; an alias read as what it names, placed where its anchor was written; a merge
  key `<<` kept as read; scalars typed by the core schema, quoted ones staying strings.
  ⚠️ The parser marks only where a node starts, and a block mapping after its first key: a
  collection ends on its last value (a comment after it stays out), a flow one on its bracket,
  and a scalar's end is read from the text by its style. ⚠️ Aliases are copies, so the values
  read are counted and a document of aliases to aliases stops (`tooLarge`).
- **TOML** (`json/toml.rs`, on the `toml` crate's spanned values): tables, arrays of tables,
  dotted keys and inline tables land where they were written — a `[table]` on its header, an
  implicit one on its key. ⚠️ The crate's map is sorted, so members are put back in the text's
  order by their key's span. Numbers and datetimes are shown as written (`8_080`, a `datetime`
  kind of its own).
- **XML** (`json/xml.rs`, on `quick-xml`), read the converter's way — `@name` for an
  attribute, `#text` for the text beside children, a repeated element as a list placed where it
  first appears, the document as an object of its one root; namespaces keep their prefix, and
  comments, processing instructions and the DOCTYPE are not values. **The converter and the
  diff read XML through this same reader** (`xml::to_value`): one convention, read once, so the
  visualiser shows what they read. A text-only element is placed on its text, an attribute on its
  value (its bytes are borrowed from the text being read).
- **Its own parser** (`json/parse.rs`), because `serde_json` forgets where a value sits and
  "Voir dans le code" needs it. Offsets are in **UTF-16 units**, the front's; an invalid
  document answers a reason, a one-based line and column, and the offset. ⚠️ The nesting is
  capped at 256: recursion bounded by the stack would let `[[[[…` take the process down.
- **Entries, flattened once** (`json/model.rs`): every value with its key, its JSONPath
  (`$.data.lines[0]`, `$['a key']` when the key is no identifier), a one-line display cut to
  40 characters, and whether the search hits it — folded by `view::fold`, like every search.
  The graph, the tree, the matches and the counts all read that list.
- **The opening is one set for both views**: `initial` (the whole document up to 64
  containers, its first level past that), `all`, or the paths the front holds open. A
  container opens only under an open parent.
- **« Tout replier » is a request too**: the paths opening with no path, the root being always
  open. A selection the folded view no longer draws falls back to the nearest entry that holds
  it, read from the previous view's own parents (`trailOf`), never by taking a path apart;
  opened again, it is where it was. Shift with → or ← does the same from the graph or the tree.
- ⚠️ **Nothing is sent the WebView cannot draw.** At most 2,000 nodes and 20,000 rows, filled
  breadth-first so a cap keeps the levels nearest the root; past it, `all` folds arrays and
  says so (`folded`), and the front proposes the tree. A node shows its first 200 rows and
  counts the rest; the tree stops at 5,000 lines.
- **Placed in Rust** (`json/layout.rs`), in grid units — a column is a character of the
  monospace font, a row one line of a node: one column per level, each as wide as its widest
  node, and a child level with the row that opens it whenever the nodes above leave room.
- **The matches cover the whole document**, open or not, in its order: stepping to one opens
  its ancestors.
- **A node can be moved; the layout stays Rust's.** An offset per node, in the layout's own
  units, kept by path in the `Explorer` — never in the note — so an edited document keeps
  the place of every node whose path survives, and opening another note starts afresh. A
  gesture that starts on a node moves it, anywhere else it pans; it commits on `pointerup`, and
  the pointer is captured only once the press has travelled 4 px, or the click would land on the
  ground. Alt with an arrow is its keyboard twin. « Réinitialiser la disposition » drops them all.
