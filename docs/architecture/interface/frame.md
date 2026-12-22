# Interface (egui)

How `crates/ui` is laid out and draws: where a file goes, state and actions, the editing core,
rendering, the keyboard, highlighting and Prettier. [Home](../README.md)

**In short**

- The folder tree is the shape of the screen; what has no place on screen is filed by subject.
- Drawing reads state and pushes `Action`s; `AppState::apply` applies them at the end of the
  frame (D13).
- Only `ui::api` names the core, and nothing costly runs in the frame (→ "Backend and events").
- Long lists are virtualised; a frame costs what is on screen, never what is stored.
- One keyboard order (D14), and bindings are tables.

A screen that existed in the reference application keeps its look and behaviour (D32): the tag
`angular-reference` and its captures are the specification, read when a screen is changed.

## Where a file goes

> **A folder's path is its place on screen.** What draws sits where it is drawn; what has no
> place on screen sits apart, filed by subject.

| Question                                                                              | Answer                                                                    |
| ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| Where is it drawn?                                                                    | `notes/`, `http/`, `tools/`, `titlebar/`, `banners/`, `gate/`, `palette/` |
| Inside the notes area: beside, above, among, over the cards?                          | `notes/sidebar/`, `notes/header/`, `notes/canvas/`, `notes/overlays/`     |
| What a screen remembers between frames?                                               | `state/<subject>.rs`                                                      |
| Something with no place on screen (preferences, time, notifiers, shortcuts, updates)? | `services/<subject>.rs`                                                   |
| A call to the core?                                                                   | `api/<feature>.rs`, the only files that name `engine`                     |
| A control two areas draw?                                                             | `widgets/`, which reads the theme and no state                            |
| A colour, a gap, a duration, a font, an icon?                                         | `theme/`                                                                  |

Beside them: `backend.rs` (the engine and the queues), `keys.rs` (the keyboard's order),
`action.rs` (the actions a frame applies), `inputs.rs` (what arrives from outside the frame: the
core's events, a second launch, the tray, a global key). A screen that grows is cut into named
drawing functions, not layers; a helper, trait or generic waits for its second real use.

⚠️ **« Library » means two things.** In the interface it is the registry of libraries (the File
menu's dialog, `state::libraries`); in the core it is the open database and its key
(`db::Library`). Moving notes in and out of a file is `state::transfer`.

## No router

The areas, the list view and the board are **state**, not routes. The area is an application
preference (`area`), so the window reopens on it; list or board is remembered per space
(`state::board`). Every area's state lives in `AppState` whether it is drawn or not, so an area
left keeps its scroll, focus and drafts, and a global action (capture, new note, the palette)
brings the notes back before it opens anything.

**One key per area**, `Ctrl+1/2/3`, read by physical key (`keys::APPLICATION`; on AZERTY the digit
row types `&é"`). The switch heads each area's rail, and comes to the title bar while the rail is
put away (`titlebar::area_switch`).

## Drawing, state and actions

A screen's drawing reads its **state** (`&…State`) and may change its **view** (`&mut …View`:
text being typed, editor buffers, open menus, scroll, gestures). Anything else it wants done is
an `Action` it pushes, applied by `AppState::apply` at the end of the frame (D13).

- Data flows down as arguments, so a screen is tested with a literal.
- An action goes straight to the state that owns it, not up through its parents.
- The frame's loop, the tray and a second launch hand each action to `AppState::act`, which logs
  its name and number, then applies it (→ "What the person did").
- `widgets/` pushes nothing and reads no state: it is the kit (→ "The widget kit").
- A card cannot decide what its own click means (tick, extend a range, open): it answers what was
  pressed, and the canvas decides.

**Menus, dialogs and their stacking** are one implementation each, in `widgets/`: `menu` (focus on
the first entry, arrows, sub-menus, Escape) and `DialogStack`, whose rungs are in back-to-front
order — the drawing order and the order Escape follows. A dialog opened by another one (the
fields form, from the palette) is drawn in front of it. The two banners are drawn under the
title bar, outside the stack, so a modal never covers them.

## The editing core

`crates/text` is under every editor that is not a one-line field, and knows no egui:

| Module               | Holds                                                                                          |
| -------------------- | ---------------------------------------------------------------------------------------------- |
| `Buffer`             | the text (a `ropey` rope) and its selection; every edit goes through `Buffer::replace`, which records it and says from which line the text changed. Offsets are `char`s; the caret moves by grapheme, word and line |
| `history`            | undo and redo by steps: a keystroke, a paste, an indent, a « replace all »; typing joins the step before it while it goes on where it left off |
| `indent`             | Tab, Shift+Tab, a whole text swapped as one edit                                               |
| `search`             | a text or an expression, case, whole words                                                     |
| `diff`               | which lines a format or a revision changed                                                     |
| `words`              | a Note's words as it reads                                                                     |
| `shield`             | every `{{…}}` kept out of a formatter's reach                                                  |
| `highlight`, `format`| below                                                                                          |

`crates/richtext` is the same for a Note: its document, blocks and marks, read from Markdown and
written back, its edits and its undo (→ "A Note is written formatted, and stored as Markdown").
The widgets that draw them, `widgets::editor` and `widgets::rich`, are `ui`'s: what a field or a
heading **is** stays the core's, handed to them as ranges (D10).

## Rendering and virtualisation

egui draws the whole window every frame it repaints, so a frame costs what is on screen:

- **Anything that can run to thousands of rows is virtualised**: `widgets::list` (uniform rows),
  the canvas (`notes::canvas::rows`: the view flattened into rows of one height — a heading, then
  a row of cards), the code (`widgets::editor`), the HTTP history, console and socket log, the
  runner's results, the diffs. 30 000 rows draw fewer than twenty.
- ⚠️ **A minified file is one row**: a line longer than 2 000 characters (`editor::LONGEST`) is cut
  in stretches drawn one under another, in the editor as in an HTTP answer, wrapped or not. Laid
  out whole, 50 KB on one line took 200 ms a frame; a megabyte takes 3.
- **What is costly to lay out is kept**: a `LayoutJob` in egui's galley cache, a card's
  highlighted lines in its frame cache, a drawing's picture as a texture in `LibraryCaches`
  (bounded, emptied with the library scope, D17).
- **A Note being edited lays out the blocks on screen** (`RichView::on_screen`); the others stand as
  the room they took, found by what each holds, so an edit costs its own block. ⚠️ The keys find a
  leaf by where it was laid out: the caret's block, the text above and under it and the image picked
  are laid out wherever they are.
- **Nothing costly runs in the frame**: highlighting a long text, formatting, a picture, a Calcul
  sheet and a JSON document are computed on `compute` or a thread of their own, and the frame
  draws the last answer meanwhile.
- **The window repaints when something changed**: an answer wakes it (the `Waker`), a relative
  time asks for the instant its label changes (`request_repaint_after`), an animation for its own
  frames. At rest the window costs nothing.

## The keyboard

**One order** (D14, `ui::keys`, → "A frame, its actions and its keys"):

1. an input method composing keeps every key;
2. the focused widget consumes what it handles;
3. `keys::dispatch` reads what is left by level — the top modal, the area on screen, the
   application — and the first that knows the key takes it.

- Bindings are **tables**, one per level (`keys::APPLICATION`, the canvas's
  `notes::canvas::shortcuts`…), and the shortcut sheet is drawn from them: a key cannot be bound
  and left undocumented.
- A key is read **by position** (a W3C `code`, so `Ctrl+1` is the same key on AZERTY) or **by
  character**; a global key as the system hears it (→ "Shortcuts: two vocabularies, two storage
  paths").
- While a text field has the focus, only the entries marked `while_typing` are read.
- Every drag has its keyboard twin.

## Syntax highlighting

Every coloured code — a card's excerpt, the editor, a Note's code block, an HTTP answer,
generated code — is coloured by **one grammar per language**: TextMate grammars run by `syntect`
(the set `two_face` ships, regular expressions by `onig`, D22), plus a Prisma grammar of ours
(`crates/text/syntaxes/`). `text::highlight` answers a line's stretches as `Token`s (keyword,
string, literal, name, property, meta, comment…), and `ui::services::highlight::colour` gives
each its colour from the theme.

- **Which grammar a language takes is one table**, `ui::notes::language::syntax`, an exhaustive
  `match` on the core's `Language`: a variant added does not compile until it has a grammar or
  `None`. Beside it: the label, the name, the badge's hue, the line-comment marker, the Prettier
  parser and the indent unit. Adding a language is the variant and those arms, no migration.
- **The grammars load on a thread at startup** (`text::highlight::warm`); until then nothing is
  coloured, and nothing waits for them.
- **Never in the frame.** A card's few lines are coloured at once and kept in the frame cache; a
  long text is coloured by windows on a thread, keeping the parser's state every `EVERY` (128)
  lines, so an edit throws away only what follows it. 1 MB of TypeScript shows its first screen
  in ~25 ms and is coloured whole in ~2 s (`cargo test -p text --release budget -- --ignored`).
- **A line is a line**: a stretch spanning lines (a block comment) is cut at each break.

### Detecting a language

`notes::language::from_content` reads the first 64 KB of a text. **Every detectable language
scores itself, and the highest score wins**, with three weights:

| Weight      | Meaning                                  | Example                                   |
| ----------- | ---------------------------------------- | ----------------------------------------- |
| `SIGNATURE` | nothing else writes it                   | `<?php`, Rust's `println!`, `syntax = "proto3"` |
| `STRONG`    | strongly associated, sometimes shared    | a selector with a declaration (CSS)       |
| `WEAK`      | many languages write it                  | JavaScript's `=>`                         |

- ⚠️ **It can abstain.** Below `MIN_CONFIDENCE` (one weak marker), or on a **tie**, the answer is
  `txt`: a wrong guess colours the body, badges the card and files it under a facet, which costs
  more than none.
- **Most languages are chosen, not guessed**: of the 142, 76 are detectable (`detectable`, the
  `SCORERS` table). ⚠️ A language added to them is guessed **on a signature or not at all**
  (`signed`), so it can never tie an older one on a shared marker.
- A language that is another plus something (TSX over TypeScript, JSON-LD over JSON, a Vue
  template over HTML) adds to the other's score, so it wins once its own sign is there; but
  `score_typescript` does not inherit JavaScript's markers, nor `score_scss` CSS's, or every file
  would tie. A shebang names its interpreter.
- ⚠️ **`crates/engine/tests/corpus/` says whether a change is better or differently wrong**: one
  file per case (`<language>[-<variant>].txt`), asserted in bulk. Every detectable language has
  one, and each newer one a `txt-weak-<tag>.txt` holding only what it shares with others, which
  must stay plain text.

## Formatting a snippet with Prettier

« Format » (Shift+Alt+F) runs Prettier itself — the version `scripts/prettier.mjs` pins — on the
editor's draft, **in QuickJS** (D1); `golden/format` holds its answers byte for byte.
`text::format` holds all of it; the editor asks through `FormattingState`, on `compute`.

- **One host, started by the first format and kept** (`text::format::host`): a thread with one
  QuickJS runtime, `standalone.js` and nine plugins evaluated once, compiled in (2.4 MB, copied
  into `crates/text/prettier/` by `node scripts/prettier.mjs`). A host that cannot start answers
  every format `Failed`.
- **Only text crosses**: the draft, the caret and the options. The answer is `Formatted` (text,
  caret, changed lines), `Unchanged`, `Syntax` (line and column), `Fields` or `Failed` — never a
  panic. Prettier counts the caret in UTF-16 units, the editor in `char`s: converted both ways.
- **Every `{{…}}` is shielded** (`text::shield`): it becomes an identifier of its own length and
  comes back in order afterwards. One missing, copied or moved, and the answer is `Fields`:
  nothing is applied.
- **The snippet keeps its shape**: `endOfLine: 'auto'`, no final newline added where there was
  none.
- **Through the editor's history**: `Editor::replace_all` is one step, so Ctrl+Z undoes a format.
  The lines it changed are marked in the gutter until the next keystroke. An answer about a text
  typed over meanwhile is dropped.
- **The style is the library's** (`notes::prettier`, under `notes.prettier`), set from the
  button's chevron. Its indentation defaults to the Tab key's own level
  (`language::indent_unit`).
- **Formatting on save** (off by default): a changed body is written as typed, at once, then
  formatted over it (`notes::write_formatted`): an exit does not wait for Prettier. ⚠️ Only over
  the text that was formatted: an edit made meanwhile wins. A step of the same edit, so the
  revisions keep one body, not two.
- On a language Prettier does not read, the button stays drawn, disabled, its tooltip naming the
  language (`language::formatter`).
