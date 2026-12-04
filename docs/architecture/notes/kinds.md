# Kinds of note

The five kinds of note — snippet, Note, todo list, Calcul sheet and Dessin — and what each stores. [Home](../README.md)

## The five kinds of note

A note is a `snippet`, a `note`, a `checklist`, a `calc` — a sheet, below — or a `drawing`, and `notes::kind::NoteKind` is a closed
enum for the same reason `Language` is: the front receives a generated union, so an unhandled
variant stops compiling rather than surfacing at runtime.

**Only a snippet has a language** (`NoteKind::has_language`). A Note's body is prose and a
checklist has none: neither is read for one, a patch cannot give them one, and the language
rail — its facet and its filter — counts snippets alone, where a Note or a list would put
"Text" on it.

**A kind is a facet with a count.** `NotesQuery.kinds` narrows like a tag or a language — the
list view turns into one flat `results` section, the board dims — and the kind rail
(`kind-rail/`, first in the facets panel) says how many notes of each kind the space holds:
`NotesView.kind_counts`, built by `view::count_kinds` from one `GROUP BY`, every kind in
`NoteKind`'s declared order and zeros included. Counted over the space and not the filter,
for the reason `available_tags` is: counted over the selection, pressing one chip would zero
the others. "All" is no kind selected, and an empty kind is offered only while pressed.
**The list view is ordered in Rust** (`NotesQuery.order`, `view::order_notes`): by the last
edit (the default), the creation, the priority, the format (the kind, then the language) or
the title, either way. ⚠️ Titles are sealed, so SQL cannot order them: they are folded once
per query and compared in Rust. Ties fall on the last edit, then the id, whichever way the
list runs, so two refreshes never swap neighbours. The order is not a criterion — the board,
which spreads the criteria into its own query, keeps the places its cards were given — and
the card's age names the date it is sorted by: "modifiée il y a 4 h", or "créée…" when
sorted by creation (`NoteFooter::Created`, set after the sections by `dated_by_creation`).
The closed enums derive `Ord` in declared order, which is what ranks a priority and a kind.

**The list view gathers its cards four ways** (`NotesQuery.grouping`): by date, by priority,
by format, or all in one section. ⚠️ The dated sections split on **the date the list is
sorted by** — the creation date under the creation sort, the last edit otherwise — where they
used to split on the creation date while the list ran on the last edit, so the two could
disagree. Priority sections run from the most pressing down, and "none" is always there: it
holds the create card, and a new note lands in it. Format sections gather snippets by
language, then the Notes, then the lists (`SectionGroup`, declared in that order); the create
card rides the last one. Sections stay exhaustive, a pinned note heads its own group outside
the dated layout, and a search or a facet still makes one flat `results` list. Several
sections share a key (`format`), so each carries an `id` the canvas tracks it by, and a
`group` saying what it gathers, which the front names — a translation key, or a language's
own label.

**"Trier et regrouper" sits in the topbar** (`notes/header/sort-menu/`): its button names the
order the canvas is in — "Priorité ↓" — and its menu sets the key, the direction, the
grouping and "Épinglées en tête" together, so it stays open on a choice. A new key starts
the way it reads first (`naturalOrder`: the newest and the most pressing on top, words from
A to Z). The choice is the library's (`devnotes.notes.arrangement` in
`LibraryPreferencesService`), read when the notes page opens — the library's preferences are
open by then — and written on every change; `readArrangement` trusts the file no further
than it reads, a value it cannot name staying default. The button leaves the topbar while
the board shows, which orders nothing. ⚠️ At the size the application ships with and the
rail open, the topbar holds one row with a few pixels to spare (`06-search-and-filters`
measures it): below 1280 px the button is a glyph, the order in its tooltip.

**A priority is filtered the same way** (`NotesQuery.priorities`, `priority_counts`), both
counted by one helper, `view::counted`; its rail reads the levels from the most pressing
down, offers no chip for `none`, and stays away from a space where nothing has a priority.
The tags and the formats count their notes the same way (`tag_counts`, `language_counts`, a
`GROUP BY` each, `available_*` in their order), shown beside each chip.

A checklist has **no body**. Its items replace `content` — they are not an addition to it —
and they live in `note_items`, keyed `(note_id, position)`. That key is the whole design: an
item has no identity beyond where it sits, so every write replaces the entire list, exactly
the way `note_tags` does. Nothing addresses a single item, and nothing generates an id for
one. Reordering is therefore an ordinary write, not a shuffle of rows under a primary key
that forbids duplicates halfway through.

**The editor writes a list the way a text field would.** Enter cuts the item at the caret,
Backspace at the very start of one joins it to the item above, and several lines pasted into a
row become as many items — a list marker dropped, a `[x]` read as done — what stood around the
caret heading the first and ending the last. Each gesture is one write of the whole list.

Three behaviours would go quietly wrong without a thought for the kind, and each is handled
where its rule already lived:

- `notes::view::matches_search` scans the item texts as well. A checklist has no `content`,
  so it would otherwise be findable only by its title.
- `transfer::model::to_markdown` renders `- [x] …` lines instead of a fenced block. An empty
  ` ```txt ` block is not something anybody pastes into a ticket.
- Language detection is skipped. There is no body to read, and a format select over a note
  that shows no code is a control with nothing to do — which is why the editor hides it too.

Both fields carry `#[serde(default)]`. `transfer::Bundle` deserialises `Note` itself, so a
required key would have made every export file written before todo lists unreadable —
`FORMAT_VERSION` stays at 1 precisely because old files still read.

**A bundle from a newer version degrades, it does not fail.** `Note` carries two closed
enums, `language` and `kind`, so a file written once `Language` has grown a `rust` variant
used to fail serde outright and take the other 499 notes with it. `read_bundle` now walks
the raw JSON first and brings any value this build cannot name down to the default, counting
the notes it touched; `ImportReport.notes_degraded` reports them, and `merge` counts only
those actually inserted, so re-importing the same file says nothing a second time.

That settles an inconsistency the two read paths had by accident. The **database** read has
always degraded (`notes::store`, `TryFrom<NoteRow>`: `row.language.parse().unwrap_or_default()`);
the bundle read refused. A bundle is the same data through another door, so it degrades too.
Degrading also loses less than skipping the note would: the title, body, tags and deadline
all arrive, only the colouring is dropped. What stays strict is the **bridge** — a `language`
the front end cannot name is still a deserialisation failure there, which is what lets the
generated union be trusted.

⚠️ Consequences for `FORMAT_VERSION`: an added enum variant **does not** bump it. It is not a
format break, since the file still parses. It is bumped when a file written today would stop
being readable — and it is read off the raw JSON before the bundle is built, so a genuinely
future format answers with the designed message rather than with a serde error about a field.

Progress (`done`/`total`) is **not** on the wire. The items already travel with the note, and
a counter beside them would be the identity mapper this codebase refuses elsewhere; the card
and the editor each count in a `computed()`. That is the same line as relative-time
formatting: presenting data the front already holds is the front's job.

What _is_ on the wire is `DisplayNote.copy_text`: `Some(markdown)` for a checklist, `None` for
a snippet or a Note, whose `content` is already there. Counting an array is presentation; deciding that
a task list reads `- [x] …` is a rule, and it now has exactly one home —
`notes::checklist::to_markdown`, which sharing and exporting already used. The front end held
a second copy of that syntax, and one of the two was going to drift.

**A note changes kind in Rust alone** (`notes::convert`, `convert_note`), from the editor's
« Type » menu, at the head of the band holding the space and the folder — the title bar keeps
its room for the title. A snippet and a Note keep their text as it is (a snippet reads it for a
language); a todo list gives its items to a Note as a task list and to a snippet as lines; a
text becomes one item
per line that is not blank, its list markers dropped and its `[x]` read as done. One
transaction; the body it replaces goes into the history like any edit's, so converting into a
todo list keeps the text it was made from. The command answers the body the note had
(`NoteBody`), which the undo writes back through `update_note`. `NotesStore.convertNote` first
writes what the editor still holds, awaited — a conversion landing under a write of the old body
would lose it — then bumps the editor session so its drafts re-seed. Code pasted into an empty
Note makes it a snippet with that same undo, back to the Note with the pasted text.

## A Calcul note: one result a line

A `calc` note is a sheet: its body is text, as a snippet's is — sealed, searched, its last 20
revisions kept, exported in a bare fence — with no language. Each line is computed as it is
typed, and **the results are never stored**: they are computed when the sheet is read.

**Rust computes, the interface writes** (`notes::calc`; the footer's sum and mean are `calc::summary`,
exact, and come back as values like any other). `evaluate_calc(sheet, today)` answers the
whole sheet — one `CalcRow` a line, with its spans for the colours and, after `en` or `à`, the
kind being converted — and `query_notes` gives a card its last four lines that gave something
(`DisplayNote.calc`, read from the whole body before it is cut). Values cross as exact decimals
in text, units as `UnitId`s, errors as codes: `ui::notes::calc` writes them
in the language on screen — its decimal mark, `Go` or `GB`, `j` or `d`, the date — and says `≈`
when the display rounds. `today` is the local day of the window (`CalcSheets.today`); the board,
which knows no time zone, gives its cards the UTC day.

**The grammar** is a recursive descent over a lexer counting UTF-16 units, as the editor does
(`calc/lexer.rs`, `calc/eval.rs`):

- **Numbers** take a comma or a point before the decimals, and thousands grouped by a space —
  a plain, no-break or narrow one, so `1 578,13 €` as the front writes it reads back; a group is
  three digits after at most three. Arithmetic is `rust_decimal`, exact — a factor such as `€/h`
  is kept as a fraction, multiplied before it is divided, or `0,045 €/h` would read back as
  `0,04499…`. A scale after a number multiplies it: `k`, `M`, `Md`/`bn`, `T`/`tn` in their case
  (`m` stays a metre), `mille`/`thousand`, `million`, `milliard`/`billion`, `trillion` in any —
  `billion` is 10⁹ for everyone, the French one is `mille milliards`.
- **Operators** are symbols or words: `plus`, `et`/`and`, `avec`/`with`; `moins`/`minus`,
  `subtract`, `sans`/`without` (a subtraction: `hors` alone takes a percentage back off);
  `fois`/`times`, `multiplié par`/`multiplied by`, `mul`; `divisé par`/`divided by`; `mod`, whose
  remainder takes the divisor's sign. A parenthesis right after a value multiplies it: `6 (3)`.
  `préc`/`prev` is the result of the last line above that gave one.
- **Text left out**: a label before a colon (`Prix : 11 € + 34,45 €`), a quoted text and the words
  after a result that lead up to it (`275 € pour le "Modèle 227"`), parentheses after a value
  holding words and no name (`999 € (pour l'iPhone)`). Words alone after a result are an error,
  not prose: `5 jours ouvrés` says it is not read rather than give 5 days.
- **Units** (`calc/units.rs`, one table) are lengths, masses, durations, data sizes (the sizes
  tool's factors), temperatures, and euros and dollars, which are units like the others: added,
  multiplied, never converted into each other — ⚠️ no rate is fetched, so `100 € en $` is
  refused on its line. A quantity carries its dimensions, so `€/h × h` is euros and a size `à` a
  rate is a duration. A temperature is converted by formula, never by factor. Quantities of one
  kind written side by side add up: `3 h 20 min`. Lowercase `to` and `mo` are left to English and
  to the month. Frequencies are a second to the power of minus one (`1 / 2 s` is 0,5 Hz,
  `60 Hz × 2 s` a number); `ns`, `µs`, `nm`, `µm` and the data sizes up to `YB`/`YiB` are
  units of the table. **Screen units**: `pt` is the 72nd of an inch, `px` an inch over the
  sheet's `ppi`, `em` and `rem` its sizes in pixels — 96 and 16 until a line `ppi = 326`,
  `em = 20 px` or `rem = 18` sets them, from that line down (`Css`, carried by the walk). Those
  three are settings, not names (`WordClass::Setting`), nor figures `total` or `préc` reads. `in`
  is the inch after a number, but the conversion word before a notation or `%` (`255 in hex`).
- **Functions and constants** (`calc/maths.rs`): `racine`/`sqrt` (`racine 2 (8)`, a degree
  before parentheses), `cbrt`, `log` (`log 2 (8)`, a base), `ln`, `abs`, `arrondi`/`round`,
  `plafond`/`ceil`, `plancher`/`floor`, with or without parentheses; `pi`/`π`, `e`, `tau`/`τ`,
  `phi`/`φ`, which a name hides. A root or a logarithm is exact where one exists (`sqrt 16` is 4),
  through `rust_decimal`'s `maths`; an even root of a negative number, a logarithm of zero or
  less are errors of their own. A degree is computed whatever its size, in a moment: powers go
  by squaring, and past a `u32` a root is a fractional power. `le plus grand de 100 et 200`/`larger of`, `le plus petit de`
  take numbers of one kind, `et` separating them there rather than adding.
- **Rounding** is the line's own value, so the lines below read it rounded:
  `à 2 décimales`/`to 2 dp`, `à 5 chiffres`/`to 5 digits` (places too), `arrondi`/`rounded`
  (a half away from zero), `arrondi supérieur`/`inférieur`, `au 10 près`/`to nearest 10`,
  `au millier près`, `à la centaine près`, combined (`arrondi supérieur au 5 près`). A quantity
  rounds in the unit it is shown in. The places asked for travel with the result (`CalcLine::Value.places`)
  and decide its display over the sheet's « Décimales ».
- **Bases and bits**: `0xFF`, `0b1010`, `0o377` and `5,3e+3` are numbers; `en hex`/`bin`/`oct`/
  `sci`, `en base 2|8|16`, `hex(…)`, `bin(…)`, `int(…)` say how the line's plain number is written
  (`CalcValue::Base`, `Scientific`, the front putting `0x` before the digits Rust sends).
  `&`, `|`, `xor`, `<<`, `>>` take whole numbers, below the sums as in C. A result is tidied to
  25 figures before it is sent, so a quotient carried on is not `15,999…` (`tidy`).
- **Words** are one table (`calc/words.rs`): each concept a `CalcWord` with its spellings in
  French and in English, read in both whatever the language on screen, so a sheet keeps its
  meaning for everyone. The evaluator matches concepts, a spelling of several words included; a
  spelling names one concept, except the ones `SHARED` declares, where the position decides
  (`de` is `Of` after a percentage, `From` opening `de … à`). A **syntax** word (`en`, `de`,
  `sur`, `hors`…) is reserved: `en = 5` is an error on its line. A **value** (`total`,
  `moyenne`, `aujourd'hui`…) is a name of the sheet: one defined above hides it from its line
  down, so a word added later never breaks a sheet that already uses it as a name.
- **A bare word** is read, where a value is expected, as a name defined above, then a value of
  the table, then a syntax word opening a form (`de … à`), else an unknown name — but a form
  spelled in several words wins over a name, which is one: `mensualité de …` is the loan even
  where `mensualité` names a value (`phrase_ahead`). After a number or a conversion word it is
  first a scale or a unit: `5 m` is metres even where `m` is a name.
- **The percentages tool's five questions** are lines: `20 % de 340`, `30 sur 120 en %`,
  `de 80 à 100`, `250 + 20 %`, `300 hors 20 %`. A percentage added to a quantity is a share of it.
- **Every percentage form** turns on what a share is taken against (`Share`: `de`/`of`,
  `de plus sur`/`on`, `de moins sur`/`off`, the longest read first): `5 % de plus sur 200`
  applies it; `5 % de combien font 6`/`5% of what is 6` solves for the whole; `50 en % de 100`,
  `70 as a % on 20` and `180 c'est combien de % de moins que 200` give a value as a share of
  another; `50 à 75 c'est combien de %` and `40 to 90 as %` a signed change, `is what x` a
  multiplier. After `en`: `fraction` (the simplest within 10⁻²⁰: `1/3`), `multiple`/`x` (`×4`,
  `en multiple de 5`), `décimal`/`dec`. A proportion solves for its unknown, its ratio taken
  first so the unit is kept: `6 est à 60 ce que 8 est à combien`. `x`, `a` and `multiple` are
  values, not syntax: they stay free names.
- **Finance**, over years of the calendar's mean length, the amount keeping its currency:
  `1 000 € après 3 ans à 7 %` (compound, `composés mensuellement`/`compounding monthly` or
  quarterly, yearly, daily), `intérêts sur … après …`, `500 € investis 1 500 € récupérés` (×3),
  `rendement annuel sur … investis … récupérés en 7 ans` (a percentage),
  `valeur actuelle de … dans 20 ans à 10 %`, and a loan `sur 6 ans à 6 %`: `mensualité de`,
  `coût total de`, `intérêts totaux de`. Its amount is read up to the words of the form
  (`sur 6 ans` is no ratio there); `après`, `pendant`, `after`, `for` are a length only before
  a number or a name holding a duration (`for the` is prose); a rate is a percentage
  (`rateExpected`). English writes `$1,000` and `@ 7%`: commas group thousands after `$`, in
  `1,000,000` and in `1,578.13`, never in a lone French `1,000`.
- **Dates** move by whole days, and by calendar months for months and years; two dates subtract
  into days. A duration converted into weeks keeps the days left (`6 sem 3 j`).
- **Blocks** run from a `# heading` or a blank line to the next: `total` and `moyenne` read the
  quantities above in theirs. `name = …` names a result from that line down; `//` starts a
  comment, which is what a copied sheet carries its results in.
- **An error stays on its line** and says why; the others go on. A line with no number and no
  name is a sentence, not a mistake.

**The editor** (`calc-editor/`) is CodeMirror with the results laid over the right edge of each
line (`sheet-marks.ts`, widgets at the line's end, mapped through each edit until the next
answer), its theme its own (`calc-theme.ts`). A result is picked by a click, Shift for a range,
Ctrl for one more, or by selecting lines of the text; the footer adds them up and averages them
— in exact decimals, on the strings Rust sent (`decimalSum`) — and says when they are of
different units. Three application preferences change the display, never the computation:
« Décimales » (`calcDecimals`, Auto or 0 to 14, in the footer and in the preferences; Auto keeps
four significant figures and never fewer than two decimals, money two), « Format
des nombres et des dates » (`calcNumberFormat`: the language on screen or one of
`CALC_LOCALES`, written by `Intl` — a locale carries no data of ours) and « Format de date »
(`calcDateFormat`: numeric, short, long). They are the application's, not the sheet's: a sheet
shared or imported reads the same everywhere. The units and the messages stay in the language
on screen. A number is handed to `Intl` as the decimal text Rust sent, never as a float, which
would invent figures past the fifteenth. After `en` or `à`, the completion proposes the units of
the kind Rust read on that line (`CALC_UNITS`), written in the language on screen; elsewhere,
from the third letter, the values and the phrases of the table (`CALC_WORDS`) in the spelling of
the language on screen — the front writes no Calcul word of its own (`CalcWords`). A name hovered says
its exact value, the line it was given on and the lines that read it.

**Copying** — `C` on the card, « Copier » in the editor or the palette — gives the text with each
result after its line as a comment (`CalcFormatter.copyText`): pasted into another sheet, the
comments are read past and the same lines compute again. The front writes it, since Rust knows no
word on screen; `DisplayNote.copy_text` stays `None`. **One result** copied
(`CalcFormatter.exact`) is pasted back into a sheet, so its thousands are never grouped, whatever
the number format: `1.578` (de-DE) and `1,578` (en-US) would read back as decimals, so every
format copies `1578,13 €` or `1578.13 €`; the result column keeps the format chosen.

## A Note is written formatted, and stored as Markdown

A Note is a kind of its own (`NoteKind::Note`), edited in the rich editor instead of the code
field (`Note::is_rich_text`), and its body is still one
string: it is sealed, exported, copied, searched and kept in revisions like a snippet's. A
snippet in `txt` is plain text, in the code field. What the editor writes is GitHub-flavoured
Markdown, and it offers only what that can hold — headings, emphasis, inline code, lists, task
boxes, quotes, tables, links, code blocks. No underline. A code block keeps its language in its
fence, picked from the toolbar while the caret is in it (`txt` writes the fence bare). Sharing
and exporting write a Note as the Markdown it is, where a snippet is fenced.

- **The document is `richtext`'s** (egui migration, no egui in it): blocks and marked runs,
  read by `pulldown-cmark` with the core's own options (`notes::markdown` holds the two equal in
  a test) and written back byte for byte, as `golden/markdown`
  and `golden/markdown-escape` hold. What the schema does not hold is read as what it shows:
  raw HTML as its text, a footnote as its brackets, a reference link inline, a bare `https://`
  address as a link to itself. A cell and a heading hold one line: their breaks are `<br>`.
  `richtext::escape` is `escapeMarkdownText`, ported rule for rule.
  Undo keeps the document and the selection before each transaction (`History`): a Note is a
  few kilobytes.
- **Editing is `richtext::edit`'s**, the view `overlays/editor/rich.rs`'s. A caret is a path to a
  leaf — a paragraph, a heading, a cell, a code block — through items, quotes and tables, and a
  `char` offset; each operation takes the selection and answers the next one, as the reference's
  keymap did: Enter in an empty item leaves the list, Backspace at an item's start lifts it, Tab
  nests it under the one above. The view draws through `widgets::rich` (the reader's own
  layout), which says where each leaf was laid out: the caret, a click and ↑ ↓ are read from those
  galleys. A double click takes the word under the pointer — `text::word_around`, the code
  editor's classes of a word — and a triple click the leaf. A Note opened and left is written back untouched — the Markdown is rewritten only once
  something changed. After a toolbar button the text takes the keys back, as the reference's
  `mousedown` kept them. A task's box is a control of its own (`rich-task`).
- **A paste reads the clipboard itself**: egui hands the field the text alone, so the editor asks
  `platform::clipboard` (`arboard`) for the page's HTML. HTML the reference called formatted —
  emphasis, a link, a heading, a list, a quote, a table, and no `pre` or `code` — goes in as
  blocks (`richtext::from_html`, on `html5ever`'s tokenizer; `golden/html-paste` passes
  whole); code pasted into an empty Note makes it a snippet, the conversion detecting its
  language; anything else is text. A pasted image becomes an attachment, as in every editor.
- **Two copies**: Ctrl+C, Cut and the menu put text on the clipboard that keeps its blocks —
  `- `, `3. `, `- [ ] ` on an item's first line, two spaces a level, `> ` in a quote — and none of the
  inline marks (`richtext::edit::copied`); « Copy as Markdown » (Ctrl+Shift+C, the right-click
  menu) writes the same selection as the Note's Markdown (`copied_markdown`). Both walk one
  fragment, the selection cut out of the document; within one leaf, a copy is its text alone.
- **An embedded drawing is read where it is shown**: `devnotes:drawing/<id>` asks
  `LibraryCaches.pictures` (the large picture, by id, decoded off the frame and kept with the
  thumbnails' limit); a drawing saved again drops it. Any other image stays as written: a Note
  never fetches an address. **Ctrl+F and Ctrl+H** open the code's find bar over the text the reader
  sees (`search_bar::Searchable`): no match crosses from one block into the next, and a
  replacement wears what the match it replaces wore.

- **⚠️ The escaping is the reference's, not a Markdown library's.** A general escaper turns
  every `_ * ~ [ ] \` into syntax and `& < >` into entities, so `{{db_host}}` stops being a field
  and `a -> b` is stored as `a -&gt; b`. `richtext::escape` escapes a character only where it
  would read as syntax and never inside a `{{field}}` (the shield, D10), held by
  `golden/markdown-escape`. A `*` or `_` with a space inside (« 2 \* 3 \* 4 ») is kept as typed.
- **A card shows a Note's shape, not its Markdown.** `notes::markdown::outline`
  (pulldown-cmark) reads the body into one line per block, each saying what it is — a heading,
  an item and its marker, a task, a code block, text, table cells joined by `·` — and the card
  draws those (`DisplayNote.outline`), cut to a card's lines. `plain`
  is the same lines with their markers spelled out (`•`, `1.`, `☐`/`☑`): `cut_to_preview`
  puts it in place of the body, one parse for both, marked `truncated` even when it is short —
  a copy taken from the list rereads the Markdown instead of copying the words. The search
  matches and quotes the readable body (`Note::readable_body`), folded once by the index: « rollout
  window » finds `**rollout** window`, and a drawing is found by its words, never its scene. The
  trash shows the same text, its first lines cut by the core (`TrashedNote.preview`), without
  the body. A snippet names
  its format on its card and in the palette, a Note and a list their kind (`notes::ui::kind_icon`).
- **Typing never changes the kind; a paste into an empty Note can.** Plain text pasted into an
  empty Note is handed to `detect_language`. Prose
  stays a Note and is written as it is; code is written as a snippet with its language, in one
  patch, and the note moves to the code field with its characters intact — the rich editor
  would have folded its indentation into paragraphs.
- **A code block is coloured by the code's grammars** (`text::highlight`, → "Syntax
  highlighting"), its language as a label on the block, drawn plain until the grammars have
  loaded. Tab indents as the code does (`indent_unit`). A card and a search read its lines as
  they are (`notes::markdown::plain`). It is left at its end by a third Enter, after two blank
  lines, and by ↓ on its last line when nothing follows it: `edit::leave_code` opens a paragraph
  after it, which is not written while it is empty.
- **« Présenter » shows the Note full screen, a slide at a time.** Rust cuts the draft on
  screen, not the stored body (`present_note`, `notes::markdown::present`): a slide starts at
  each `#` or `##` heading and after each `---` rule outside any list, quote or fence, each slide
  a slice of the body so it is drawn as written, empty ones dropped; the headings come back as a
  tree, each with the slide it is on. `overlays::presentation` puts the Note's title first as a
  cover and draws each slide with `widgets::rich` read only and larger — the editor's own blocks
  and colours — from the top and the left margin, so a title is at one place on every slide, a
  code block centred on the screen, no wider than its code, its lines wrapped. A slide taller than
  the screen is drawn smaller but for its title, down to 60 %, then scrolls; it is measured out of sight in the pass
  that first shows it, which egui draws over (`request_discard`).
  ← → (and the keys a clicker sends), Home/End, `M` for the map, Escape out: a modal over
  everything, the editor kept under it. `PresentationState` sends `ViewportCommand::Fullscreen`
  only when the window was not full screen already, and gives back only what it took — on
  leaving, and when another library opens. The map (`presentation::mind_map`, checked against
  the `mind-map` corpus) rings the headings around the title, a share of the sector by leaves,
  stretched to the screen; its headings are buttons over the links, one pressed opens its slide.
- **The editor says what it holds.** A "Note" badge sits where a snippet has its format menu,
  and the footer counts the draft's words (`countWords`) where a snippet counts lines and bytes:
  counting the draft is the interface's job, as the line count is. The toolbar runs headings, what
  marks words (the link among them), blocks, then what is inserted, each tool naming its key.
- **A link opens on Ctrl+click**, through `platform::links`, which refuses any scheme but
  `http` and `https`: a `file:` link is a program to run. A plain click places the caret, as it does everywhere else in the text,
  so the pointer turns to a hand only while Ctrl is held, and the surface carries the "Ctrl+click
  to open" tooltip: a link's own `title` is its Markdown title. The link form edits the words
  and the address; words left as they were keep their formatting and only gain the mark.
- The draft is committed when the focus leaves and on every closing path, like the code's, so
  the last keystrokes are not lost.
- **Tab is a character once lists and tables pass on it**: it nests a list item, moves to the
  next cell, and otherwise types a tab. ⚠️ A tab starting a line is written `&#9;`
  (`richtext::escape`), since Markdown reads a leading tab as an indented code block, or drops it
  after a line break; reading decodes it back.

## A Dessin: a scene, and its pictures beside it

A Dessin (`NoteKind::Drawing`) is drawn in `overlays/editor/drawing.rs` over `drawing::Editor`.
**Its body is the scene alone** — `{ version, scene }`, the JSON of Fabric, which drew it in the
reference — and Rust reads it only for its words (`notes::drawing::words`, the texts on it,
through the groups): what a search matches and quotes, what a conversion or the Markdown share
gives. It has no field (`{{x}}` written on it is words), no revision (a scene compares as no
text), no copy (a card and the palette offer none: it is exported), and no conversion either
way — the kind menu names it and offers nothing.

- **An arrow holds on to a shape by its edge, facing its other end, or by the middle of a side**:
  `from` and `to` are the shapes' ids, `fromAnchor` and `toAnchor` (`top`, `right`, `bottom`,
  `left`, on the shape's own plane) the side, absent for the edge.
- **⚠️ Its pictures are not in the body.** A list opens every body it searches, at every
  keystroke; two PNGs are most of a drawing's bytes. They sit in `drawing_pictures`, one row
  per drawing, both sealed as raw bytes, cascaded with the note: a small one for its card, a
  large one for a Note that embeds it. The editor takes them only when it flushes — on blur and
  on every closing path, never as it draws — and they go with the body in one patch
  (`NotePatch.pictures`, validated as PNGs before the lock, written by `store::update_drawn`
  in the patch's transaction; both empty takes them away). A new drawing's first pictures
  follow the write that makes it (`NotesStore.editDraft`). A list sends none
  (`cut_to_preview` clears the body): a card asks `drawing_thumbnail` once drawn, through
  `DrawingPicturesStore`, kept until the drawing's next save (`updatedAt`) or its pictures'
  (`redrawn`, which moves no date); a duplicate takes them, an export does not. A drawing
  that has none, as one that came by import, has them taken when it opens: the editor asks
  `hasPictures` and they go with its next flush.
- **`crates/drawing` reads the scene** (`Drawing::read`, `write`): an object is the fields it was
  read with and is read through them, so a body comes back byte for byte (`golden/fabric`, in
  Fabric's format); `serde_json`'s `preserve_order` and `float_roundtrip` are what hold that.
- **One line break, one way to a picture** (D23): `text::wrap` is Fabric's `_wrapLine` on the advances
  of the embedded fonts, for the editor and the pictures; a browser kerns, so a word can break
  elsewhere (one case of `golden/fabric-wrap`). `picture::svg` writes the export from the scene
  and `resvg` rasterises it (`pictures`, 480 and 1,600 px). ⚠️ `resvg` knows no
  `non-scaling-stroke`: a `strokeUniform` shape has its geometry scaled, not its plane.
- **What is drawn keeps its colours by name.** Each object carries a `hue` (ink, blue…),
  painted from the tokens on `:root` (`paletteOf`), so a theme changed later redraws it; the
  pictures are taken on the theme's paper (`--bg-1`). ⚠️ Fabric 7 places an object by its
  centre: `left`/`top` are the middle of the box a drag covers.
- **An arrow started or ended on a shape stays on its edge** (`from`/`to` ids, `ends`,
  `boundEnds`): it follows the shape as it moves, and a shape removed lets go of it. A path's
  box is read when it is made, so an arrow whose ends move is made again in its place.
- **The look is the view's** (`drawing::camera`, `drawing::look`): zoom between 10 and 800 %, and
  the pan, never in the scene. Wheel pans, Ctrl+wheel or a pinch zooms under the pointer, the
  middle button or Space and a drag pans; Ctrl with +, −, 0 and the arrows, `F` for the whole. A
  drawing larger than the stage opens fitted. `Editor::set_scale` keeps the handles and a click
  at their size on the screen.
- **`drawing::Editor` holds every gesture**, in the scene's units, with no egui: `press`, `drag` and
  `release`, a selection framed by its handles, each step read from the objects as they were when
  the gesture began, so nothing drifts. The widget paints `marks`, the scene flattened to lines and
  words. A click moves nothing: an arrow is rebound only when something moved.
- **The editor**: a toolbar in the app's look (selection, rectangle, ellipse, diamond, arrow,
  freehand, text, by their letters; six swatches; undo, redo and delete; Escape drops the tool
  and gives back the selection it was taken over, then drops the selection, then leaves), a
  history of the scene's states, and an export as PNG or SVG (`drawing::export`), written with
  `tools::write_file` where `FileDialog` says. ⚠️ `rfd`'s dialog blocks until answered, so the whole
  export runs on `compute`, never on the window's thread. A journey answers it through
  `DEVNOTES_E2E_DIALOG` (`Files::answer`).
- **A Note embeds one by its id**: `![title](devnotes:drawing/<id>)`, the Markdown image of
  TipTap's extension, drawn by a node view that asks `drawing_picture` (`rich-text-drawings.ts`);
  the Note's body carries no picture. Inserted from the toolbar's « Insérer un dessin », whose
  list is `list_drawings` (titles only opened), and which is there with no drawing to say there
  is none. Any other image stays as written: the CSP loads nothing from elsewhere.
- **Its size is in its reference**: `devnotes:drawing/<id>?w=50`, a percent of the text's width
  from 10 to 100, read and written by `richtext::picture` alone; without one the drawing is at its
  own size, and any other query is left as written. In the editor an image is picked by a click
  or by the arrows, in the caret's place: a drawing's corners, its sizes and `Alt` with an arrow
  change it, Backspace and Delete take it away (`editor/rich/images.rs`). Read and presented, it
  obeys.
