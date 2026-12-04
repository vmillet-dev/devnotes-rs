# Language, accessibility and theming

The translations, the accessibility floor, and the theme tokens every screen reads. [Home](README.md)

## i18n

The interface's strings are `crates/i18n/translations/{fr,en}.json`, in the format the
reference wrote them. The `i18n` crate embeds both and **generates one constant
per key at build time** (`build.rs`, from `fr.json`): `vault.unlockTitle` is
`i18n::keys::vault::UNLOCK_TITLE`, a segment that is a Rust keyword takes `r#`, `fr-FR` becomes
`FR_FR`. A misspelled key does not compile; two segments that would make the same name stop the
build. A key composed at run time goes through `Key::find`, which answers `None` for one that
does not exist — an enum of the cases, matched once, is better wherever the set is known.

- Code returns a **`Message`** (`{ key, params }`), never a sentence: the text is chosen where it
  is drawn, by `Message::text(language)` or `i18n::translate`. Nothing user-visible is written in
  Rust outside the two files: a new note has an empty title, and the interface draws a translated
  placeholder.
- **Plurals** are the reference's ICU subset, ported (`i18n::plural`): `{name, plural, =N {…} one
{…} other {…}}`, `#`, no `select`, no nesting; an exact `=N` wins over a category (French calls
  zero `one`), and the categories are CLDR's for the two languages — French `one` for an integer
  part of 0 or 1 (1.5 included), `many` for a whole million. A test reads every plural of both
  files: each closes, and has an `other` branch.
- Then `{{name}}` is filled; ⚠️ **a parameter not given is left empty**, as Transloco did — so
  no translated string can carry a snippet's `{{fields}}`, and user content is never interpolated
  into a template. `{{app}}` is the application's name, read by `build.rs` from the engine's
  `[package.metadata.devnotes] display-name`: no translation spells it out (a test refuses it),
  and none hedges a plural with « (s) ».
- Both files have the same keys, and a name one language fills in, the other reads too, filled
  in or counted (« il y a {{count}} mois » counts in English): two tests.
- **Localised formats are written by hand** (D21, `i18n::format`): one function per pattern the
  interface uses, named by its use — `date_short` (« 25 juil. 2026 »), `time_millis` (« 11:05:07,123 »),
  `fixed`, `at_most`, `signed`, `ungrouped`, `and_list`, `or_list`, `country` (the IBAN
  registry's countries only)… A date arrives as the wall-clock value to show; the caller puts it
  in the local zone, or in UTC where the screen says so. Numbers round the shortest decimal half
  away from zero, as ICU does (12.345 is 12.35 at two digits), and French groups with a narrow
  no-break space. `golden/intl` — every pattern at its edge values — is read back by a test. No ICU.
- **Ageing labels** are `i18n::time`: `relative` (« il y a 3 min »), `expiry` (in local calendar
  days: an expiry is the end of its day), `span` (« dans 2 jours », the largest whole unit). They
  answer a `Message`, `now` given; `golden/relative-time` is read back by a test.
- **The language** is a preference (`system` / `fr` / `en`); `system` is
  `Language::of_system()`, the first of the system's preferred languages (`sys-locale`) whose
  primary tag is `fr` or `en`, English otherwise.
- A new string means adding it to **both** files.

## Accessibility

Treated as part of the definition of done. egui speaks to screen readers through **AccessKit**
(UI Automation on Windows, AT-SPI and Orca on Linux), and the kit makes most of it a property of
the widget rather than of each screen:

- **Every interactive widget goes through `widgets::interact`**, which gives the AccessKit node
  its role and its name, sets its `author_id`, paints the focus ring and allocates at least
  **24 × 24 px** for anything clickable (WCAG 2.5.8). `egui::Ui::interact` is refused elsewhere by
  `disallowed-methods` (`crates/ui/clippy.toml`), and kittest refuses a control without an
  accessible name (its check, on by default and left on). It also sets the mouse pointer from
  what the control senses (`widgets::pointer`): a hand where it clicks, an open hand where it
  drags and a closed one while it moves, the arrow over a disabled one; text surfaces ask for the
  I-beam, handles for their resize arrows, after it. The pointers are the system's own: Windows
  has no grabbing hand, and shows its four arrows while something moves.
- **An icon-only control draws an icon** (`theme::icons`, stroked in the text's colour), never a
  glyph from the system's emoji font, which looks different on every machine and follows no
  theme; the control names itself, and a decorative picture says nothing.
- **What is shown only graphically is said too**: a pinned card says it is pinned, a toggle says
  whether it is pressed, a banner is announced (the error assertively, the report politely).
- **Every modal is a real dialog**: `DialogStack` and `egui::Modal` block what is under it, keep
  Tab inside, serve Escape to the one in front and give the focus back to the opener — written
  once, for every dialog.
- **Menus are real menus**: the first entry takes the focus, the arrows walk the rest, Escape
  closes and gives the focus back. Creating a space replaces the switcher's menu with a form
  rather than nesting a field inside a menu.
- **A destructive control looks like one at rest**: red text and a hairline, not a colour that
  arrives under the pointer — a warning that appears on hover plays no part in choosing. Never a
  solid fill, which beside the single amber accent reads as a second accent.
- **Contrast is held by a Rust test** over `theme::tokens`: every colour drawn as text clears
  4.5:1 on all four surfaces, in both themes.

## Theming

Every colour, shadow, gap and duration of the interface is a token of `ui::theme`, copied one
for one from the reference's `styles.scss` (`src/styles/` at the `angular-reference` tag): `tokens::DARK` and
`tokens::LIGHT` (a `Palette` each), `tokens::COMFORTABLE` and `tokens::COMPACT` (a `Spacing`),
`tokens::TITLEBAR_HEIGHT`, and the durations of `theme::motion`. A widget reads them through
`theme::palette(ctx)` and `theme::spacing(ctx)`, never a literal. The CSS `--*-rgb` triplets are
gone: a tint is the colour itself at an alpha.

The reference had no scale for the rest, so the egui application defines one by role:
`tokens::font` (`BADGE`, `CAPTION`, `META`, `CONTROL`, `LABEL`, `BODY`, `READING`, `SUBTITLE`,
`TITLE`, `HEADING`, `DISPLAY`, `HERO`), `tokens::gap` (`HAIRLINE`, `LINE`, `TIGHT`, `SNUG`,
`CONTROLS`, `INSET`, `GROUPS`, `BLOCKS`, `PANEL`, `PAGE`; `gap::margin` for a frame) and
`tokens::radius` (`MARK`, `TAG`, `CONTROL`, `MENU`, `CARD`, `PANEL`, `DIALOG`). Each role is
defined once, its use written beside it; a screen names the role, so changing « the body text »
is one line. `theme::literals` is a test that reads every source
file and refuses a number where a gap, a radius or a text size is expected; `theme::motion`'s
test does the same for durations, named ones included.

`theme::apply(ctx, appearance, density)` sets egui's style for **both** themes at once
(`set_style_of`), then the preference (`System`, `Dark`, `Light`): egui switches by itself when
the system does, so a « system » theme follows live. The system is told the same
(`ViewportCommand::SetTheme`), for what it still draws: macOS's three buttons, the window's
shadow. Dark stays the base: `Appearance::default()` is `System`,
and the window is created hidden, so nothing flashes before the first frame. egui's own
widgets are restyled from the palette (`Visuals`); the visible components are painted by hand
from it.

**Type.** Inter and JetBrains Mono are embedded as the variable TrueType files the reference
loaded (Latin and Latin Extended, `theme::fonts`), so the CSS weights, 650 included, apply as
written; Noto Emoji, monochrome, comes next, so an emoji is drawn the same on every
machine; eframe's `system_fonts` finds the rest (CJK) on demand. egui's own fonts are not
compiled in. The body is 14 px. Licences and sources: `crates/ui/assets/README.md`.

**Icons** are Lucide's paths (`theme::icons::Icon`), rasterised by resvg into a white alpha mask
at the size asked × `pixels_per_point`, cached per size in the context's memory, and tinted by
the colour they are painted in — `currentColor`. The interface draws no emoji of its own any
more: 📎 ⏳ are `Paperclip`, `Hourglass`.

**Motion** is `theme::motion`: `FAST` (120 ms, what follows the pointer, also egui's own
`animation_time`), `TURN` (a spinner's 800 ms), `MARK` (2 s, a mark fading). **One switch**, `motion::set_reduced`, cuts all of it —
the system's wish read by `platform::motion` (the registry under Windows, `gsettings` under
GNOME), as the reference's `prefers-reduced-motion` was: there is no setting of its own. A test sweeps `crates/ui/src` for a duration typed anywhere
else, as `motion.test.mjs` did.

**The focus ring** (`theme::focus`) is 2 px of `amber_edge`, 2 px outside the control, and shows
only after the keyboard moved: `focus::track` reads, once a frame, whether the last input that
moves around was a key (Tab, arrows, Enter, Space, Escape…) or a pointer press — typing does not
count. Scrollbars are 9 px.

**Contrast is a Rust test** (`theme::tokens::tests`, which replaced `palette.test.mjs`): every
text colour at 4.5:1 on the four surfaces, a badge's label on the strongest tint (0.15) and a
status on its fill (0.3), the edge at 3:1, the ink on solid amber. The palette is destructured
without `..` there: a colour added to it does not compile until it is given a role.

**The accent is three variables, one per job.** `#e8a33d` on white is 2.16:1, and what that
rules out depends entirely on what it is being used for — a surface only has to carry the ink
drawn on it, a hairline has to be found against the page, and a label has to be read.

|                | job                            | bar                   | dark                | light                    |
| -------------- | ------------------------------ | --------------------- | ------------------- | ------------------------ |
| `--amber-fill` | a solid button, a tick, a tint | 3:1 for the ink on it | `#e8a33d`           | **the same declaration** |
| `--amber-edge` | a border, a focus ring         | 3:1 on the surface    | `var(--amber-fill)` | `#cf6a08`                |
| `--amber-text` | a label                        | 4.5:1 on the surface  | `var(--amber-fill)` | `#a8500f`                |

⚠️ `--amber-fill` is declared **once**, in the dark base, and the light block does not
redefine it — which is what makes the dark theme provably unmoved by the split, and what lets
the light theme show the same amber everywhere it is a surface. Only the line and the word step
down. One token doing all three meant drawing the whole accent at the _label's_ darkness, which
is where a warm hue lands at 4.5:1 on white, and which read as mustard.

`amber_dim` is the softer hairline a hover draws, and `amber_ink` the text laid on the fill; with
the same fill in both themes there is one of each. The contrast test holds each of the three to
its own bar, in both themes, and fails if the fill differs between them.

**Two badge styles, with opposite trades.** A tint moves the background toward the colour it is
made of, so a hue drawn on a tint of itself loses about a point of contrast. A **state** badge
(active, pinned, expiring) keeps the tinted fill and makes the label neutral; a badge whose
**hue is the information** (a language) keeps the hue in the label, goes neutral behind it and
carries a hairline in the hue. The test measures the composite a badge is drawn on, not only
the plain surface.

**Density.** Compact tightens four gaps — card, grid, section, canvas — and nothing else.
Typography is untouched: shrinking the text would be a zoom, not a density. Four named gaps
rather than a global factor, because these four decide how many cards fit on screen; the
surfaces that claim them (the top bar, the library rail, a dialog's padding) are written in
terms of them, and a rail row stays above the 24 px target in Compact.
