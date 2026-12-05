# Architecture

How DevNotes is put together, and the rules to keep when you change it. To build and run it, see
[CONTRIBUTING](../../CONTRIBUTING.md).

DevNotes is **one Rust process**: an egui window over a core that owns the data. The window
never waits; the core does the work, on one database thread, and answers.

```mermaid
flowchart LR
  person(("person")) --> ui["<b>ui</b><br/>the egui window<br/>state · actions · widgets"]
  ui -- "ui::api → three queues" --> engine["<b>engine</b><br/>the core<br/>db thread · notes index"]
  engine --> disk[("library<br/>SQLite, sealed values,<br/>attachments")]
  engine -- "network queue" --> net(("HTTP, WebSocket"))
  engine -. "relaunched" .-> host["script host<br/>QuickJS"]
  ui --> platform["<b>platform</b><br/>tray · keys · dialogs<br/>clipboard · updater"]
```

## Where to look

| You want to…                                   | Read                                                                    |
| ---------------------------------------------- | ----------------------------------------------------------------------- |
| find your way around the crates                | [Overview](overview.md)                                                 |
| add a feature end to end                       | [Overview](overview.md), then [Backend and events](interface/backend.md) |
| call the core from a screen                    | [Backend and events](interface/backend.md)                              |
| change a screen, a widget or a key             | [Interface](interface/frame.md), [The window and its menus](interface/window.md) |
| change the schema or a query                   | [The core](core/engine.md)                                              |
| touch encryption, a library, a backup, an export | [Libraries](core/libraries.md)                                        |
| work on a kind of note                         | [Kinds of note](notes/kinds.md)                                         |
| work on the list, a card, the board            | [Cards and lists](notes/cards.md), [The board](notes/board.md)         |
| work on the editor, the trash, the tags        | [Editing notes](notes/editing.md)                                      |
| work on the HTTP client                        | [Requests](http/requests.md), [Environments and scripts](http/environments-and-scripts.md), [On screen](http/drawn.md) |
| add a tool                                     | [Tools](tools/tools.md)                                                 |
| ask the operating system something             | [The binary and the desktop](interface/desktop.md)                     |
| add a string, a colour, a size                 | [Language, accessibility and theming](interface/look.md)                |
| write a log line                               | [Logs](project/logs.md)                                                 |
| write a test or a journey                      | [Testing](project/testing.md)                                           |
| release, package, update                       | [Updates and releases](project/releasing.md)                            |
| change the website                             | [The website](project/website.md)                                       |
| know why something is the way it is            | [Decisions](decisions.md), D1 to D36                                    |

## The pages

**Start here** — [Overview](overview.md): the crates, feature-first, the application's names ·
[Decisions](decisions.md): what is decided, and stays so.

**The core** (`crates/engine`) — [The core](core/engine.md): the engine, its db thread, the notes
index, SQLite · [Libraries](core/libraries.md): encryption, the gate, several libraries,
preferences, backups, attachments, import and export.

**The interface** (`crates/ui`, `app`, `platform`) — [Interface](interface/frame.md): where a file
goes, state and actions, rendering, the keyboard, highlighting, Prettier ·
[Backend and events](interface/backend.md): the queues, the widget kit, errors, the service
functions · [The binary and the desktop](interface/desktop.md): one instance, the window, the tray,
the global keys, quitting · [The window and its menus](interface/window.md): title bar, palette,
preferences, shortcuts, help · [Look](interface/look.md): translations, accessibility, theme.

**Notes** — [Kinds](notes/kinds.md): snippet, Note, list, Calcul, Dessin ·
[Cards and lists](notes/cards.md): the canvas, a card, the editor beside it ·
[Editing](notes/editing.md): drafts, revisions, trash, bulk actions, fields, tags, attachments ·
[The board](notes/board.md): spaces, folders, the board.

**HTTP** — [Requests and answers](http/requests.md) ·
[Environments, code and scripts](http/environments-and-scripts.md) ·
[The area on screen](http/drawn.md).

**Tools** — [The tools](tools/tools.md) · [The identity tool](tools/identity.md) ·
[The JSON explorer](tools/json.md).

**The project** — [Logs](project/logs.md) · [Testing](project/testing.md) ·
[Updates and releases](project/releasing.md) · [The website](project/website.md).

The procedure of a release is [docs/releasing.md](../releasing.md); what a person reads is
[docs/content/](../content/).

## The rules that bite

1. **The core decides, the window draws.** Filtering, sorting, grouping, counting: Rust. The
   interface describes what was asked and draws what comes back (→ "Feature-first, not
   layer-first").
2. **The window never waits.** Every call goes `ui::api` → a queue → a `Pending` polled each frame
   (→ "The concurrency rules").
3. **One db thread, in order.** A write goes through `Engine::write` and says what it changed, or
   the index lies (→ "The notes index").
4. **Typed and answered is sealed** (→ "What is sealed, and what is not"); a passphrase is never in
   a `TextEdit`, a log or a commit.
5. **Writes are not optimistic**: persist, adopt the answer, bump the revision (→ "State between
   frames").
6. **No string in Rust, no literal in a screen**: words are translation keys, sizes and colours are
   theme tokens (→ "Theming").

## Reading and writing these pages

- **Each page opens on « In short »**, a few lines; the sections follow, short paragraphs, lists
  and tables.
- **A section is named by its heading, after an arrow** (→ "The concurrency rules"), never by a page
  and a line: a heading is unique across the pages. A name may stop where its heading goes on after
  a comma, a colon or a bracket, and may name the bold words that open a paragraph.
- **`scripts/architecture-links.mjs` checks every such name** in the repository, and every link
  between the pages; CI runs it with the script tests (`node --test "scripts/*.test.mjs"`). A
  heading renamed is a reference broken: the check names every one to repoint.
- **A new section goes on the page of its area**, under a heading no other page has. A page past
  ~600 lines is split; a new page gets its line above. A decision is written in
  [Decisions](decisions.md) before the code changes.
- **These pages say what is, not how it came to be**: no issue numbers, no « used to ». A rejected
  approach is worth a line when it would otherwise be tried again.
