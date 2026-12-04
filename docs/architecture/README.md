# Architecture

How DevNotes is put together, and the conventions to follow when extending it.
For build/run instructions see [CONTRIBUTING](../../CONTRIBUTING.md).

## The pages

| Page                                                                     | What it holds                                                                                                                             | Read it before changing                    |
| ------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------ |
| [Overview](overview.md)                                                  | the crates, the source tree, a feature laid out across them                                                                               | a crate, a module, where a feature goes    |
| [Decisions](decisions.md)                                                | D1 onwards, in force                                                                                                                      | anything a decision names                  |
| [Interface (egui)](interface/frame.md)                                         | where a file goes, no router, drawing, state and actions, the editing core, rendering, the keyboard, highlighting, Prettier               | a screen, a widget, a key                  |
| [Backend and events](interface/backend.md)                                         | `ui::api`, the three queues, a frame and its actions, the notifiers, the widget kit, errors, the language, service functions, validation  | a call to the core, a service function     |
| [Kinds of note](notes/kinds.md)                                          | snippet, Note, todo list, Calcul sheet, Dessin                                                                                            | what a kind stores or shows                |
| [Cards and lists](notes/cards.md)                                        | the notes' state, sections, a card and its menu, the header row, the canvas and its keyboard                                              | the canvas or a card                       |
| [Editing notes](notes/editing.md)                                        | the editor, creation, revisions, the trash and undo, bulk actions, reordering, `{{fields}}`, tags, attachments                            | the editor, an operation on notes          |
| [Spaces, folders and the board](notes/board.md)                 | the library rail, the space switcher, folders, the board, descending into a folder                                                        | the rail, a folder, the board              |
| [HTTP: requests and their answers](http/requests.md)                     | the rail, a request's tab, sending and the answer, history, GraphQL, WebSocket, the cookie jar, collections on the disk                   | a request or its answer                    |
| [HTTP: environments, code and scripts](http/environments-and-scripts.md) | environments and globals, variables, generated code, request scripts                                                                      | a variable, a script, a code target        |
| [HTTP: the area on screen](http/drawn.md)                                | how the HTTP area is drawn, leaving with requests not saved                                                                               | the HTTP area's layout                     |
| [Tools](tools/tools.md)                                                        | the tools' contract, the JSON explorer and visualiser                                                                                     | a tool                                     |
| [The window and its menus](interface/window.md)                                    | the title bar, the chrome, motion, the theme, the palette, « Fichier », preferences, shortcuts, help, the first launch, the update prompt | anything around the areas                  |
| [Libraries](core/libraries.md)                                                | encryption at rest and the gate, several libraries, the two preference scopes, the copies, attachments, import and export                 | the vault, a library, a backup, a transfer |
| [The core](core/engine.md)                                                    | the engine and its binary, the notes index, persistence, the shared services                                                              | the engine, the schema, the index          |
| [Language, accessibility and theming](interface/look.md)     | translations, the accessibility floor, the theme tokens                                                                                   | a string, a colour, a size                 |
| [Updates and releases](project/releasing.md)                                     | the updater, the release workflow, the release binary, how far back an upgrade reaches                                                    | a release, a package, the updater          |
| [Logs](project/logs.md)                                                          | the three outputs and their levels, what a line may say, `DEVNOTES_LOG`                                                                   | a log line, a level                        |
| [Testing](project/testing.md)                                                    | benchmarks and their figures, the Rust tests, the interface tests, the journeys                                                           | a test, a benchmark                        |
| [The website](project/website.md)                                                | devnotes.fr, its pages and how it is published                                                                                            | the site                                   |

The procedure of a release is [docs/releasing.md](../releasing.md); what the person reads is
[docs/content/](../content).

## How to read them

A section is named by its heading, after an arrow (→ "The concurrency rules"), never by a page
and a line: a heading is unique across these pages, so its name finds it wherever it stands. A
name may stop where its heading goes on after a comma, a colon or a bracket (→ "A card is two
layers"), and may name the bold words that open a paragraph (→ "Closing is not quitting").

`scripts/architecture-links.mjs` reads every such name in the repository — Markdown, Rust, TOML,
YAML and the scripts — and every relative link into or between these pages, and fails when one
finds nothing or more than one section. CI runs it with the other script tests
(`node --test "scripts/*.test.mjs"`).

## Where a new section goes

On the page of its area, beside the sections it leans on, under a heading no other page has. A
page past ~600 lines is split into a folder of its own, as `notes/` and `http/` are. A new page
opens with its title, a line on what it covers and a link home, and gets its row above. A
heading renamed is a reference broken: the check names every one to repoint. A decision is
written in [Decisions](decisions.md) before the code changes.
