# Updates and releases

How the application updates itself, how a release is built, what the release binary is, and how far back an upgrade reaches. The procedure is `docs/releasing.md`. [Home](../README.md)

**In short**

- Updates are signed with minisign and checked against a key compiled in; the person decides
  when to install, and installing is the last thing the process does.
- One button releases: `prepare` (nothing pushed), `package` (every system, signed, checked),
  `finalize` (commit, tag, push, publish) — the irreversible last.
- The notes come from the merged pull requests' titles and labels.
- The release binary favours speed over size (`opt-level = 3`, fat LTO, `panic = "abort"`).

## Application updates

The client is `cargo-packager-updater` (D26), behind `platform::updater::Updater`, a trait
the interface fakes. Each release package is signed at packaging time with a minisign key; the
matching public key is compiled into the binary (`UPDATES` in `crates/app/src/desktop.rs`), so a
compromised release host cannot push a payload the application will accept — only the private
key can produce an installable update. Every release has been signed with the same key.

- **The user decides.** A check only produces an offer; the prompt's « Install now » is the only
  path that downloads. A silent update would restart the application mid-keystroke.
- **What updates itself**: only an `AppImage` (`$APPIMAGE`, replaced in place) or a folder holding
  the NSIS uninstaller (the installer run passive, `/P /R`). A binary run from `target/`, a
  `.deb` or an `.rpm` offers no check at all: system packages are updated by their package
  manager, by design.
- **The file is checked before it is kept**: downloaded whole, verified against the signature and
  the compiled key, and refused otherwise (`DownloadError::Refused`) — nothing is installed.
- ⚠️ **Installing is the very last thing the process does.** Under Windows the client launches the
  installer and ends the process there and then, so everything is written and the library closed
  before it is called (→ "Closing is not quitting"); under Linux a detached shell waits for the
  process to be gone before starting the new `AppImage`, which beside it would find the profile
  taken. **What is not installed comes back as it was**, with `--update-failed`
  (`updater::NOT_INSTALLED`): the window had closed for the installer, and the application says why
  it is still on its version. That process waits for the profile, ten seconds at most, where a
  second launch would hand over to the one leaving.
- **A failed check is silent; a failed install is not.** Offline, behind a proxy, the check at
  launch fails every morning — a banner there would be a daily reproach about something the user
  cannot act on. A check asked from the About menu says all three outcomes, « nothing to do »
  included, and its failures reach the `ErrorNotifier`; an install failure follows a click, so it
  reaches it too and leaves the prompt open for a retry.
- **« Later » can be made to stick, and what is written down is a version** (`skippedUpdate`):
  storing « the user said no » would silence the release after it too. `updateNotifications` is
  the blunter switch next to it, and the preferences name the silenced version with a way to take
  it back. ⚠️ Only the **silent** check at launch is silenced; the one asked from the menu always
  answers.
- **The dot on the About menu** says « an update exists and is not installed », and outlives the
  prompt it was raised with; the menu's entry then names the version and opens the offer again.
  The menu says what a check found only when it was asked from it, and forgets it once closed.
- **No dialog over the passphrase.** While the unlock card is shown, the offer is a line at its
  bottom with « Install now »: a dialog would take the keys from someone typing their phrase.
  Unlocking with the offer unanswered puts it away (`put_away`): the dot and the entry keep it.
- **The notes the prompt shows** are the release's changelog section less what the user cannot see,
  carried by `latest.json` (→ "The update prompt shows the release's notes").
- **The manifest** (`latest.json`, `scripts/latest-json.mjs`) carries the NSIS installer, the
  AppImage and the two macOS archives, each with its `format` (`nsis`, `appimage`, `app`), which the
  client requires. Windows is the one platform whose absence fails the release; another missing
  only warns. It is
  published at `releases/latest/download/latest.json`, the endpoint compiled into the binary.
- The signing key and its password are the `release` **environment**'s secrets, so no other
  workflow and no other branch can reach them; `packages.yml` signs with a key made for its run.

## Releasing

One button: **Actions → Release → Run workflow**, with a `dry_run` checkbox, which stops after
`prepare` and shows what the release would change (`scripts/release-preview.mjs`). `release.yml`
carries the whole path — `prepare`, `package`, `finalize` — and `ci.yml` is only CI. **The
irreversible comes last**: `prepare` writes the changelog section and pushes nothing, `package`
builds and packages every system with it, and only once every package is built, signed and checked
does `finalize` commit the section, tag, push both at once (`--atomic`) and publish. A release that
fails before that leaves nothing on `main` and is run again; `finalize` run again after its push
finds its tag on the same tree and only publishes (→ `docs/releasing.md`, "If something goes
wrong").

**Three platforms: Windows, Linux and macOS.** The CI matrix tests `windows-latest`,
`ubuntu-22.04` and `macos-latest`; the release builds on the same, and on an Intel runner for the
second macOS file. There is no Mac to try it by hand: what CI does not show of macOS is not known.
Its packages are signed ad hoc, by nobody, since Gatekeeper's own signature wants a paid Apple
Developer account: a person opens the first one through the system's settings. Its two packages are
required, as every other: a failed macOS leg costs a run, not a release without them.

Two facts shape that, and neither is negotiable:

- **`CHANGELOG.md` is baked in at compile time.** `include_str!` reads it when the crate is
  built, so the section for the release being cut has to be written **before** `package` starts.
  The binary depends on the files alone — no commit hash in it — so `package` builds the base
  commit with the written `CHANGELOG.md` laid over it, and `finalize` checks that the commit it
  makes holds the very tree `prepare` computed (`git write-tree`): the tag names the bytes built.
- **A tag pushed with the default `GITHUB_TOKEN` triggers no workflow.** GitHub's anti-loop
  guard means the tag `prepare` creates cannot wake a second run, so the build and the
  publication have to live in the same one, which is why the release jobs are a workflow of their
  own and not part of `ci.yml`.

The same property has a price worth stating: **the changelog commit is never seen by the CI**.
`prepare` is therefore its own gate — it runs the tests of the release
scripts, and `scripts/release-notes.mjs` mirrors, in `assertRenderable`, the
three invariants `changelog::tests::the_shipped_file_parses_into_something_to_show` asserts.

**The packages** are built by `.github/workflows/package.yml`, a job a system:
`cargo build -p app --release`, then each of its formats, an action each under
`.github/actions/package/` (`deb`, `rpm`, `appimage`, `nsis`, `dmg`) — `cargo packager`, and
`cargo generate-rpm` for the rpm — each signed with the minisign key, each checked one step at a
time to hold the application alone and to carry the icon, the deb and the rpm their licence and
this version's notes (→ `docs/releasing.md`, "What gets published"). On Windows the icon and the version are
resources of `<slug>.exe`, embedded by `crates/app/build.rs` (`winresource`): the shell, the
installer's shortcuts and the taskbar read the file, whatever the window sets.
`packages.yml` calls the same workflow on a pull request that touches packaging, as 1.0.0 and as
1.0.1 with a key made for the run, then installs 1.0.0 on a clean runner, refuses a 1.0.1 altered
by one byte and installs the whole one through the application's own updater client
(`crates/platform/examples/update.rs`).

**One version** (D27): `[workspace.package] version`, which every crate inherits;
`scripts/version.mjs` refuses a release where `Cargo.lock` says otherwise.

**The names the CI uses** (D36) are read the same way, by `scripts/names.mjs` (`node
scripts/names.mjs slug`): `package.yml` reads the display name and the slug once and hands them to
each action as inputs, and the files of a release are named from the slug
(`<slug>_<version>_…`, `<slug>-<version>-linux`); `packages.yml`, `installed.sh` and
`close-and-quit.sh` find the installed application, its window and its uninstall entry by them. The
fixtures of `scripts/*.test.mjs` take the slug from the same script.

What `prepare` does **not** do is rerun the suites. It checks that `ci.yml` concluded `success`
on the very commit being released and stops if it did not; the work was already done, and a
release that replayed it would pay for it twice.

- **The notes come from the merged pull requests.** `scripts/release-notes.mjs` reads the
  squash subjects `HEAD` carries and the last tag does not, pulls the `(#NN)` out of each,
  then asks GraphQL for the title, the labels **and the labels of the issues the pull request
  closes** (`closingIssuesReferences`, which REST does not expose). GitHub propagates nothing
  from an issue to its pull request, and in this repository the issues are the labelled half
  — hence the chain: label on the pull request, then label on the closed ticket, then the
  `(feat)` / `(fix)` prefix of the title, then "Under the hood". Nothing is dropped for want
  of a class, and the dry run prints which link of the chain filed each entry.
- ⚠️ **Every parent is read, not `main`'s own line.** A version branch (`dev/x.y.z`) reaches
  `main` through one merge commit, and the pull requests squashed into it are that commit's
  second parent: read with `--first-parent`, a release of ten pull requests would list one. The range still leaves out what the tag carries, so a fix released from `main`
  and merged back into the branch is not listed again; one picked rather than merged is
  caught by its number, which an older section of `CHANGELOG.md` already names. The branch
  must not be squashed into `main` — its pull requests would fold into one commit — and the
  dry run flags a pull request whose head is `dev/*`.
- **The ticket is also read from the description.** GitHub does not always record the link
  for a pull request aimed at a branch other than `main`. When `closingIssuesReferences` is empty, the closing
  keywords of the body name the issues whose labels are asked for.
- **Asked by number, never listed.** A pull request merged into a version branch that has
  not reached `main` is not in the release; any listing by date would report it.
- **The body of the GitHub release is re-extracted from the committed file** at the tag, rather
  than passed along as a job output. The file baked into the binary and the page on github.com
  then cannot say two different things.
- **Restricted to `main` by an environment, not by an `if`.** The branch selector of "Run
  workflow" cannot be filtered, so the three jobs declare `environment: release`, whose
  deployment branch policy refuses to start them from any other ref. The `if` on the first
  step stays as a readable fallback.
- **`prepare` is deliberately not idempotent.** After a failure, use "Re-run failed jobs":
  successful jobs are not replayed and their outputs survive. "Re-run all jobs" will stop on
  the "tag already exists" guard — safe, but surprising.

### The release binary

**Speed first, then size.** The release profile is `opt-level = 3`, fat LTO, one codegen unit,
stripped, no unwinding. Measured on Linux (same machine, same commit, `cargo bench -p engine` and the text
crate's timings, 8000 notes of ~13 kB):

| `opt-level`              | Binary  | `query_notes` | Cookie jar (500) | Argon2 unlock | Prettier 13 kB p95 | 1 MB of TS coloured |
| ------------------------ | ------- | ------------- | ---------------- | ------------- | ------------------ | ------------------- |
| **3 (kept)**             | 78.6 MB | 697 ms        | 0.63 ms          | 163 ms        | 653 ms             | 2.1 s               |
| 2                        | 76.0 MB | 744 ms        | 0.84 ms          | 152 ms        | 598 ms             | —                   |
| `s`, C code and KDF at 3 | 62.4 MB | 955 ms        | 1.09 ms          | 220 ms        | 662 ms             | 2.3 s               |
| `s`                      | 61.0 MB | —             | —                | —             | 788 ms             | 3.2 s               |
| `z`                      | 57.2 MB | —             | —                | —             | 813 ms             | 3.1 s               |

- **Rejected: `s`, `z` and 2.** A fifth to a quarter off the binary costs the core a third more on
  every query and the cookie jar three quarters more; 2 buys 3 % for up to a third on the same
  paths. The packages are compressed anyway: the AppImage is 40.7 MB, the `.deb` 33.5 MB, the
  `.rpm` 25.9 MB.
- **Rejected: an `opt-level` per crate under `s`.** It reaches the C compiled by `cc` (QuickJS,
  onig, SQLite), whose speed came back, but **not Rust code under fat LTO**: Argon2 and BLAKE2
  left at 3 were still 35 % slower.
- **`panic = "abort"`**: unwinding cost 20 MB on Windows — its cleanup code 11.7 MB and
  its tables 8.4 MB, in the linker's map —, kept only so the db queue and the compute pool could
  catch a panic and carry on; a panic now ends the process from its hook (D18).
- **No diagram renderer** (D2): `merman` and the 51 crates only it pulled were 16.6 MB of code.
  Without it and with `abort`, the Windows binary is about 43 MB.
- **Where the size is** (the linker's map of 1.0.1, Windows): the interface 8 MB, the core
  4.3 MB, SQLite and Diesel 2.2 MB, `wgpu` and `naga` 4.1 MB, `egui` 1.4 MB, tokio 1 MB,
  QuickJS 0.85 MB, `serde_json` 0.72 MB, `psl` 0.64 MB, no other crate above 0.6 MB; the
  embedded assets 6.4 MB (Prettier 2.4 MB, Noto Emoji 1.9 MB, the request-script libraries
  1.1 MB, the syntaxes 0.94 MB). A `wgpu` backend left out would save under 1 MB and lose a GPU.
- **Memory at rest** (Windows 11, two GPUs, an empty profile at the gate, measured from outside
  the process on a desktop of its own): eframe's setup holds 164 MB of private working set, 447 MB
  committed and 253 MB of video memory; one API and small blocks (`app::renderer`, → "The
  binary, its profile and its window") take it to 111 MB, 215 MB and 76 MB. The application's
  own heap is about 25 MB of it; the rest is the drivers'. OpenGL alone would be 56 MB, but its
  driver is the one wgpu tests least on Windows.
- **Duplicates that stay**, each pulled by a dependency: `reqwest` 0.12 (the updater client),
  `dirs` 5 and 6 (the updater, `auto-launch`), `calloop` and `smithay-client-toolkit` (winit
  against the clipboard), and build-time crates.
- **Never in a release**: `egui_inspection` (the `e2e` flavour), `puffin` and `puffin_http`
  (`profiling`). `lint-rust` fails if the default build of `app` links any of them.

### How far back an upgrade reaches

**A release opens in place the libraries of 0.2.0 and later.** Code that exists only to carry
an older install forward is removed once it falls outside that line, and the release notes
say so. An older library goes through an intermediate version — 0.4 still adopts every older
shape — or through an export and an import.

What is still carried forward: a library from before the registry is gathered into
`libraries/<id>/` the first time the registry is read (`libraries::registry`'s `gather`, best
effort, run again over what is left). The library-scoped preferences such an install kept in the
application's file are not moved: a library with a space and no samples mark is marked, never
seeded again. A library written in the clear (before 0.2.0) has no key file: the gate reads it as
`KeyMissing` and offers to set it aside (→ "The gate").
