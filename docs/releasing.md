# Releasing

Before a release, pass the manual checklist (`docs/recette/recette.html`) on both operating systems.

A release is a `workflow_dispatch`. One run writes the changelog, builds and packages every
system with it, then commits, tags and publishes — there is no step to do by hand between them.
**The irreversible comes last**: nothing is pushed until every package is built, signed and
checked, so a release that stops before that leaves nothing to clean up. What these steps rest
on — the updater, the workflow, the release binary — is
[docs/architecture/project/releasing.md](architecture/project/releasing.md).

## The steps

1. **Bump the version.** One place holds it (D27): `version` under `[workspace.package]` in
   the root `Cargo.toml`, which every crate inherits. Edit it, then `cargo update --workspace`
   writes it into `Cargo.lock`; nothing else carries a version. The
   bump touches those two files alone. Merge to `main` and wait for CI to go green — the release
   refuses to start on a commit CI has not passed.

   The workflow reads the version with `scripts/version.mjs` and stops unless `Cargo.lock`
   says the same for `app`. It checks that **before the tag exists**, so a mismatch costs a
   re-run rather than a deleted tag.

2. **Actions → Release → Run workflow, with `dry_run` checked.** In about a minute, the run's
   summary shows what the release would change and with what: the version and the commit it
   leaves from, the diff of `CHANGELOG.md`, the commit and the tag, the files, the notes of the
   update prompt, and the pull request behind each entry. It builds nothing and changes nothing.
   Read it: this is the only moment where a misfiled entry is free to fix.

3. **Run it again unchecked.** `prepare` writes the `CHANGELOG.md` section and pushes nothing;
   `package` builds the four systems with it and packages each format; `finalize` commits the
   section, tags, pushes both at once and publishes the release with its files.

4. **Nothing to do for the website.** `website.yml` runs when the release run completes and
   publishes the site again: its download page offers the files of the latest release, whose
   version, sizes and SHA-256 `website/scripts/fetch-release.mjs` reads at build time. A dry run
   does not start it. → "The website" in
   `docs/architecture/project/website.md`.

## A version on a branch of its own

A version that takes weeks lives on `dev/x.y.z`, while `main` goes on releasing.

- Pull requests are **squashed into `dev/x.y.z`**, each with its `Closes #42`, exactly as into
  `main`. CI runs on both.
- When `main` moves under it — a fix, a release — **merge `main` into the branch**. A fix
  already released sits behind its tag and does not come back in the version's notes.
- The branch reaches `main` by **a merge commit, never a squash**:
  `git merge --no-ff dev/x.y.z`. The notes read what that merge brings. Squashed, the version
  is one commit and one line, and the dry run says so.
- Then the steps above, from `main`.

To read what a version holds so far, run this from its branch — it prints the section and
writes nothing:

```bash
node scripts/release-notes.mjs generate --version x.y.z
```

## Where the notes come from

Release notes are generated from the pull requests the release carries and the last tag does
not — merged into `main`, or into a version branch merged since — and what sorts them is
**labels**. A pull request an older section already lists is left out: nothing is released
twice.

An entry is the pull request's **title**, as it reads on GitHub when the release runs — so a
title says what changed for the person using the application (`Code editor: new
find-and-replace bar with match count and options`), never how it was built. A title can still
be edited after the merge, up to the release. The rule is in `CLAUDE.md`, « Tickets and pull
requests ».

GitHub propagates nothing on its own, so a pull request inherits the labels of the issue it
closes — which only works if the body says `Closes #42`. GitHub does not always record that
link for a pull request aimed at a version branch, so the description is read when it is
missing. From there:

| what decides the section                   | when                                                      |
| ------------------------------------------ | --------------------------------------------------------- |
| a label on the pull request                | always wins, and overrides the issue's for that one entry |
| the labels of the closed issue             | the ordinary case                                         |
| the `(feat)` / `(fix)` prefix of the title | when there is no label anywhere                           |
| "Under the hood"                           | when there is none of the three                           |

**A version can open on a summary written by hand.** When the pull requests alone cannot say
what a version changes — 1.0.0 changes the whole application — `docs/release-notes/<version>.md`
holds a few bullets, which the generator puts first, under « 📌 In short ». Only its `- ` lines
(and the indented lines continuing them) are read; the rest of the file is a note to its author.

Nothing is ever dropped for want of a label, and the dry run names the rule that filed each
entry — so a surprise in the summary tells you which of the four fired.

Beyond GitHub's defaults, the labels worth reaching for are `change` (behaviour that already
existed and now differs), `security` and `removal`.

**The update prompt shows the sections a user can see**, so `enhancement`, `change`, `bug` and
`removal` are for what someone using the application notices. A fix to the CI, the tests, the
scripts or the release wears `test` or `refactor`: filed under « Under the hood », it is in
`CHANGELOG.md`, on the release page and in "What's new", and out of the prompt. The guides and the
README wear `documentation`, the site and its pages `website`: each has a section of its own, on
the release page alone — neither the prompt nor "What's new" shows them. The dry run says, entry by
entry, whether the prompt shows it.

The sections, in their order: ✨ Added, 🔧 Changed, 🐛 Fixed, 🗑️ Removed, 🔒 Security,
📖 Documentation, 🌐 Website, 🧰 Under the hood, 📦 Dependencies. The last one holds the pull requests labelled
`dependencies` — Dependabot applies that label itself — and nothing else. When a pull request
wears two mapped labels, the first section in that order wins: `dependencies` + `enhancement`
is an addition.

## Why the changelog is written before the build

`crates/engine/src/changelog.rs` pulls `CHANGELOG.md` in with `include_str!`, so the file is
baked into the binary at compile time. A release whose changelog was written after the build
would ship a binary that cannot show its own release notes in "What's new". So `prepare` writes
it, `package` builds with it, and `finalize` commits that very file under the tag.

Which is also why the newest section is generated rather than hand-written: editing it by
hand is fine until the next release regenerates it. Older sections are never touched.

## What gets published

`.github/workflows/package.yml` runs one job a system: `cargo build -p app --release`, then each
format of that system, one action each under `.github/actions/package/` (`deb`, `rpm`, `appimage`,
`nsis`, `dmg`): its package, then its checks one step each, then gathered. `cargo packager` builds
nothing and packages what the build left in `target/release`; its configuration is
`[package.metadata.packager]` in `crates/app/Cargo.toml`. The release and `packages.yml` both call
that workflow, so a pull request proves the code a release runs.

- **Windows** — the NSIS installer, per user and without administrator rights
  (`devnotes_<version>_x64-setup.exe`, the only Windows format: no `.msi`, D8), and the
  standalone executable (`devnotes-<version>-windows.exe`).
- **Linux** — the AppImage (`devnotes_<version>_x86_64.AppImage`), the `.deb` (by
  `cargo-packager`), the `.rpm` (by `cargo-generate-rpm`, `[package.metadata.generate-rpm]`),
  and the standalone binary (`devnotes-<version>-linux`). The deb installs
  `/usr/share/doc/devnotes/copyright` (`crates/app/packaging/copyright`, Debian's form: GPL-3.0-only,
  pointing at `/usr/share/common-licenses/GPL-3`) and `changelog.gz`; the rpm installs `LICENSE`
  under `/usr/share/licenses/devnotes/` and `changelog.gz` under `/usr/share/doc/devnotes/`,
  marked as documentation. The notes are this version's section of `CHANGELOG.md`, as the release
  page shows it (`scripts/release-notes.mjs extract`), gzipped by `package.yml` before the
  packagers run (`gzip -9n`: no name, no date, the same bytes each time).
- **macOS** — one `.dmg` per architecture (`devnotes_<version>_aarch64.dmg` for Apple Silicon,
  `devnotes_<version>_x64.dmg` for Intel), and the archive the updater installs beside each
  (`….app.tar.gz`). Signed ad hoc. Required, as every other: no release goes out without them.

Plus `SHA256SUMS.txt` over all of them, and `latest.json` — the manifest the in-app updater
reads, written by `scripts/latest-json.mjs`. Neither package needs WebView2 or WebKitGTK any
more; the Linux binary links the C library alone (D29), and the deb and rpm depend on xkbcommon
and Vulkan, which it opens at run time. The AppImage carries no library: it reads the system's,
its graphics drivers (Vulkan or OpenGL, Mesa on most) and `libxkbcommon-x11` included.

Each package is checked to hold the application alone (one binary; the identity tool's lists are
compiled into it) before anything is uploaded, and to carry the icon: the hicolor icons and the
`.desktop` entry on Linux, the `.icns` of the bundle and of the updater's archive on macOS. On
Windows the icon is a resource of `devnotes.exe` itself, held by
`crates/app/tests/windows_resources.rs`.

On Linux the AppImage is also checked to carry none of GTK, GLib, libwayland or libxkbcommon
(their 2022 copies, put ahead of the system's, kept a newer Mesa's drivers from loading), and the
deb's `Depends` to name no GTK.

**Signatures.** `cargo-packager` signs every package it writes with the minisign key, and the
`.rpm` is signed by `cargo packager signer sign`. The key and its password are the release
environment's secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`,
passed as `CARGO_PACKAGER_SIGN_PRIVATE_KEY[_PASSWORD]`: the key the published versions were
signed with, kept (D26). ⚠️ `package.yml` is called, and a called workflow sees no secret unless
its caller says `secrets: inherit`, environment or not: without it the key arrives empty, which
`package.yml` refuses before building. `packages.yml` signs with a key of its own and cannot
show it. The updater (`cargo-packager-updater`, `crates/platform/src/updater`)
installs only the NSIS installer (passive, `/P /R`) and the AppImage (replaced in place), so the
manifest carries those two, each with its `format`; the `.deb` and `.rpm` are updated by their
package manager by design, and their signatures are ignored rather than fatal.

⚠️ **A release without the private key publishes nothing.** That is deliberate: an unsigned
release would be one the updater refuses to install, discovered by users rather than by CI.
The public half is `UPDATES.public_key` in `crates/app/src/desktop.rs`.

⚠️ **Every action a workflow uses is pinned by its commit**, its tag in a comment beside it
(`actions/checkout@<sha> # v7`), the composite `setup-rust` included: the packaging job runs
them where the signing key arrives, and a tag or a branch can be moved to other code. Dependabot
proposes the new commits; a pull request that brings an action by tag is pinned before it merges.

## If something goes wrong

`prepare` checks everything that can refuse a release (the version, the tag and the release not
existing yet, CI green on the commit, the signing key set) and writes the section, but pushes
nothing. `package` builds the commit with that `CHANGELOG.md` laid over it: the binary depends on
the files alone (it carries no commit hash, and the changelog through `include_str!`), so it is the
binary the tag will name. `finalize` makes the commit, checks it holds the very tree `prepare`
computed, then pushes it to `main` with the tag in one atomic push, and publishes.

| What fails                                   | What it leaves                   | What to do                                                                           |
| -------------------------------------------- | -------------------------------- | ------------------------------------------------------------------------------------ |
| `prepare`, or `package` on any system        | nothing on `main`, no tag        | fix, and run the release again (or « Re-run failed jobs »)                           |
| `main` moved while the release ran           | the push refused, nothing tagged | run the release again: `prepare` starts from the new `main`                          |
| `finalize` after the push (the release page) | the tag, no release page yet     | « Re-run failed jobs »: `finalize` finds its tag on the same tree and only publishes |

What keeps a release from failing at all is CI, green on the commit, and `packages.yml`, on every
pull request that touches packaging: the same `package.yml` with a key made for the run, then an
install of 1.0.0 on a clean runner, a 1.0.1 altered by one byte refused, and the whole one
installed through the application's own updater.

**AppImage**: the packager writes `AppRun` with mode 0764, which the current `appimagetool`
refuses (« some users cannot execute it »). The packager also downloads its other tools unchecked,
one of them from a release that moves, and `appimagetool` the runtime at the head of the package.
The `appimage` action puts the four in the packager's cache first, at 0755, each against its
SHA-256: to move one, its address and its sum change together.
