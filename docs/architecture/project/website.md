# The website

The showcase site: its project, its pages and how it is published. [Home](../README.md)

**In short**

- `website/` is an Angular project of its own, outside the Cargo workspace.
- It shares the application's tokens (held equal by a test) and no code.
- Every page is prerendered, in French at `/` and English under `/en/`.
- The download page follows the latest release; a build checks every link.
- `website.yml` publishes it when `website/` or `docs/content/` changes on `main`, and after each
  release.

The showcase site, devnotes.fr, lives in `website/`: an Angular project of its own, outside the
Cargo workspace, with its own `package.json` and lockfile (`npm ci` from `website/`). There is
none at the root. From `website/`:
`npm start` serves it on port 4300, `npm run build` writes `website/dist/`, `npm test` runs the
specs, `npm run lint` ESLint, `npm run test:scripts` the Node tests of the tokens.

- **It shares the application's look and no code.** `src/styles/_tokens.scss` is a copy of the
  palette of `crates/ui/src/theme/tokens.rs` (both themes), the motion and the fonts;
  `scripts/tokens.test.mjs` fails when the two differ, `scripts/palette.test.mjs` holds the
  contrast (text ≥ 4.5:1). The site adds the few tokens it draws alone (`_site-tokens.scss`).
- **Every page is prerendered** (`outputMode: "static"`, `app.routes.server.ts` →
  `RenderMode.Prerender`): one `index.html` per route, at the root of the output for `/`, and
  hydrated in the browser. The routes are the home page, the download page, one per
  documentation page (`docs/doc-index.ts`, kept apart from the text so the first download does
  not carry it), in each language (`core/pages.ts`), the accessibility statement, and `404`. Anything that measures or animates
  runs in `afterNextRender` and asks `core/browser.ts` first: neither the build's Node nor jsdom
  has `matchMedia` or `IntersectionObserver`.
- **Two languages, French at `/` and English under `/en/`.** The language is the address's
  (`core/language.ts`), read at `ResolveEnd` so a page's constructor already writes its title in
  it; each component holds its words as a typed `FR` and an `EN: typeof FR`, so a missing
  string fails the build. `Seo` sets `<html lang>` and the `hreflang` pair (`x-default` is
  French); the globe in the header leads to the same page in the other language
  (`translatedPath`). The documentation is two sets of pages under one index of ids.
- **The download page follows the latest release.** `npm run build` first runs
  `scripts/fetch-release.mjs`, which reads the latest published release (its version, each
  file's size and its SHA-256 from `SHA256SUMS.txt`) into `core/release-files.json`;
  `core/release.ts` names the files as `release.yml` writes them. The post-build check asks
  GitHub for every download link and stops on anything but a 200: a name that drifts from the
  packaging fails the build rather than the visitor.
- **The address is the root `Cargo.toml`'s `site`** (→ "The application's names"), with the name,
  the slug and the repository: `scripts/docs.mjs` writes them to `core/generated/names.ts`, and the
  canonical links, the social tags, the titles and the release's file names are built from it. `scripts/finish-build.mjs` runs after the build, reads the address back from the
  home page's canonical link, checks every page (one `h1`, a title, a canonical, no local
  address, download links that answer, languages that name each other, structured data that
  parses, a social image of 1200 × 630), and writes `sitemap.xml`, with each page's languages,
  `robots.txt` and `404.html`. The two social images, `public/social-{fr,en}.png`, show the home
  page's headline over the capture of the notes list, drawn by hand in a browser: made again when
  either changes. `public/.htaccess` serves `/docs/x` from `docs/x/index.html` without a redirect
  on the Apache host.
- **Every page stands on one construction grid** (`styles/_frame.scss`): a column between two
  hairlines down the whole page, drawn by the root (`app.ts`), sections between rules with a cross
  where they meet each hairline, and above each section a mono row with its number and name. `.col`
  sets text inside the column, `.cells` lays cells edge to edge against the hairlines; the line
  between two cells is the hairline's colour showing through a one-pixel gap. The column grows with
  the screen up to 1600 px; from 1380 px the right gutter is wide enough to hold a page's own index.
- **The home page shows the application itself**: a capture of the notes list (`public/shots/`,
  `app::screens`' `notes-list` drawn at twice its size by hand, the locale set and the seed
  translated for each language, in both themes, at two widths). A `<picture>` fetches one file: the
  light one when the system's theme is light, until the site's own theme is known. Six numbered
  marks stand on it, at each language's places (`MARKS`: English keeps the search on the toolbar's
  first row), and a legend of six cells says what each part does.
- **The day** (`home/day/`): ten moments, each a row whose scene moves the application's pieces
  (`styles/_pieces.scss`). A scene is written in its end state, which is what a crawler, a page
  without script and reduced motion show; `SceneLoop` puts it back to its start (`anim`) and plays
  it (`run`) while it is on screen, again and again, each piece at its own `--d`; what CSS cannot
  move (the arrows of a dragged shape) is moved on its `replay`. The words are the application's
  own (`scene-words.ts`, from `crates/i18n` and the capture's seed). The hour follows the reading
  point, in the right margin from 1380 px, in a bar under the header below. Text inside a scene is
  interpolated where its spaces matter: the template compiler drops the whitespace between two
  elements and collapses the rest.
- **The documentation is the Markdown of `docs/content/`**, one file per page and per language,
  under one `index.json` (the pages in reading order, their group, colour, address and name);
  `docs/content/README.md` says how to write a page, add one, add a language. Nothing is generated
  beside it and no formatter runs over it. `scripts/docs.mjs` reads it before each `start`, `build`,
  `test` and `lint` (parsed by `marked`, a build-time dependency) into the blocks of
  `docs/doc.model.ts`, written to `docs/generated/`, which is not committed. ⚠️ It reads the
  conventions and refuses the rest by file and line: a construct it would guess at is one the two
  readers, the site and the application, could draw differently. `DocBlocks` draws the blocks
  without `innerHTML`; the sidebar reads the index (`docs/doc-index.ts`), and the search runs in the
  browser section by section, accents aside (`docs/doc-search.ts`). A section's address is its text's
  (`slug`), so it differs per language. The version under the pages is the workspace's, to the minor,
  read from `Cargo.toml` by `website/scripts/docs.mjs`.
- **The application reads the same files** (`engine::docs`), embedded by `build.rs`, which lists the
  folder. Its tests hold the pages together — every link, the same shape in both languages — and
  `ui`'s `services::docs_quotes` holds them to the application: a label is one of its texts, a
  shortcut one it answers to. A renamed button fails there rather than on a reader.
- **The theme** is applied before the first paint by an inline script in `src/index.html` (a
  stored choice, else the system's), then followed by `ThemeStore`.
- **Checked by `ci.yml`**, which builds, lints and tests the site on a pull request that touches
  it, and runs nothing of the Rust side for a change to `website/` alone.
- **Published by `website.yml`**, on a push to `main` that touches its sources (`website/`,
  `docs/content/`, the palette it copies) and at the end of a `Release` run: the build becomes the
  whole content of a commit on the `main` of `vmillet-dev/devnotes-website`, whose webhook deploys
  it. Pushed only if something changed, so the build holds no date: two builds of the same sources
  and release are the same files. The write goes through the deploy key kept in the secret
  `WEBSITE_DEPLOY_KEY`; the workflow's own token stays read-only. `dry_run` builds and shows what
  would change. ⚠️ The documentation published is `main`'s: it can speak of what is not yet
  released.
