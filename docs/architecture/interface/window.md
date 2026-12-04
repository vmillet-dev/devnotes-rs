# The window and its menus

What surrounds the areas: the title bar and its bands, the chrome, motion, the theme, the palette, the « Fichier » menu, preferences, shortcuts, help, the first launch and the update prompt. [Home](../README.md)

## The title bar, and the two bands under it

The window has no decorations from the system (D34): `ui::titlebar` is its title bar, the same
on every system, 38 px on `bg-0`: the menus on the left, the application's name centred on the
window, the theme toggle on the right, then the window's controls (`titlebar::window`) —
minimise, maximise or restore (named for what it does), close — flat cells the bar's height,
46 px wide, `bg-2` under the pointer and the close `red-fill`. They ask what the system's buttons
did: the close sends `ViewportCommand::Close`, which comes back as the close button's event, so
`close_asked` decides as before (the tray, the requests left unsaved), and the minimise goes
through `follow_the_minimize`. The bar's empty space, allocated before what is drawn on it, moves
the window on a press that moves (`StartDrag`) and maximises or restores it on a double click; a
band of 4 px along the edges, 8 px squares at the corners, resizes it from the press on
(`BeginResize`, the cursor saying which way) unless it fills the screen. Moving and resizing are
handed to the system, which snaps and tiles the window as any other. ⚠️ The controls and the
edges are drawn in areas of their own above every modal (`Order::Tooltip`), as the system's frame
was: a dialog open does not hold the window. Each edge is an area: one covering the window would
take the pointer from everything under it. While another window has the focus, the bar is drawn
at half its opacity. **macOS** keeps its three buttons: the content runs under a transparent
title bar (`with_fullsize_content_view`), the system draws them over the bar's left end, which
keeps 78 px for them, and its frame resizes; the bar's empty space still moves the window there.
`crates/app`'s `own_title_bar` sets the window up for either. The area switch (`titlebar::area_switch`) heads each area's rail, three columns of an
icon over its name, and comes to the bar, icons alone, only while the rail is put away: nothing
else then leads to the other areas. It is drawn only once the library is open — every area acts
on it. Its options are named for the screen reader and the tooltip (`area-option-notes`, `-tools`,
`-http`), in the order of `Ctrl+1/2/3`, which `keys::APPLICATION` reads by position. The toggle
names what it switches **to**, its icon and its label alike, and writes the appearance like the
preferences panel does. Until the screens arrive, an area is an empty room addressed
`area-notes`, `area-tools` or `area-http`.

`ui::banners::toasts` stacks in the bottom right corner, above every modal and clear of the undo
bar, what was done and what failed, each whole on as many lines as it takes, the latest on top. The
`StatusNotifier`'s reports (green, announced politely, `status-toast`) go by their X or after
`motion::REPORT` seconds, counted while the pointer is away from them (`DismissStatus`). The
`ErrorNotifier`'s failures (red, announced assertively, `error-banner`) stand under them until
their X is pressed (`DismissError`), the same one once. Past `notices::KEPT` of a kind the oldest
makes room.

## Nothing wears the operating system's chrome, except one popup

The application draws every one of its own surfaces, and then **eight** controls came from
the operating system and brought its chrome with them: a different border, a different
radius, a different arrow, a different focus ring and, on Windows, a different font.

Two of them were worse than a mismatch — the selection bar's "Déplacer vers" and "Ranger
dans" were a `<select>` doing a **command's** job, resetting their own value to `''` after
every `change`. A screen reader announced a combobox whose current value was "Ranger dans",
and a keyboard user got a listbox where the rest of the application gives a menu.

**`shared/controls/choice-menu/` replaced seven of the eight**, on the existing menu
directives: the two selection-bar commands, the editor's language, the editor's space and
folder, the space editor's refuge and the preferences' language. ⚠️ `naming` is what tells the
two shapes apart — `'value'` names what is chosen and refuses to re-emit it, `'label'` names
what the control _does_ and has no current value at all. It lives in `shared/` because it
crosses areas of the screen — the notes, the preferences and the unlock screen — and injects
nothing but its own host directive. It is the one menu that **swallows Escape**: it is used
inside dialogs, where the next listener up is the dialog's own.

**A long list opens on a filter field** (from `FILTER_FROM`, nine entries, or `filterable`):
the panel becomes the ARIA select-only combobox with a filter — the focus stays in the field,
the arrows walk the entries through `aria-activedescendant`, Enter takes the walked one, and
Escape clears the filter before it closes the menu. Matching folds case and accents
(`core/utils/fold.util.ts`) and reads an option's `hint` too: the formats show « PY » and match
« python ». ⚠️ What the list shows is read back from the rendered entries: an entry named by a
key matches on its translation, which only the template's pipe knows, and `shared/` injects no
service to translate it.

**Three options get a segmented control instead** (`shared/controls/segmented-choice/`):
Thème and Densité. Hiding two of three choices behind a click buys nothing, and
`role="radiogroup"` is what says exactly one of them is chosen at all times.

⚠️ **The date input stays native, deliberately.** An `<input type="date">` brings a
calendar, a localised format and keyboard entry that a hand-rolled picker has to earn back —
so its **box** is the application's and only its popup is the system's. Its picker icon is
painted by the engine and follows `color-scheme`, which `:root` sets per theme; the invert
filter is therefore dark-only, and it lives in `styles.scss` rather than in the editor's own
stylesheet because the rule has to open on `:root`, which emulated encapsulation rewrites
into a form that never matches `<html>`.

## Motion, and the one block that stops it

There were **four** `transition` declarations in the whole of `src/`, across roughly 225
style rules, and three of them had already drifted to three different durations. Nothing on
a card's hover moved, no menu or dialog opened, no transient bar arrived — every state
change was a hard cut. That is not a defect; it is the difference a reader registers between
"quick" and "finished".

**Two durations, and they are variables.** `--motion-fast` (120ms) is what follows the
pointer — hover fills, chip states, the card's action pill. `--motion` (160ms) is what
**enters**: a menu, a dialog, the selection bar, the undo banner, the status toast.

**One motion lasts: the spinner's turn** (`--motion-turn`, the `turn` keyframes, `app-spinner`
in `shared/spinner/`), shown while something is waited for — a request on its way, a socket
connecting. One shared piece, sized by `--spinner-size` and coloured by the text. The
reduced-motion block below stops it without naming it; what says "alive" then is whatever
ticks beside it.

**One mark fades** (`--motion-mark`, 2000ms): what a keyboard move leaves on a row of the HTTP
rail and on what now holds it. It is a colour coming down to a style that is already the mark,
on two rows, not a motion — the reduced-motion block cuts the fade and leaves the mark.

⚠️ **`transform` and `opacity` only.** A transition on `height`, `width` or a colour over
a list of cards is what makes a canvas feel heavy, and this canvas renders every note with
no virtualisation. `@mixin eases` therefore names its properties and never takes `all`.

⚠️ **An animation, not a transition, for what arrives.** Menus, dialogs and the bars are
`@if`-rendered: there is no previous state to transition _from_, because the element did
not exist a frame ago. `@mixin enters` picks one of three shared `@keyframes`
(`enter-rise`, `enter-lift`, `enter-fade`), which live in `styles.scss` because keyframe
names are global whatever the component encapsulation says.

⚠️ **`prefers-reduced-motion` is one block, and it has to stay the only one.** It reduces
every duration and every animation without naming any of them, which is the whole reason
the durations are variables and the entrances are three shared keyframes: motion added
later is turned off by it for free. `scripts/motion.test.mjs` holds all three rules
against the shipped stylesheets — no duration written out in a component, no
`transition: all`, and exactly one reduced-motion block.

⚠️ The card's action pill keeps its entrance to **opacity**. `note-card.component.spec.ts`
and two e2e scenarios read its box while it is at `opacity: 0`, which works because opacity
does not affect layout; a `transform` there would move what they measure. And ⚠️ its
`opacity` pair has to stay **after** `unstyled-control` wherever it is written — that mixin
expands to `all: unset`, which resets both.

## The theme is one gesture

The theme is a choice made more than once, so besides its row behind File → Préférences →
Apparence it has a control in the titlebar, and that control is a **toggle between light and
dark** rather than a cycle through the three `THEME_CHOICES`: a click on "system" usually
changes nothing on screen, the one thing a click there is expected to do. Following the
system is chosen in the panel, which keeps its three rows.

The language has no control there: it is chosen once, in the panel. Nor does the titlebar
draw window controls; the native frame has its own.

⚠️ The control reads `resolvedTheme`, **what is on screen**, not the setting: on "system" it
shows what the machine resolved, and a press writes the explicit opposite. It writes
`SettingsStore.theme`, the **same signal** the panel writes, so the two cannot disagree.
⚠️ Icon and label both name the **action** — a moon on a light screen, "Passer au thème
sombre" — the convention a toggle follows. An icon rather than a word: a label would be
the widest thing in a bar whose middle is the application's name.

## The palette

`Ctrl+Alt+P` — the one shortcut — reveals the window and posts an action; `ui::palette`, drawn
over whichever area is on screen, opens with `state::palette`.
It finds **notes, HTTP requests, tools and spaces**, and runs commands. Rust says which action
it was: `palette` when the window was not in front (another application had the keyboard, or the
tray asked), `palette-here` when it was. Only over another application does copying a note put
the window away again; in front, the palette just closes and `StatusNotifier` says what was
copied.

It searches **every space and ignores the canvas filters**: when you recall a snippet you do not
remember which space you filed it in. It keeps its own state rather than reusing the canvas's
query, whose search would otherwise change what the canvas shows behind it.

**What the core answers, and what the interface reads.** The notes come from `query_notes` asked
`ranked`: by how the title answers what is typed — all of it, its start, the start of a word,
anywhere — then a match in the body, the tags or the context, the last edit breaking ties
(`view::rank_notes`); by date alone, `psql` opened a note holding it in its body. The
requests come from `search_http_requests`, which ranks them in Rust (`http::search`): a name
starting with what is typed, then a word of the name, then the name, the URL as typed — read from each
sealed document — and the collection › folders; nothing typed lists the requests edited last.
The tools, the spaces and the commands are matched in the interface, as the tools' home matches
its catalogue: their words are translations, which Rust does not know. The tools and the spaces
are ranked there by the same order, on their name (by name), before the cap of each
kind: « json » kept « Diff » and « JWT » and cut the tool named JSON. The groups come in a
fixed order — notes, requests, tools, spaces — each with its heading and count when more than
one answers, and share the screen (`palette::options`: five notes and three of the others,
eight for a kind alone). An empty field lists a few recent things of each kind and a line naming
the prefixes.

**Prefixes become chips.** `@` lists where to search — `@notes`, `@outils`, `@requêtes`,
`@espaces`, in either language whatever the one on screen, and `@<space>` for a space's notes —
and Tab or Enter turns the choice into a chip in the field. Kinds add up; a space or a tag
narrows to notes; a second space takes the place of the first; ⌫ in an empty field removes the
last chip. `#` lists the tags with how many notes carry each. `>` lists the commands
(`palette::commands`): a new snippet, Note or todo list (their keys read from the bindings, so a
rebound key shows as bound), a new request, a new folder in the space open (asked by the folder
prompt), an area (its keys from `keys::APPLICATION`), the preferences and the shortcut sheet.

**Each kind has its mark**, in one column so that the titles align: a note's kind icon and a
snippet's format, a
request's method in its hue, a tool's category icon in its hue, a space's dot — the switcher's: a space has no colour of
its own — and `>`. The highlighted row says what Enter does in place of its context, and so
does the line under the list.

**Enter opens**: the note in the notes, the request in its tab (the tabs left open last time
restored first, so it is the one in front), the tool, the space; it runs a command and creates
the note named after what was typed from the « créer une note » row, which comes **after** the
results while notes are searched. What each kind does is an `Action` the palette pushes; the
state it reaches is the area's.

A snippet with fields goes through the fill form first — copying `psql -h {{host}}` verbatim
gives an unusable command. The form (`notes::overlays::placeholder_form`, which the notes' own
copy uses too) is drawn **in front of** the palette, on the rung above it.

⚠️ **A click on a row opens; it does not copy.** Copying may hide the window, and a window that
disappears on a click reads as the application crashing. The paste path has a control of its
own beside a note's row (which copies, like `Ctrl+C`). The keyboard is untouched: it is the fast
path and the muscle memory is the feature.

⚠️ **A copy over another application is acknowledged on the desktop, not in the window**, because
the window is what the gesture takes away: the palette copies, closes, hides the window, and only
then asks `platform::notify` to say which note it took. Without a word from the desktop the window
simply vanished, and it read as the application crashing on a copy that had in fact worked.
`platform::notify` is **never load-bearing**: what it says has already happened, so a refused
permission or a desktop that drops the toast change nothing. Its words come translated from the
interface: the platform crate holds no user-visible string.

The palette is an overlay in the main window rather than a second window: the window is already
warm behind the global shortcut.

**The field keeps the focus from start to finish**: the arrows move a highlight, not the focus,
which would lose the query being typed — one current row, which Enter or a click opens, and
which the screen reader is told of. ⚠️ **Tab is an arrow here** — except on a chip `@` or `#`
offers, which it chooses —, so the field is the only stop in the panel: two notions of « the
current row », one of them invisible, was a bug the reference had to fix twice.

## The "Fichier" menu, and where the rest lives

The titlebar carries a **File menu** next to "À propos" — the convention of a desktop
application. It holds import, export, "copy the selection as Markdown", the preferences and
quitting.

**The menu owns its entries**: `titlebar/file_menu.rs` lists them in the order on screen, and an
entry with nothing to act on stays, muted: "Exporter la sélection" follows what is checked at
that instant. The menu exists only while a library is open, every entry acting on it.

**One operation at a time, in `state/transfer.rs`.** Its stages say where it stands: counted
before any dialog, placed, protected, written; picked, probed, unlocked, read. The file dialogs
block until answered, so they run on the pool. The passphrase prompt follows the stage and stays
up, working, while the key is derived; a refused phrase comes back to it rather than failing the
import. The phrase reaches `AppState::apply` through the bar's view, never through an `Action`.

There used to be a contribution registry here — three of them, in fact, one per extension
point — so the chrome could stay ignorant of a feature it might not have. That indirection had
exactly one purpose, a second tool, and [#23](https://github.com/vmillet-dev/devnotes-rs/issues/23)
decided there would not be one. With a single feature it protected nothing and cost a real
detour: reading what a menu entry did meant opening the notes page. They are gone.

Two things deliberately did **not** go in that menu, because they are views on the notes and
not operations on a file:

- **The trash** sits next to the quick filters in the notes topbar — it is one more way of
  looking at the notes.
- **Tag management** sits at the end of the tag rail, which is exactly what it acts on. The
  rail disappears when no tag exists, and so does the button: there is nothing to manage.

## Preferences

"Préférences…" opens `titlebar/preferences/`: a rail of pages on the left, the chosen page on the
right, and Annuler / Appliquer / OK at the bottom. The draft is the bar's view: the controls edit
it where they are drawn, and `AppState` adopts it on a button. Autostart and the tray's two
switches are stored and read by nothing until the platform phase.

**Appliquer, Annuler, OK — and a draft under them.** Every control used to write straight
into `SettingsStore`, which was written down as a decision rather than an oversight. The
counter-argument turned out to be stronger: a shortcut is _captured_, not typed, so a
half-entered one was registered with the operating system for as long as it took to
finish; a theme flipped under the cursor; and there was no way back from a change other
than remembering what it was.

So the panel edits `SettingsDraft` (`ui/src/services/settings.rs`), and Appliquer or OK
writes it through. ⚠️ It stages **both paths a preference can take**, because the panel
edits both: a setting, and a shortcut binding. A draft covering only the first
would make OK mean two different things on two pages.

**A setting is one line.** `SettingsStore.setting(key, codec)` builds the signal, its restore
step and its write-through together, and `SETTINGS_KEYS` is derived from `keyof AppSettings`
(`devnotes.${key}`). Adding a setting is a field on `AppSettings` plus that line; one key per
setting, never one serialised object, so a setting added later cannot make an older file
unreadable.

⚠️ **The three services that push to the native side read `SettingsStore`, never the
draft.** That is the point of the layer: nothing reaches `set_global_shortcuts`,
`set_window_behavior` or the autostart plugin until the button is pressed.

**What "immediately" was buying is kept where it means something.** The theme and the
density show on screen while they are being chosen — nobody picks a theme without seeing
it — through `SettingsStore.preview`, which feeds `shownTheme` / `shownDensity` and
therefore the `data-theme` / `data-density` attributes. ⚠️ A preview is **not** a write:
nothing reaches `preferences.json`, and Annuler clears it with nothing to roll back.
Everything else waits for the button, because nothing else has a preview that means
anything.

⚠️ **Closing with unapplied changes has to say so**, or Escape and the backdrop become a
silent Annuler — the one outcome nobody would have chosen on purpose. Neither produces a
click, so the footer swaps its buttons for a sentence naming how many changes are waiting
and two answers: "Fermer sans appliquer" and "Appliquer et fermer". Every way out of the
panel passes through `finish()` after an apply or a cancel, so the draft is always empty
when it reopens.

⚠️ **The variables page is corpus data, and it is under the same footer anyway.**
`VariablesStore` writes through the IPC bridge rather than through `PreferencesService`,
so the draft does not hold it — `SettingsDialogComponent` does, reading
`VariablesStore.isDirty()` beside `SettingsDraftStore.isDirty()` and committing both.
A panel where one page wrote on blur and three waited for a button would be worse than
either rule on its own. The store's `load()` refuses to run over edits in hand, because
the page is recreated every time the rail changes section.

⚠️ **One rule, two readers.** `refuseBinding` and `conflictsAmong` (in
`shortcut-bindings.store.ts`) take a `BindingReader`, so the store answers from what is
stored and the draft from what is staged. A check living in only one of them would let
the panel offer a key the store is about to refuse.

**The pages are a list in the panel**: "Général", "Raccourcis", "Sécurité" and "Variables",
each in its own folder beside the dialog, rendered through `NgComponentOutlet` so the rail
stays one loop over one array. The order on screen is the order of the list.

The split is the shape of the subject rather than of the file it came from. "Général" keeps
what the application looks like and how it behaves; the keys moved out because there are
eleven of them and they needed room; and "Sécurité" holds the two things that decide who can
read the library — the passphrase that unwraps its key, and whether a copy is taken at launch.
⚠️ Those two belong on **one** page: the copies are wrapped under the phrase too, so a page
carrying only one of them would let someone change the phrase without meeting what the change
reaches.

⚠️ Each page's stylesheet is `@include settings-page;` and its own extras. A component's SCSS
is out of reach of its neighbours, so the groups, their titles and the four things a row is
made of live in a mixin — otherwise the three pages would carry the same thirty lines three
times, which is also what the duplication gate would have said.

`SettingsStore` holds one signal per setting — the interface language, the theme, the density,
the tray behaviour, the three global accelerators — backed by `PreferencesService`: one key per
setting, not one serialised object, so a setting added later cannot make a file written by the
previous version unreadable. `restore()` runs from the app initializer, after
`PreferencesService.hydrate()` and before the first render.

**Three services read those signals and push them to the native side**, rather than the store
reaching for the IPC itself — a preferences store has to stay readable outside Tauri:

| Service                  | Effect                                         | Native side                         |
| ------------------------ | ---------------------------------------------- | ----------------------------------- |
| `GlobalShortcutsService` | `set_global_shortcuts` on every change         | re-registers, returns what is taken |
| `WindowBehaviorService`  | `set_window_behavior`                          | what close and minimise do          |
| `AutostartService`       | `tauri-plugin-autostart` (`autostart:default`) | the system's own startup entry      |

Each starts from the app initializer, and each builds its `effect` with an **explicit
injector**: they are started outside a constructor, where `effect()` would have nothing to
attach to. For the same reason the initializer injects **everything before its first `await`** —
an `inject()` after one is outside the injection context, and the whole bootstrap fails with
NG0203 and a black window.

⚠️ The native side has shortcut defaults of its own, and must: it takes the shortcuts before
the front has started, and without them `Ctrl+Alt+P` would be dead for the length of the first
render — exactly the second one uses it from another application. They are declared once,
though: `ShortcutBindings::defaults()` crosses as the `DEFAULT_SHORTCUTS` constant, next to
`GLOBAL_ACTION_EVENT` and `APP_METADATA`, and the front re-exports it rather than retyping it.

`AutostartService` reads the system **first** and aligns the preference on what it finds:
turning the entry off from the task manager has to uncheck the box, not see DevNotes put it back.

**What the settings actually change**

- **Theme** — `system` / `dark` / `light`, resolved into a `data-theme` attribute on
  `<html>` (see _Theming_). `system` follows `prefers-color-scheme` live.
- **Density** — `data-density`, which swaps four spacing variables.
- **Start with the system, minimise to tray, close to tray** — the last one was the application's fixed
  behaviour and stays the default; both tray settings are still refused when there is no tray
  (`desktop::hides_on_close` / `hides_on_minimize`), since hiding a window nothing can call
  back is worse than closing it.
- **Quick paste** — "show pinned first", the only consumer of `NotesQuery.pinnedFirst` that
  ever sends `false`. The palette's accelerator used to sit here and now lives on the
  Shortcuts page, with the ten others.
- **Copy confirmation** — the acknowledgement lives in `ClipboardService` itself rather than in
  its five callers, four of which show nothing today: copying from the canvas with `Ctrl+C`
  said not a word. Callers with something better to say — "3 notes copied as Markdown" — speak
  after, and the banner keeps the last message.

## Shortcuts: two vocabularies, two storage paths

Eleven actions can be moved: the three **global** ones registered with the operating system,
and the eight **canvas** keys. Everything else on the read-only sheet is documented and fixed —
the arrows are the grid's own navigation, Escape is the way out of every other thing on
screen, Tab is how the window is crossed, and the Ctrl/Shift clicks are not keys at all.
`isCanvasAccelerator` refuses those by name, which is what keeps a library you can still get
out of.

**A canvas key is declared where it is bound.** `CANVAS_KEYS`, which `CanvasKeyboardDirective`
binds, grew an `id` and an `accelerator` on the entries that can move; the caps the sheet draws are
derived from that accelerator, so a key is spelled once. Two constants come out of the same
table — `CANVAS_SHORTCUT_GROUP` for the sheet, `CANVAS_ACTIONS` for the panel — and a key
cannot be documented, bound or made movable without the other two following.

**`Bindings` (`ui/src/services/shortcuts.rs`) reads both paths as one table.** The global
three are stored as `devnotes.<id>Shortcut`, because the native side takes them as a block; a
canvas key is one preference of its own, `devnotes.shortcut.<id>`. ⚠️ Only the keys moved are
held: a `Rebindable` carries its own fallback, so there is no third place to add a key to. Reading both halves together is also what makes a collision _between_ them
something the panel can say out loud.

⚠️ **A global key is read as the system will hear it, a canvas key as it is printed.**

|        | reads                                                | may be bare | why                                                                                                                                                        |
| ------ | ---------------------------------------------------- | ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| global | the **printed** character; the **position** on macOS | no          | the system hears a keysym or a virtual key, the layout's, and a key code on macOS; a shortcut with no modifier would swallow that key in every application |
| canvas | the **printed** character                            | yes         | `C` is read off the keycap by someone looking at this window, and the key answers only while the canvas has the keyboard                                   |

On AZERTY the position `KeyA` is the key labelled `Q`. Recorded by position where the system hears
characters, a global key answered on the key labelled `Q` when the one labelled `A` was pressed:
`services::shortcuts::capture` reads it as `platform::shortcuts::BY_POSITION` says. ⚠️ macOS
names it by its QWERTY place — the key labelled `A` is shown `Q`, and answers — since naming a
position by the layout's character takes a system call (no `unsafe`, D7). ⚠️ On Windows a
punctuation mark is heard where the layout puts its virtual key (`VK_OEM_*`), where it is printed
only on US-like layouts; a mark with no name here (AZERTY's `:`) is refused.
`canvasKeystrokeFromEvent` upper-cases a single character, so a caps-locked keyboard answers the same key as a bare one, and folds the Command key into `Ctrl`: `Super` means
something of its own only where a shortcut leaves the window.

⚠️ **Not every `keydown` is a keystroke.** A suggestion picked from a `<datalist>` — the
names of a request's headers — or from an autofill makes Chromium fire a bare `Event` named
`keydown` on the field, without `key`, `code` or modifier, and it bubbles to the document.
`isKeystroke` says so, and a listener on the document that reads `event.key` before anything
else asks it first: `canvasKeystrokeFromEvent` answers `null`, the identifiers tool's `R`
draws nothing. Read as a keystroke, it threw « reading 'length' » at every pick.

**A refusal is a reason, not a boolean.** `rebind` answers `null`, `{ kind: 'illegal' }` or
`{ kind: 'taken', by }`, and the page turns that into the sentence under the field. Deciding it
twice — once in the store, once in the panel — is how the two drift. `conflicts(among)` exists
for what `rebind` cannot refuse: a preferences file edited by hand, and a shipped default
landing on a key someone had already taken.

⚠️ `aliases` on an entry fire it whatever it is bound to. Backspace has trashed a note since
before the key could be moved, and making the key movable is no reason to take that away.

The read-only sheet in the About menu keeps existing — it is the one reachable with the
keyboard while working — and every row that can be moved now resolves its caps through the
store, so it shows what is bound rather than what shipped.

## Help: what's new, getting started, shortcuts

**The written guide is a walk, not a wall.** It was ten chapters of prose in one scrolling
panel — roughly 3 400 characters, all of it true and none of it looked at, which is the
worst return a help surface can have. One chapter is on screen at a time now: a schematic of
the screen it is about, and two sentences beside it. The bodies came down to about 2 000
characters in total, because the figure carries the arrangement and the words only have to
say what it is _for_.

⚠️ **Inline SVG and not an image.** The CSP is `script-src 'self'` with nothing remote, and
a PNG would need one file per theme; the figures are drawn from the palette's own custom
properties, so they follow the theme for free. ⚠️ Schematic on purpose — boxes where the
cards are, a bar where the rail is: a screenshot would be a fourth thing to keep in step
with the interface, and it is the _arrangement_ they have to show. They are `aria-hidden`,
and every chapter says in words what its figure shows.

⚠️ **It opens at a chapter.** An empty canvas offers the chapter about notes and an empty board
the one about folders — reaching help from the thing it explains, neither of which is anywhere
near the titlebar. `Panel::Guide` carries the chapter, and `guide::CHAPTERS` is the one list of
ids, so a link cannot point at nothing. The figures and the shortcut sheet are data beside the
code (`services/guide_figures.json`, `services/shortcut_sheet.json`).

⚠️ "Fermer" is on **every** chapter, not only the last: a walk you can only leave by
finishing it is a wall with extra steps. ⚠️ The figure band is a fixed height, or a chapter
two lines shorter than the last would make the dialog jump under the cursor on every step —
the same trap the update prompt's notes block had.

The titlebar's **"À propos" menu** carries the update check, three help panels and the card
itself, separated into those three groups. They share one signal (`AboutMenuComponent.panel`)
rather than a boolean each: they sit on the same backdrop rung (55), only one is ever wanted at
a time, and four flags would allow a state where two of them are stacked and the focus trap of
the loser keeps the keyboard.

- **"Nouveautés"** renders `CHANGELOG.md`, the repository's own, **embedded in the binary** by
  `include_str!` (`crates/engine/src/changelog.rs`) and read through `app_changelog`. The Markdown
  is parsed **in Rust** (`changelog/model.rs`) into releases, categories and entries, so the
  front renders a typed structure with the components it already has: no Markdown renderer to
  pull in, no `innerHTML`, nothing for the CSP to forbid. The grammar is deliberately thin —
  `## ` a release, `### ` a category, `- ` an entry, an indented line continues the one above —
  and the file is written to match it; a shipped file that no longer parses fails a test rather
  than emptying the panel in silence.
  An entry is not a string but a list of **typed runs** (`ChangelogSpan`: plain, strong, code),
  which the panel draws with a `switch` and three elements — still no `innerHTML`. That grammar
  is two markers, `**` and a backtick, paired and on one line, and an unclosed one is text, so
  an entry about `5 * 3` stays readable. ⚠️ A continuation line is re-cut with the line it
  continues, or a marker opened on the first would never find its close. The trailing `(#123)`
  a squashed pull request leaves behind is dropped when the entry is **read**, never when the
  file is written: the number is what makes the release on github.com navigable, and noise on
  a panel with no links in it. The newest section is **generated** by the release
  workflow from the pull requests merged since the last tag (see "Releasing"), which is also
  where a category's icon comes from: `### ✨ Added` is the heading in the file, so nothing on
  the front end decides what a category looks like and a new one needs no code. The changelog
  is **not translated**, on purpose and like
  the release notes the updater hands over: one changelog, written once, rather than two that
  drift apart. The panel marks the release the running binary is, and its footer opens the
  repository's releases page through the `opener` plugin.
- **"Documentation"** reads the pages of `docs/content` (→ "The website"), compiled in
  (`engine::docs`): their list, a search answered by the core section by section, and the page,
  drawn block by block (`about_menu/docs`). It is not drawn by the Note's reader
  (`widgets::rich`): a page holds what a Note cannot — key caps, notes, captions, links between
  pages — and a Note holds what a page cannot. A page is read the first time it is asked for, on
  the frame: a few kilobytes. ⚠️ A combination of several keys is drawn as it is **really bound**:
  a page quoting the one that shipped would be wrong for anyone who changed it. A letter alone is
  left as it is written, for it means something else in another place. The canvas and the board
  with nothing to show open the page that explains them.
- **"Raccourcis clavier"** is a read-only sheet. Read-only because the one shortcut that can be
  changed is changed in the preferences, and a second editor for it would be a second place to
  keep in step.

The groups of the notes — the canvas arrows, `X` to check a card, `Alt+↑` to reorder a
checklist item — come from `shortcuts-dialog/notes-shortcuts.ts`, which the sheet imports.
They live with the notes rather than in the sheet because the canvas group is **derived from
the key table that binds them** (`CANVAS_SHORTCUT_GROUP`, from `notes/canvas-keys.ts`): a
key documented but not bound, or the reverse, is not possible. The **HTTP** group
(`http-shortcuts.ts`, beside it) is documentation only, as the editor's and the palette's are:
sending, saving, and what a row of the rail does under `Alt` and the arrows, `F2` and `Delete`.

The **global** group is the exception and is built by the dialog itself: those three
combinations are the application's, they work with the window closed, and the quick-paste one
follows a preference — the sheet reads `SettingsStore` so it shows the key that is really bound
rather than the one that shipped. A shortcut is spelled as one `<kbd>` per key
(`acceleratorKeys`), the `+` drawn between the caps and `aria-hidden`: inside a cap it reads as
a key to look for on the keyboard. What is not a key press — `Ctrl` + click to check a card — is
said in the label rather than drawn as a cap.

The three panels share their frame through mixins in `src/styles/_mixins.scss`
(`help-panel`, `help-header`, `help-body`, `help-actions`, `key-cap`) rather than through a
common component: a component's SCSS is out of reach of its neighbours, and three panels that do
not look alike would read as three unrelated windows.

## The first launch

A brand-new library opens on **sample notes**, in a space of their own
(`ui::services::samples`, seeded from `AppState` once the library's preferences are read). This
is not decoration: a virgin database has
no space, and creating a note with nowhere to file it is refused on purpose — so without them
the first screen is empty, silent, and offers a "+ Nouvelle note" button that does nothing.

Six notes, one feature each, none longer than a screen: a pinned welcome Note (the three
areas and the keys that matter, as a table), a shell snippet carrying `{{fields}}`, a JSON
snippet to open as a graph, a Note with tasks, a table and a code block, a todo list with a
deadline and a priority — which lights the ⏳ badge and gives the "à trier" filter something to
find, and is left loose on purpose — and a TypeScript line for Prettier to lay out. They are
ordinary notes: editing or trashing them is the point, and the written guide behind
"Prise en main" is what survives the day they go.

**The content comes from the front end**, not from a seed in Rust, for the reason no
user-facing string ever comes out of the back end: it would ship French into an English
interface. It also means the samples arrive in the language the application starts in. The two
snippet bodies are the exception and are hard-coded in the service — they are _code_ and
_data_, so they are not translated, and the fields could not be: a translation reads `{{name}}`
as one of its parameters and would replace a snippet's fields with empty strings on the way out.

⚠️ **Two guards decide a first launch, not one.** A preference marker
(`devnotes.notes.samplesSeeded`) alone would re-seed anyone whose preferences file went missing;
"no space at all" alone would re-seed the day the last space disappears. Together they only ever
match a database that has never been written to: the marker is read with the library's
preferences, and the space is counted on the db queue just before `seed_samples`, in the same
job. Nothing reads notes meanwhile, so the canvas never shows the empty library first. The marker
is written **after** the seeding,
because the seeding is one write: `seed_samples` creates the space and its notes in a
single transaction, so there is no halfway. ⚠️ It used to be six round trips, and a process
killed between any two left a space standing with nothing in it — which both guards then read
as "already seeded", leaving that install with an empty canvas for good. A library that has a
space and no marker is marked as skipped, so the check stops running on every open. A failure is
silent (a line in the log): the canvas reports its own, and a second banner about samples nobody
asked for would only add noise.

## What a first launch teaches

A virgin database has no space, so `SampleNotesService` seeds one — and since the folders
milestone, **it arrives already arranged**: two folders, three of the four notes filed, and
one deliberately left loose. Without that the board opens empty on a fresh install, and the
one screen that explains what a folder is for shows no folder.

⚠️ **The folders are written in the same transaction as the space and the notes.** The two
guards in `seedIfFirstRun` only both say "virgin" for a database that has never been
written to; a seeding that created the space and the notes but not the folders would leave
a space standing, which both guards then read as "already seeded". It would never run again.

⚠️ **Each seeded row is stamped a millisecond apart**, and in opposite directions:
`folders::list` orders `created_at` **ascending**, the canvas orders `updated_at`
**descending**. Sharing one instant left both orders falling back to `id` — a random UUID —
so the zones and the sample cards came out arranged differently on each install.

⚠️ **`seed_samples` answers the space it made**, and the page selects it. With exactly one
space, "all spaces" is a distinction without a difference — and it is the one state in which
the board cannot be shown at all, so a first launch would have hidden the feature behind a
disabled button.

A note names its folder by **index** into the folders the same command creates: they have no
id until the transaction that writes them is under way.

The written guide ("À propos → Prise en main") has a chapter per subject, listed in
`getting-started-dialog.component.ts`. ⚠️ A chapter that names a key receives it as an
interpolation — Transloco replaces an unknown `{{name}}` with the empty string, so a body
cannot spell one out. `CHECK_KEY` is exported from the canvas keyboard directive for that:
the table that binds it and the chapter that names it read the same constant.

## The update prompt shows the release's notes

`update-prompt` has rendered `update.notes` since it was written, and `latest.json` never
carried the key — so the block was dead markup that looked like a shipped feature, and
`update.body` was `undefined` at every release.

`scripts/release-notes.mjs extract` writes two files from the section at the tag: the whole of it,
for the GitHub release body, and the prompt's (`--prompt-out`), for the manifest. **The prompt keeps
what the user will notice**: the summary, additions, changes, fixes, removals and security. The
technical work and the dependencies stay in `CHANGELOG.md`, on the release page and in "What's new".
The documentation and the site have sections of their own (📖 Documentation, 🌐 Website), for the
release page alone: "What's new" leaves them out as well (`changelog::model::NOT_IN_THE_APP`, held
against the script's headings by a test). Which section is shown is said beside its labels, in
`SECTIONS`. ⚠️ It is filtered in the manifest, not in the application: the prompt is drawn
by the version already installed. A release with nothing left to show says so in one line.

⚠️ **Shown open, at a fixed height.** Behind a `<details>` it was installed without being
read — and worse, opening it _changed the dialog's height_: the body is bounded at 160px but
a collapsed summary is one line, so the panel grew under the cursor and moved "Install now"
out from under the mouse. The prompt is a `fitted` dialog, sized by its content, so a
**fixed** block is precisely what makes its geometry independent of a two-line release versus
a forty-line one. It scrolls inside.

It stays untranslated, like `CHANGELOG.md` and the "Nouveautés" panel that reads it: a
release note in one language beats no release note. **Rust reads it with the panel's grammar**
(`changelog::model::parse_section`, the `release_notes` command): the section alone, its
`### ` categories, entries and spans, and a line outside the grammar as an entry of its own, so
free text never leaves the prompt empty. Both draw it with `app-release-notes` (`shared/`),
three spans over a `@switch` and no `innerHTML`; without the bridge the prompt shows the text
as written.
