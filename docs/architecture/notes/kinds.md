# Kinds of note

The five kinds — snippet, Note, todo list, Calcul sheet and Dessin — what each stores, and how
the list orders and groups them. [Home](../README.md)

**In short**

| Kind       | `NoteKind`  | Body                                  | Edited in                         |
| ---------- | ----------- | ------------------------------------- | --------------------------------- |
| snippet    | `Snippet`   | code, with a language and `{{fields}}`| the code editor (`widgets::editor`) |
| Note       | `Note`      | Markdown, written formatted           | the rich editor (`widgets::rich`) |
| todo list  | `Checklist` | none: items in `note_items`           | the list editor                   |
| Calcul     | `Calc`      | text, one result a line, never stored | the sheet editor                  |
| Dessin     | `Drawing`   | the scene's JSON; pictures beside it  | the drawing editor (`crates/drawing`) |

## The five kinds of note

`notes::kind::NoteKind` is a closed enum (`closed_enum!`): an unhandled variant stops compiling.

- **Only a snippet has a language** (`NoteKind::has_language`). A Note is prose and a list has
  no body: neither is read for one, and the language rail counts snippets alone.
- **A kind is a facet with a count**: `NotesQuery.kinds` narrows like a tag, and
  `NotesView.kind_counts` (`view::count_kinds`) says how many notes of each kind the space holds,
  in `NoteKind`'s order, zeros included — counted over the space, not the filter, so ticking one
  zeroes no other. An empty kind is offered only while ticked.
- **A note changes kind in Rust alone** (`convert_note`), from the editor's « Kind » menu: a
  snippet and a Note keep their text; a list gives its items to a Note as tasks and to a snippet
  as lines; a text becomes one item a non-blank line (markers dropped, `[x]` read as done). One
  transaction; the body replaced goes into the history, and the service answers the body the
  note had (`NoteBody`), which the undo writes back. The editor writes what it holds first.

### Order, grouping and facets

- **The list view is ordered in Rust** (`NotesQuery.order`, `view::order_cards`): by last edit
  (the default), creation, priority, format (kind, then language) or title, either way. ⚠️ Titles
  are sealed, so SQL cannot order them: they are folded once a query and compared in Rust. Ties
  fall on the last edit, then the id, so two refreshes never swap neighbours. The card's age
  names the date it is sorted by (`dated_by_creation`).
- **Grouping** (`NotesQuery.grouping`): by date (on the date the list is sorted by), by priority
  (from the most pressing; « none » always there, holding the create card), by format (snippets
  by language, then Notes, then lists), or one section. A pinned note heads its own group; a
  search or a facet makes one flat `results` section. A section carries an `id` and the `group`
  it gathers, which the interface names.
- **« Sort and group »** (`notes::header::sort`): the button names the order the canvas is in, the
  menu sets key, direction, grouping and « pinned first » together and stays open. A new key
  starts the way it reads first (`natural_order`). The choice is the library's
  (`notes.arrangement`), and a value the file cannot name stays default. The button leaves the
  header while the board shows.
- **The facets band** (`notes::header::facets`): one menu a group — kinds, priorities, tags,
  formats — each with its counts (`kind_counts`, `priority_counts`, `tag_counts`,
  `language_counts`), forced open while a value is ticked: a filter nobody can see is a filter
  nobody can undo.

### A todo list

A list has **no body**: its items replace `content` and live in `note_items`, keyed
`(note_id, position)`. An item has no identity beyond where it sits, so every write replaces the
whole list, as `note_tags` does; reordering is an ordinary write.

- **The editor writes a list as a text field would**: Enter cuts the item at the caret, Backspace
  at an item's start joins it to the one above, lines pasted become items. Each gesture is one
  write of the whole list.
- The search reads the items (`view::matches_search`); sharing and exporting render `- [x] …`
  lines (`notes::checklist::to_markdown`), and `DisplayNote.copy_text` carries that Markdown
  for a list, so the interface holds no second copy of the syntax.
- Progress (`done`/`total`) is counted by the interface from the items it already has.

### A bundle from a newer version degrades

`Note` carries two closed enums, `language` and `kind`. `read_bundle` walks the raw JSON first and
brings a value this build cannot name down to the default, counting the notes it touched
(`ImportReport.notes_degraded`), as the database read does (`TryFrom<NoteRow>`). The title, body,
tags and deadline arrive; only the colouring is dropped.

⚠️ An added variant **does not** bump `FORMAT_VERSION`: the file still parses. It moves when a
file written today would stop being readable, and is read off the raw JSON first, so a future
format answers with its own message. New fields carry `#[serde(default)]` for the same reason.

## A Calcul note: one result a line

A `calc` note is a sheet: its body is text — sealed, searched, its revisions kept, exported in a
bare fence — with no language. Each line is computed as it is typed, and **the results are never
stored**.

- **Rust computes, the interface writes.** `notes::calc::evaluate(sheet, today)` answers one
  `CalcRow` a line, with its spans for the colours; values cross as exact decimals in text, units
  as `UnitId`s, errors as codes, and `ui::notes::calc` writes them in the language on screen (its
  decimal mark, `Go` or `GB`, the date), with `≈` when the display rounds. `query_notes` gives a
  card its last four lines that gave something (`DisplayNote.calc`). `today` is the window's local
  day; the board gives its cards the UTC day.
- **The grammar** is a recursive descent over a lexer counting UTF-16 units (`calc/lexer.rs`,
  `calc/eval.rs`), exact arithmetic in `rust_decimal`, the words in one table (`calc/words.rs`),
  each concept with its French and English spellings, both read whatever the language on screen.

| Form                  | Examples                                                                                     |
| --------------------- | -------------------------------------------------------------------------------------------- |
| numbers               | `1 578,13 €`, `1,578.13`, `5,3e+3`, `0xFF`, `0b1010`; scales `k`, `M`, `Md`/`bn`, `million`, `milliard` |
| operators             | symbols, or `plus`, `et`/`and`, `moins`, `sans`/`without`, `fois`/`times`, `divisé par`, `mod`; `6 (3)` multiplies; `préc`/`prev` |
| text read past        | `Prix : 11 € + 34,45 €`, `275 € pour le "Modèle 227"`, `999 € (pour l'iPhone)`; words alone after a result are an error |
| units (`calc/units.rs`)| lengths, masses, durations, data sizes, temperatures (by formula), frequencies, `€` and `$` (never converted: no rate is fetched); `3 h 20 min` adds up; `€/h × h` is euros |
| screen units          | `pt`, `px`, `em`, `rem`, from `ppi = 326`, `em = 20 px`, `rem = 18` down (`Css`)             |
| functions, constants  | `racine`/`sqrt`, `cbrt`, `log 2 (8)`, `ln`, `abs`, `arrondi`/`round`, `ceil`, `floor`; `pi`, `e`, `tau`, `phi`; `le plus grand de 100 et 200` |
| rounding              | `à 2 décimales`/`to 2 dp`, `à 5 chiffres`, `arrondi supérieur`, `au 10 près`/`to nearest 10`; the line keeps its rounded value (`CalcLine::Value.places`) |
| bases and bits        | `en hex`/`bin`/`oct`/`sci`, `en base 2`, `hex(…)`, `&`, `|`, `xor`, `<<`, `>>`               |
| percentages           | `20 % de 340`, `30 sur 120 en %`, `de 80 à 100`, `250 + 20 %`, `300 hors 20 %`, `5 % de combien font 6`, `en fraction`, `6 est à 60 ce que 8 est à combien` |
| finance               | `1 000 € après 3 ans à 7 %` (compounding monthly…), `mensualité de … sur 6 ans à 6 %`, `valeur actuelle de …` |
| dates                 | moved by days and calendar months; two dates subtract into days; `6 sem 3 j`                |
| blocks and names      | a `# heading` or a blank line starts a block, which `total` and `moyenne` read; `name = …` from that line down; `//` a comment |

- **Words are concepts.** A **syntax** word (`en`, `de`, `sur`, `hors`…) is reserved; a **value**
  (`total`, `moyenne`, `aujourd'hui`…) is a name a sheet can redefine, so a word added later never
  breaks a sheet that uses it. A bare word is read as a name defined above, then a value of the
  table, then a form it opens; after a number it is first a scale or a unit (`5 m` is metres).
- **An error stays on its line** and says why; a line with no number and no name is a sentence.

**The editor** (`overlays::editor::calc`) is the code editor with each line's result in a column on
the right. A result is picked by a click, Shift for a range, Ctrl for one more, or by selecting
lines; the footer sums and averages them in exact decimals, and says when units differ. After `en`
or `à` it completes the units of the kind read on that line, elsewhere the table's words in the
language on screen; a name hovered says its exact value, where it was given and where it is read.

Three application preferences change the display, never the computation: « Decimals »
(`calcDecimals`, Auto or 0–14), the number format (`calcNumberFormat`: the language on screen or
one of `NUMBER_FORMATS`) and the date format (`calcDateFormat`). A sheet shared reads the same
everywhere. **Copying** gives the text with each result after its line as a comment
(`ui::notes::calc::copy_text`), so a pasted sheet computes the same; one result copied is never
grouped by thousands, so it pastes back as the number it is.

## A Note is written formatted, and stored as Markdown

A Note is edited in the rich editor (`Note::is_rich_text`), and its body is one string: sealed,
exported, copied, searched and kept in revisions like a snippet's. What the editor writes is
GitHub-flavoured Markdown, and it offers only what that holds — headings, emphasis, inline code,
lists, tasks, quotes, tables, links, code blocks (their language in the fence). No underline.

- **The document is `richtext`'s** (no egui): blocks and marked runs, read by `pulldown-cmark`
  with the core's own options (`notes::markdown` holds the two equal) and written back byte for
  byte (`golden/markdown`). What the schema does not hold is read as what it shows: raw HTML as
  its text, a bare `https://` address as a link to itself. ⚠️ A Note opened and left is written
  back untouched: the Markdown is rewritten only once something changed.
- **Editing is `richtext::edit`'s**, the view `overlays::editor::rich`'s, drawn by `widgets::rich`.
  A caret is a path to a leaf (a paragraph, a heading, a cell, a code block) and a `char` offset.
  Enter in an empty item leaves the list, Backspace at an item's start lifts it, Tab nests it. A
  double click takes the word (`text::word_around`), a triple click the leaf. Undo keeps the
  document and the selection before each transaction (`History`).
- **⚠️ The escaping is the reference's, not a Markdown library's** (`richtext::escape`): a
  character is escaped only where it would read as syntax, never inside a `{{field}}` (D10), held
  by `golden/markdown-escape`. A general escaper would turn `{{db_host}}` into no field and
  `a -> b` into `a -&gt; b`. ⚠️ A tab starting a line is written `&#9;`, which Markdown would
  otherwise read as code.
- **A paste reads the clipboard itself**: egui hands the field the text alone, so the editor asks
  `platform::clipboard` for the page's HTML; formatted HTML goes in as blocks
  (`richtext::from_html`, `golden/html-paste`), an image becomes an attachment, anything else is
  text. **Typing never changes the kind; a paste into an empty Note can**: code is written as a
  snippet with its language, in one patch.
- **An image of the Note's own is an attachment of it**, an image whose address is
  `<slug>:attachment/<id>?w=50`, beside a drawing's `<slug>:drawing/<id>`: `richtext::picture` reads both and their width, and
  the core holds the same address (`notes::markdown`, a test keeps the two equal). The editor
  draws it read by id where it is shown (`state::attached_images`, in `LibraryCaches`, from D28's
  closed list), says so when it is gone, and shows it at its size on a double click. **No column
  marks it**: the strip leaves out what the text shows (`picture::attachments`, over the editor's
  document, taken again at each change), so an image taken out of the text is back in the strip
  until it is removed there, and a revision restored finds its images. ⚠️ An import and a copy
  give the attachments new ids: `notes::markdown::attachments_renamed` names them anew in the
  body. A copy as Markdown carries the address as written.
- **Two copies**: Ctrl+C keeps the blocks' markers and none of the inline marks
  (`richtext::edit::copied`); « Copy as Markdown » (Ctrl+Shift+C) writes the Markdown
  (`copied_markdown`).
- **A card shows a Note's shape, not its Markdown**: `notes::markdown::outline` reads the body into
  one line a block (a heading, an item and its marker, a task, a code block, cells joined by `·`),
  drawn on the card (`DisplayNote.outline`); `plain` is the same with the markers spelled out,
  which `cut_to_preview` puts in place of the body. The search matches the readable body
  (`Note::readable_body`): « rollout window » finds `**rollout** window`.
- **A code block** is coloured by the code's grammars, Tab indents as the code does, and a third
  Enter or ↓ on its last line leaves it (`edit::leave_code`).
- **Ctrl+F and Ctrl+H** open the code's find bar over the text read (`search_bar::Searchable`): no
  match crosses blocks.
- **« Plan » lists the headings beside the text** (`rich::outline`), read from the editor's own
  document (`richtext::outline`), not from the core as the presentation's map is: it follows the
  draft as it is typed, and the move needs the blocks. Only the headings at the top of the
  document head a section, which runs to the next heading of its level or above; it moves past a
  neighbour of its level under the same heading, never out of it (`move_section`, `steps_to`),
  by a drag or `Alt`+`↑`/`↓` on its row, one step of `History` a gesture. ⚠️ The row keeps the
  keys after a move and runs the text's undo itself: the area's Ctrl+Z would bring back a note
  deleted. The one lit is the last above the first quarter of what is seen, or the last in sight
  once the text is scrolled to its end; the rows are a `widgets::virtual_list`.
- **A link opens on Ctrl+click**, through `platform::links` (`http` and `https` only: a `file:`
  link is a program to run). A plain click places the caret.
- **« Present » shows the Note full screen, a slide at a time.** Rust cuts the draft
  (`present_note`, `notes::markdown::present`): a slide at each `#` or `##` heading and after each
  `---` outside a list, quote or fence. `overlays::presentation` draws the title as a cover and
  each slide with `widgets::rich`, larger; a slide too tall shrinks to 60 %, then scrolls. ← →
  (and a clicker's keys), Home/End, `M` for the map of headings, Escape out. Full screen is asked
  only when the window was not, and given back only then.
- The draft is committed when the focus leaves and on every closing path.

## A Dessin: a scene, and its pictures beside it

A Dessin is drawn in `overlays::editor::drawing` over `drawing::Editor`. **Its body is the scene
alone** — `{ version, scene }`, in Fabric's JSON format, which the reference drew with — and Rust
reads it only for its words (`notes::drawing::words`): what a search matches and a share gives.
It has no field, no revision, no copy and no conversion.

- **`crates/drawing` reads and writes the scene** (`Drawing::read`, `write`): an object is the
  fields it was read with, so a body comes back byte for byte (`golden/fabric`;
  `serde_json`'s `preserve_order` and `float_roundtrip` hold that).
- **⚠️ Its pictures are not in the body.** A list opens every body it searches; the PNGs are most
  of a drawing's bytes. They sit in `drawing_pictures` (sealed, cascaded with the note): a small
  one for its card, a large one for a Note that embeds it, **on each theme's paper**
  (`notes::drawing::Paper`, `ByPaper`), all four taken together so that a theme changed later has
  its own. The editor saves the scene once the hand pauses and takes the pictures only when it is
  left, in the same patch (`NotePatch.pictures`, validated as PNGs before the lock, written by
  `store::update_drawn`). A list sends none: a card asks `drawing_thumbnail` on the paper shown
  once drawn (`state::drawing_pictures`, in `LibraryCaches`). A drawing that came without
  pictures, by import, has them taken the first time it is shown; so do the light ones of a
  library from before them (their columns are `NULL`, the others being the dark paper's).
- **One line break, one way to a picture** (D23): `text::wrap` breaks lines on the embedded fonts'
  advances, for the editor and the pictures; `picture::svg` writes the export and `resvg`
  rasterises it (480 and 1 600 px). ⚠️ `resvg` knows no `non-scaling-stroke`.
- **Colours by name**: each object carries a `hue` (ink, blue…) painted from the theme, so a theme
  changed later redraws it; each picture is taken on its theme's paper.
- **An arrow holds on to a shape** (`from`/`to` ids, `fromAnchor`/`toAnchor` for a side), follows
  it as it moves, and lets go when it is removed.
- **The view is the editor's** (`drawing::camera`, `look`): zoom 10–800 %, pan, never in the
  scene. Wheel pans, Ctrl+wheel or a pinch zooms, Space and a drag pans; `F` fits the whole.
- **`drawing::Editor` holds every gesture**, in the scene's units, with no egui (`press`, `drag`,
  `release`), each step read from the objects as they were when the gesture began.
- **The toolbar**: selection, rectangle, ellipse, diamond, arrow, freehand, text (by their
  letters), six swatches, undo, redo, delete; Escape drops the tool, then the selection, then
  leaves. Export as PNG or SVG (`drawing::export`), the whole export on `compute` since the file
  dialog blocks.
- **A Note embeds one by its id**: an image whose address is `richtext::picture::DRAWING_SOURCE` (`<slug>:drawing/`) and the id,
  its picture asked by id where it is shown; inserted from the toolbar's « Insert a drawing »
  (`list_drawings`). **Its size is in its reference** (`?w=50`, a percent of the text's width from
  10 to 100, read and written by `richtext::picture` alone). Any other image stays as written: a
  Note never fetches an address.
