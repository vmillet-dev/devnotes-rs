# Interface (egui)

How `crates/ui` is laid out and draws: where a file goes, no router, state and actions, the editing core, rendering, the keyboard, highlighting and Prettier. [Home](../README.md)

`crates/ui` is the window: the frame, its state, its screens and its widgets. It is the shape of
the screen, and it calls the core through `ui::api` alone (→ "Backend and events"). Each
screen keeps the look and the behaviour of its Angular twin at the `angular-reference` tag
(D32); the subsections below describe that behaviour, and name the egui module that draws
it.

## Where a file goes

> **A folder's path is its place on screen**. What draws sits where it is drawn;
> what has no place on screen sits apart, filed by subject.

| Question                                                                              | Answer                                                                    |
| ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Where is it drawn?                                                                    | `notes/`, `http/`, `tools/`, `titlebar/`, `banners/`, `gate/`, `palette/` |
| Inside the notes area: beside, above, among, over the cards?                          | `notes/sidebar/`, `notes/header/`, `notes/canvas/`, `notes/overlays/`     |
| What a screen remembers between frames?                                               | `state/<subject>.rs`                                                      |
| Something with no place on screen (preferences, time, notifiers, shortcuts, updates)? | `services/<subject>.rs`                                                   |
| A call to the core?                                                                   | `api/<feature>.rs`, the only files that name `engine`                     |
| A control two areas draw?                                                             | `widgets/`, which reads the theme and no state                            |
| A colour, a gap, a duration, a font, an icon?                                         | `theme/`                                                                  |

`backend.rs` owns the engine and the queues, `keys.rs` the keyboard's order, `action.rs` the
actions a frame applies, `inputs.rs` what arrives from outside the frame (the core's events, a
second launch, the tray, a global shortcut). A screen that grows is cut into named drawing
functions, not into layers; a helper, a trait or a generic waits for its second real use
(`CLAUDE.md`).

⚠️ **"Library" means two things.** In the interface it is the registry of libraries (the File
menu's dialog, `state::libraries`); in the core it is the open database and its key
(`db::Library`). Moving notes in and out of a file is `state::transfer`.

## No router

The areas, the list view and the board are **state**, not routes: there is no URL in a window.
The area is an application preference (`devnotes.area`), so the window reopens on it; the list
view or board is remembered per space (`state::board`). Every area's state lives in `AppState`
whether the area is drawn or not, so an area left keeps its scroll, its focus and its drafts,
and a native action (capture, new note, the palette) brings the notes back before it opens
anything. **One key per area**, `Ctrl+1/2/3`, read by physical key (`keys::APPLICATION`; on
AZERTY the digit row types `&é"`). The switch heads each area's rail and comes to the title bar
while the rail is put away (`titlebar::area_switch`).

## Drawing, state and actions

A screen's drawing reads its **state** (`&…State`) and may change its **view** (`&mut …View`:
text being typed, editor buffers, open menus, scroll, gestures); everything else it wants done
is an `Action` it pushes, applied by `AppState::apply` at the end of the frame (D13). Data flows
down as arguments, so a screen is tested with a literal; an action goes straight to the state
that owns it rather than up through its parents. `widgets/` is the exception that pushes nothing
and reads no state: it is the kit (→ "The widget kit"). The frame's loop, the tray and a second
launch hand each action to `AppState::act`, which logs its name and number, then applies it
(→ "What the person did").

A card cannot decide what its own click means — ticking, extending a range or opening depends on
the visible list — so it answers what was pressed and the canvas decides.

**Menus, dialogs and their stacking** are one implementation each, in `widgets/`: `menu` (focus on
the first entry, arrows, sub-menus, Escape) and `DialogStack`, whose rungs are the reference's
`dialog.model.ts` in back-to-front order — the index is both the drawing order and the order
Escape follows. A dialog opened by another one (the fields form, from the palette) is drawn in
front of it whatever the order they opened in. The two banners are drawn under the title bar,
outside the stack, so a modal never covers them.

## The editing core

`crates/text` is under every editor that is not a one-line field, and knows no egui:

- **`Buffer`** — the text, a rope (`ropey`), and its selection. Every edit goes through
  `Buffer::replace`, which records it for undo and says from which line the text changed: what
  the highlighter and the layout throw away starts there. Offsets are `char`s, everywhere in the
  crate; the caret moves by grapheme, word and line.
- **`history`** — undo and redo by steps: one keystroke, one paste, one indent, one « replace
  all ». Typing joins the step before it while it goes on where it left off, so one undo takes
  back a word typed, not a letter.
- **`indent`** (Tab, Shift+Tab, a whole text swapped as one edit), **`search`** (a text or an
  expression, case, whole words), **`diff`** (which lines a format or a revision changed),
  **`words`** (a Note's words as it reads), **`shield`** (every `{{…}}` kept from a formatter's
  reach), **`highlight`** and **`format`** (→ the two subsections below).

`crates/richtext` is the same for a Note: its document, blocks and marks, read from Markdown and
written back, its edits and its undo (→ "A Note is written formatted, and stored as Markdown").
The widgets that draw them, `widgets::editor` and `widgets::rich`, are `ui`'s: what a field or a
heading **is** stays the core's, handed to them as ranges (D10).

## Rendering and virtualisation

egui draws the whole window every frame it repaints, so what a frame costs is what is on screen,
never what is stored:

- **Anything that can run to thousands of rows is virtualised**: `widgets::list` (uniform rows,
  only those in the viewport drawn), the canvas (`notes::canvas::rows`: the view flattened into
  rows of one height — a heading, then a row of cards — since cards are a fixed height in an
  auto-filled grid), the code (`widgets::editor`, only the lines on screen laid out), the HTTP
  history, console and socket log, the runner's results, the diffs. 30 000 rows draw fewer than
  twenty.
- **What is costly to lay out is kept**: a `LayoutJob` in egui's galley cache, a card's
  highlighted lines in its frame cache, a Dessin's picture as a texture in
  `LibraryCaches` (bounded, emptied with the library scope, D17).
- **Nothing costly runs in the frame**: highlighting a long text, formatting, a
  picture, a Calcul sheet and a JSON document are computed on `compute` or a thread of their own,
  and the frame draws the last answer meanwhile.
- **The window repaints when something changed**, not continuously: an answer wakes it (the
  `Waker`), a relative time asks for the instant its label changes (`request_repaint_after`), an
  animation for its own frames; at rest the window costs nothing.

## The keyboard

**One order** (D14, `ui::keys`, → "A frame, its actions and its keys"): an input method composing
keeps every key; the focused widget consumes what it handles; then `keys::dispatch` reads what is
left by level — the top modal, the area on screen, the application — and the first that knows the
key takes it. Bindings are **tables**, one per level (`keys::APPLICATION`, the canvas's
`notes::canvas::shortcuts`…), from which the shortcut sheet is drawn, so a key cannot be bound and left
undocumented. A key is read **by position** (a W3C `code`, so `Ctrl+1` is the same key on AZERTY)
or **by character**; a global shortcut as the system hears it, by character, by position on macOS
(→ "Shortcuts: two vocabularies, two storage paths"). While a text field has the focus only the
entries marked `while_typing` are read. Every drag has its keyboard twin.

## Syntax highlighting

Every coloured code — a card excerpt, the editor, a Note's code block, an HTTP answer, generated
code — is coloured by **one grammar per language**: TextMate grammars run by `syntect`, the set
`bat` maintains (`two-face`), regular expressions by `onig` (D22), plus a Prisma grammar
of ours (`crates/text/syntaxes/`). `text::highlight` answers a line's stretches as the
reference's classes (`Token`: keyword, string, literal, name, property, meta, comment…), and
`ui::services::highlight::colour` gives each its colour from the theme — the reference's
`_code-theme.scss`, one for one.

- **Which grammar a language takes is one table**, `ui::notes::language::syntax`, an exhaustive
  `match` on the core's `Language`: a variant added in `closed_enum!` does not compile until it
  has a grammar or `None` (plain text alone has none). Beside it in the same file: the label, the
  name, the hue of the badge, the line-comment marker, the Prettier parser and the indent unit.
  Adding a language is the variant and those arms — no migration: the column stores the literal
  and carries no `CHECK`.
- **The grammars load on a thread at startup** (`text::highlight::warm`, a few hundred ms); until
  then nothing is coloured, and the interface never waits for them.
- **Never in the frame.** A card's few lines are coloured at once and kept in egui's frame cache
  while drawn; a long text is coloured by windows on a thread of its own, which keeps the
  parser's state every `EVERY` (128) lines so an edit throws away only what follows it — a line
  not reached yet is drawn plain meanwhile. 1 MB of TypeScript shows its first screen in ~25 ms
  and is coloured whole in ~2 s, off the frame (`cargo test -p text --release budget -- --ignored`).
- **A line is a line.** A stretch that spans lines (a block comment, a string) is cut at each
  line break, so a viewer's gutter and an editor's row draw one line each, nothing left open.
- The code is never interpreted: colouring only reads it.

**Detection scores, and can say it does not know.** `from_content` guessed by _first match
wins_, down a hand-ordered chain of `if`s, and the order **was** the priority: a Rust
snippet carrying a match arm came back `js`, because `is_javascript` matched `=>` anywhere
in the text and sat near the end of the chain — which made JavaScript the default answer
rather than an answer. Fixing that meant finding the right slot in a list, and the next
language would need someone to find one again.

Every language scores itself and the highest score wins. Three weights and no more:
`SIGNATURE` (nothing else writes it), `STRONG` (strongly associated, occasionally shared),
`WEAK` (many languages write it). A scale with ten steps would be the same invisible
ordering written differently — the point is that a marker declares how much it _proves_.

⚠️ The two facts the old order encoded are weights rather than positions now: `<?php` is a
signature, so it outscores the markup shape its `<` also earns; and Rust's `println!` is a
signature where JavaScript's `=>` is the weakest marker in the file.

⚠️ **It can abstain, and that is a behaviour change.** Below `MIN_CONFIDENCE` — one weak
marker — or on a **tie**, the answer is `txt`. `class Note { }` used to come back `js` and
is left alone now: it is written the same way in six of these languages, and a wrong answer
costs more than none, since it colours the body, badges the card and files the note under a
facet in the rail. Some notes that were coloured before are not any more.

⚠️ `score_typescript` deliberately does **not** inherit JavaScript's markers: inheriting
them would make TypeScript score at least as much as JavaScript on every file, and a tie is
no answer. `score_scss` follows the same rule with CSS: a variable, a Sass at-rule or a line
opening on `&` is a signature, and a stylesheet with none of them is CSS. GraphQL's
`type User {` is TypeScript's shape too, so a definition is weak and a non-null type
(`ID!`, `[String!]!`), which TypeScript never writes after a name, is what outweighs it.

**Most languages are chosen, not guessed.** Of the 142, detection answers 76 (`detectable`):
the first 26, and the 50 others that write something nothing else does — a Dockerfile's `FROM`
with its instructions, Terraform's `resource "…" "…" {`, `syntax = "proto3"`, nginx's
`proxy_pass`, a diff's hunk. The rest are only ever picked from the menu. ⚠️ **A language
added since is guessed on a signature or not at all** (`signed`): what else it writes only
adds to the signature, so none of them can tie an older language on a shared marker and turn
its answer into `txt` — `return ` scored Cypher three without one, and every Python function
came back as prose. A language that is another one plus something (TSX over TypeScript,
Cython over Python, JSON-LD over JSON, a Vue or Angular template over its HTML) adds to the
other's score, so it always outscores it once its own sign is there. A shebang names its
interpreter (`python3`, `node`, `perl`…), any other being a shell as before.

⚠️ **`crates/engine/tests/corpus/` is what says whether this is better rather than differently
wrong.** One file per case, named `<language>[-<variant>].txt`, read from disk and asserted
in bulk — adding a case is adding a file. Every detectable language has one, and each language
added since has a `txt-weak-<tag>.txt` holding only what it shares with others, which must
stay plain text (or what the older language makes of it: `html-weak-jsx.txt`). It earned its
keep immediately: CSS's "a selector and a declaration" scored a signature on
`export interface Note {` with `id: string;` inside it, **and** on PHP's `foreach (…) {` with
an `echo …;` inside it, so both tied at six and came back as prose. That shape is strong
evidence now, not proof; a unit or a custom property is what makes it a stylesheet.

## Formatting a snippet with Prettier

"Formater" (Shift+Alt+F) runs Prettier itself — 3.9.10, as `scripts/prettier.mjs` pins it — on the
editor's draft, **in QuickJS** (D1): `golden/format` holds its answers, byte for byte.
`text::format` holds all of it; the editor asks through `FormattingState`, on `compute`.

- **One host, started by the first format and kept** (`text::format::host`): a thread of its
  own with one QuickJS runtime — a runtime is not shared between threads — in which
  `standalone.js` and nine plugins are evaluated once. `node scripts/prettier.mjs` copies them into
  `crates/text/prettier/` after a bump; they are compiled in (2.4 MB). A host that cannot start
  answers every format `Failed`.
- **Only text crosses**: the draft, the caret and Prettier's options, never code. The answer is
  `Formatted` (the text, the caret, the changed lines), `Unchanged`, `Syntax` (Prettier's
  one-based line and column), `Fields` or `Failed` — never a panic. Prettier counts the caret in
  UTF-16 units, the editor in `char`s: converted on the way in and out.
- **Every `{{…}}` is shielded** (`text::shield`): read as code, `{{db_host}}` is two nested
  blocks in JavaScript and a flow mapping in YAML. Each becomes an identifier of its own
  length, made of a two-letter marker absent from the text, and comes back in order afterwards.
  One missing, copied or moved past another and the answer is `Fields`: nothing is applied.
- **The snippet keeps its own shape:** `endOfLine: 'auto'` (Prettier's `lf` would rewrite a
  CRLF snippet), and no final newline added where there was none.
- **Through the editor's own history**: `Editor::replace_all` is one step, so Ctrl+Z undoes a
  format and the notice's "Annuler" is the same step (`Editor::undo`). The lines it changed are
  marked in the gutter until the next keystroke. An answer about a text typed over meanwhile is
  dropped.
- **The style is the library's** (`notes::prettier`, under `devnotes.notes.prettier`, read as
  the reference wrote it), set from the button's chevron and applied as it is chosen. Its
  indentation is by default "Éditeur", the Tab key's own level (`language::indent_unit`).
- **Formatting on save** (off by default): a snippet's body that changed is held back from the
  save and written once formatted — or as typed if Prettier refuses it — so the revisions keep
  one body, not two. Written after the editor closed, it goes by id; still open, the field
  follows unless it was typed into since. A draft never written is saved as it is.
- The button stays drawn, disabled, on a language Prettier does not read
  (`language::formatter`), its tooltip naming the language.
