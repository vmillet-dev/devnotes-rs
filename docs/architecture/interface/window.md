# The window and its menus

What surrounds the areas: the title bar, the toasts, motion and the theme toggle, the palette,
the File menu, the preferences, the shortcuts, the About menu, the first launch and the update
prompt. [Home](../README.md)

**In short**

- The window draws its own title bar on every system but macOS (D34).
- What was done and what failed are toasts in the bottom right corner, above every modal.
- One palette (`Ctrl+Alt+P`) finds notes, requests, tools and spaces, and runs commands.
- Preferences edit a draft; only theme and density preview before « Apply ».
- Fifteen keys can be moved: three global, eleven on the canvas, one for the rail.

## The title bar, and the toasts

`ui::titlebar` is the window's title bar, the same on every system (D34): 38 px on `bg-0`,
the menus on the left, the application's name centred, the theme toggle on the right, then the
window's controls (`titlebar::window`). What was just done takes the name's place a while.

- **The controls** — minimise, maximise or restore (named for what it does), close — are flat
  cells 46 px wide, `bg-2` under the pointer, the close `red-fill`. The close sends
  `ViewportCommand::Close`, which comes back as the system's close event, so one path decides
  (the tray, the requests left unsaved; → "Closing is not quitting").
- **Moving and resizing are handed to the system** (`StartDrag`, `BeginResize`), which snaps and
  tiles the window as any other: the bar's empty space moves it and a double click maximises; a
  4 px band along the edges (8 px squares at the corners) resizes it.
- ⚠️ The controls and the edges are drawn above every modal (`Order::Tooltip`): a dialog open
  does not hold the window. Each edge is an area of its own, or one covering the window would
  take the pointer from everything under it.
- **macOS** keeps its three buttons: the content runs under a transparent title bar, the bar
  keeps 78 px at its left end for them, and the system's frame resizes. `crates/app`'s
  `own_title_bar` sets the window up for either.
- While another window has the focus, the bar is drawn at half its opacity.
- **The area switch** (`titlebar::area_switch`) heads each area's rail and comes to the bar,
  icons alone, only while the rail is put away. It is drawn once a library is open.
- **The theme toggle** switches between light and dark, never through « system »: a click on
  « system » would usually change nothing on screen. It reads what is **on screen**, writes the
  explicit opposite as the preferences do, and its icon and label name the action (a moon on a
  light screen).

**The toasts** (`banners::toasts`) stack in the bottom right corner, above every modal and clear
of the undo bar, the latest on top:

| Kind     | From                       | Colour, announced    | Goes                                                              |
| -------- | -------------------------- | -------------------- | ----------------------------------------------------------------- |
| a report | `StatusNotifier`           | green, politely      | by its cross, or after `motion::REPORT` (6 s) away from the pointer |
| a failure| `ErrorNotifier`            | red, assertively     | by its cross only; the same failure shown once                    |

Past `notices::KEPT` of a kind, the oldest makes room.

## Motion

`ui::theme::motion` holds every duration, and nothing else in the interface writes one:

| Constant         | Seconds | For                                                                |
| ---------------- | ------- | ------------------------------------------------------------------ |
| `FAST`           | 0.12    | what follows the pointer: a hover fill, a chip, egui's animations  |
| `TURN`           | 0.8     | a spinner's turn, the one motion that lasts                        |
| `MARK`           | 2       | how long a mark left by an action takes to fade (the HTTP rail)    |
| `REPORT`         | 6       | how long a report stays                                            |
| `TYPING`, `TYPING_HEAVY` | 0.15, 0.25 | how long a search or a live tool waits after the last key |
| `LAYOUT_SAVE`    | 0.4     | how long the board waits before it saves a layout                  |

⚠️ **One switch stops all of it**: `motion::set_reduced`, set from the system's preference
(`platform::motion::system_prefers_reduced`: the registry under Windows, `gsettings` under
GNOME). It sets egui's animation time to zero and cuts every fade, so motion added later is cut
without being named. A mark stays; only its fade goes.

## The palette

`Ctrl+Alt+P` reveals the window and opens `ui::palette` over whichever area is on screen
(`state::palette`). It finds **notes, requests, tools and spaces**, and runs commands.

- **Two actions**: `Global::Palette` when the window was not in front (another application had
  the keyboard, or the tray asked), `Global::PaletteHere` when it was. Only over another
  application does a copy put the window away again.
- **It searches every space and ignores the canvas's filters**: a snippet recalled is rarely in
  the space on screen. It keeps its own state, so the canvas behind does not change.
- **What the core answers**: the notes from `query_notes` asked `ranked` (by how the title
  answers what is typed — all of it, its start, a word's start, anywhere — then the body, tags
  or source, the last edit breaking ties); the requests from `search_http_requests`, ranked in
  Rust. The tools, the spaces and the commands are matched in the interface, which knows their
  translated words, by the same order.
- **The groups** come in a fixed order — notes, requests, tools, spaces — with a heading and a
  count only when more than one kind answers, sharing the screen (`palette::options`). An empty
  field lists a few recent things of each kind and the prefixes.
- **Prefixes become chips**: `@` chooses where to search (`state::palette::SCOPES`, and a space for its
  notes), `#` lists the tags with their counts, `>` lists the commands (`palette::commands`: new
  notes of each kind, a new request, a new folder, an area, the preferences, the shortcut sheet —
  each naming its key from the table that binds it). Tab or Enter turns a choice into a chip; ⌫
  in an empty field removes the last.
- **Enter opens** — the note, the request in its tab, the tool, the space — runs a command, or
  creates the note named after what was typed from the « create » row, which comes **after** the
  results. A snippet with fields goes through the fill form first, drawn in front of the palette.
- ⚠️ **A click on a row opens; it never copies.** Copying may hide the window, and a window that
  vanishes on a click reads as a crash. A note's row has a copy control of its own, like
  `Ctrl+C`.
- ⚠️ **A copy over another application is acknowledged by the desktop** (`platform::notify`),
  since the window is what the gesture takes away. It is never load-bearing: what it says has
  already happened.
- **The field keeps the focus from start to finish**: the arrows move a highlight, so there is one
  current row, which Enter or a click opens. ⚠️ **Tab is an arrow here**, except on a chip a
  prefix offers, which it chooses.

## The File menu

`titlebar::file_menu`, there only while a library is open: import, export (the library, a
space, the selection), « copy the selection as Markdown », the libraries, the preferences and
« Quit ». An entry with nothing to act on stays, muted.

**One transfer at a time** (`state::transfer`). Its stages say where it stands: counted before
any dialog, placed, protected, written; picked, probed, unlocked, read. The file dialogs run on
the pool. The passphrase prompt follows the stage and stays up, working, while the key is
derived; a refused phrase comes back to it. The phrase reaches the state through the prompt's
view, never through an `Action` (→ "Import, export and copying out").

The trash and the tag manager are **not** here: they are views on the notes, in the notes'
header and at the end of the tag rail.

## Preferences

« Preferences… » opens `titlebar::preferences`: a rail of pages, the page chosen, and Cancel /
Apply / OK under them.

| Page        | Holds                                                                                          |
| ----------- | ---------------------------------------------------------------------------------------------- |
| General     | the look (theme, density, language), the behaviour (tray, autostart, quick paste, the editor), what it says (copy confirmation, update notices) |
| Shortcuts   | the fifteen keys that can be moved, and who holds the global ones under Wayland                 |
| Security    | the passphrase and its change, the copies at launch: ⚠️ on **one** page, since the copies are wrapped under the phrase too |
| Variables   | the global `{{field}}` values: corpus data, under the same footer all the same                 |

- **The controls edit `SettingsDraft`** (`services::settings`); Apply or OK writes it through.
  ⚠️ It stages **both paths a preference takes**, a setting and a key binding, or OK would mean
  two things on two pages.
- **Only the theme and the density show while they are chosen** — nobody picks a theme without
  seeing it. ⚠️ A preview is not a write: Cancel clears it with nothing to roll back.
- ⚠️ **The desktop reads the applied settings, never the draft**: the global keys
  (`services::global_keys`), the tray, the autostart (`services::autostart`) change only on a
  button. Autostart reads the system first and the preference follows: an entry removed from the
  task manager unticks the box.
- ⚠️ **Closing with changes not applied says so**: the footer swaps its buttons for a sentence
  counting them and two answers, « Close without applying » and « Apply and close ».
- **A setting is one key**, never one serialised object, so a setting added later cannot make an
  older file unreadable.
- The tray's switches carry a note of their own where the desktop shows no icon
  (`AppState::tray_shown`): the window hides all the same, and a second launch brings it back.

## Shortcuts: two vocabularies, two storage paths

Fifteen actions can be moved (`services::shortcuts::every`): the three **global** keys taken
from the whole machine, the eleven **canvas** keys, and the rail's. Everything else on the sheet
is fixed — the arrows, Escape, Tab, the clicks.

| Scope  | Stored under                 | Reads                                                 | May be bare | Why                                                                              |
| ------ | ---------------------------- | ----------------------------------------------------- | ----------- | -------------------------------------------------------------------------------- |
| global | `<id>Shortcut`               | the **printed** character; the **position** on macOS  | no          | the system hears the layout's key; a bare key would be swallowed everywhere      |
| canvas | `shortcut.<id>`              | the **printed** character                             | yes         | read off the keycap by someone looking at this window                            |
| areas  | `shortcut.<id>`              | the printed character                                 | no          | it acts in the three areas                                                       |

- **A `Rebindable` carries its own fallback**: only keys moved are stored, so there is no
  second place to add a key to. `Bindings` reads both paths as one table, which is what lets the
  panel say when a global key and a canvas key collide.
- **A key is captured, not typed** (`services::shortcuts::capture`): a modifier alone is a
  combination still being typed, Tab goes on, a first Escape stops listening. A global key is
  read as `platform::shortcuts::BY_POSITION` says the system hears it. ⚠️ On AZERTY the position
  `KeyA` is the key labelled `Q`; macOS names a key by its QWERTY place (naming it by the
  layout's character needs a system call, D7).
- **A refusal is a reason** (`Refused`: `NeedsModifier`, `Reserved`, `Unknown`, `Taken { by }`),
  turned into the sentence under the field. `conflicts` reports what a refusal cannot prevent: a file edited by hand, a
  shipped default landing on a key someone took.
- The sheet (About → Keyboard shortcuts, `services::shortcut_sheet`) shows every row that can be
  moved with the key **really bound**.

## The About menu

`titlebar::about_menu` reads nothing of the library, so it is there at the gate too. It opens one
panel at a time (`Panel`):

- **What's new** — `CHANGELOG.md`, compiled in (`include_str!`, `engine::changelog`) and parsed
  **in Rust** into releases, categories and entries of typed runs (plain, strong, code), drawn
  without a Markdown renderer. The grammar is thin — `## ` a release, `### ` a category, `- ` an
  entry, an indented line continues it, `**` and a backtick paired on one line — and a shipped
  file that no longer parses fails a test. The trailing `(#123)` is dropped when read. The
  sections for the site and the documentation are left out (`NOT_IN_THE_APP`). Not translated:
  one changelog, written once.
- **Documentation** — the pages of `docs/content`, compiled in (`engine::docs`): their list, a
  search answered by the core, and the page drawn block by block (`about_menu::docs`). A key
  combination is drawn as it is **really bound**. An empty canvas and an empty board open the page
  that explains them.
- **Keyboard shortcuts** — the read-only sheet, every key by where it is live.
- **About** — the application, its version and its author (`about_menu::card`).

## The first launch

A new library opens on **samples** (`services::samples`): a space, two folders and six notes, one
feature each — a pinned welcome Note, a shell snippet with `{{fields}}`, a JSON snippet to open as
a graph, a Note with tasks and a table, a todo list with a deadline and a priority (left loose on
purpose), and a TypeScript line for Prettier. They are ordinary notes, made to be edited or
trashed. A virgin library has no space, and a note needs one: without the samples, « New note »
would do nothing.

- **The texts come from the interface**, translated in the language the application opens in;
  the two snippet bodies are code and data, never translated (a translation would read their
  `{{fields}}` as its own parameters).
- **The core writes them in one transaction** (`seed_samples`): the space, its folders (named by
  index, having no id yet) and the notes, each stamped a millisecond apart so the board's and the
  canvas's orders never fall back on a random id. It answers the space, which is selected.
- ⚠️ **Two guards decide a first launch**: the library's mark `notes.samplesSeeded`, and no space
  at all, counted in the same db job as the seeding. Either alone would re-seed a library whose
  preferences went missing, or one whose last space was deleted. A library with a space and no
  mark is marked, so the check stops.

## The update prompt shows the release's notes

`banners::update_prompt` offers a new version found by `services::updates` (→ "Application
updates"). Nothing installs without an explicit gesture.

- **The notes are the manifest's**: `scripts/release-notes.mjs extract` writes the prompt's part
  of the section (`--prompt-out`) — the summary, additions, changes, fixes, removals and security
  (`SECTIONS`) — and the core parses it with the changelog's grammar
  (`changelog::model::parse_section`). A release with nothing left to show says so in one line.
- **Shown open, in a block of fixed height** that scrolls: the dialog's geometry does not depend
  on a two-line release against a forty-line one, and « Install now » stays under the pointer.
- Once installing starts, it cannot be dismissed: files are being replaced.
- Not translated, like « What's new ».
