# Libraries

A library on the disk: encryption at rest and its gate, several libraries and their registry, the two scopes of preference, the copies, attachments and import/export. [Home](README.md)

## Encryption at rest

The library is sealed with a key derived from a passphrase typed once per launch. Nothing
is kept of it: no keychain, no "remember me", no recovery — the semantics of a KeePass file,
and the same consequence.

### Why not SQLCipher

Measured rather than assumed. SQLCipher encrypts every 4 KiB page with AES-256-CBC and
authenticates it with HMAC-SHA512; on the 8000-note benchmark corpus that costs ~112 ms on
`query_notes`, 88% of it in the HMAC. It also has to be built — the crate wants a vendored
OpenSSL, which means a C toolchain in CI on every platform, for every build.

Sealing values instead costs ~28 ms on the same corpus, four times less, because it seals
what a reader would want rather than every byte the file system moves. The crates are pure
Rust (`aes-gcm`, `argon2`, `getrandom`, `zeroize`): no `build.rs`, no C, nothing added to a
CI build. On a realistic library (~2 MB) the sealing costs well under a millisecond.

### What is sealed, and what is not

**Sealed is what was typed or answered; plain is what SQL filters, sorts, groups and joins on.**
Sealing the second would move every query into Rust over the whole corpus. The table is every
column of `db/schema.rs`, read one by one: a column added there is added here.

| Table                 | Sealed                                                                            | Plain                                                                                                                                                       |
| --------------------- | --------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `spaces`              | `name`                                                                            | `id`, `pinned`                                                                                                                                              |
| `folders`             | `name`                                                                            | `id`, `space_id`, `colour`, `created_at`, the board's `x`, `y`, `w`, `h`                                                                                    |
| `notes`               | `title`, `content`, `source`                                                      | `id`, `space_id`, `folder_id`, `kind`, `language`, `priority`, `pinned`, `created_at`, `updated_at`, `deleted_at`, `lifecycle_kind`, `lifecycle_expires_at` |
| `note_positions`      | —                                                                                 | `note_id`, `x`, `y`                                                                                                                                         |
| `note_tags`           | —                                                                                 | `note_id`, `tag`                                                                                                                                            |
| `note_items`          | `text`                                                                            | `note_id`, `position`, `done`                                                                                                                               |
| `note_revisions`      | `content`                                                                         | `id`, `note_id`, `taken_at`                                                                                                                                 |
| `note_placeholders`   | `value`                                                                           | `note_id`, `name`                                                                                                                                           |
| `global_placeholders` | `value`                                                                           | `name`                                                                                                                                                      |
| `attachments`         | `file_name`, and the file itself, bytes and all                                   | `id`, `note_id`, `mime_type`, `byte_size`, `created_at`                                                                                                     |
| `http_collections`    | `name`, `settings` (auth, headers, transport)                                     | `id`, `position`, `created_at`                                                                                                                              |
| `http_folders`        | `name`, `settings`                                                                | `id`, `collection_id`, `parent_id`, `position`, `created_at`                                                                                                |
| `http_requests`       | `name`, `document` (URL, parameters, headers, body, auth, and the rest)           | `id`, `collection_id`, `folder_id`, `position`, `created_at`, `updated_at`, and ⚠️ `kind`, `method`                                                         |
| `http_history`        | `summary` (name, URL, method, status, time, size, failure, environment), `record` | `id`, `sent_at`, `request_id`                                                                                                                               |
| `http_cookies`        | `cookie` (name, value, domain, path, flags)                                       | `id`, `expires_at`                                                                                                                                          |
| `http_environments`   | `document` (name, colour, protection, variables and their values)                 | `id`, `kind` (`globals` or `environment`), `position`, `created_at`                                                                                         |

⚠️ **What a reader of the raw file learns, with no key.** Of the notes: their number and the
shape of the spaces and folders they hang in, every instant, each note's language, kind, pin
and item states, every tag and `{{field}}` name, each attachment's type and size. Of the HTTP
side: how many collections, folders and requests there are, how they nest and in which order,
when each was created and each request last saved, and each request's kind and method; when
each send was made and from which request — not to where, nor how it ended; how many cookies
the jar holds and when each expires — not for which site; how many environments there are
and when each was made — not their names nor what they hold. And everywhere the **length** of
every sealed value: AES-GCM hides no length. `docs/security.md` lists it for the people deciding
what to keep here.

⚠️ **`http_requests.kind` and `.method` are plain for no query**: the tree is read whole and
ordered in Rust. Sealing them is moving them into `document`, and the rows already written
cannot follow by SQL, which holds no key: it is a pass in Rust at unlock, over every request.
Left as it is, and written here so that it is a decision: what the two give away is « four
`POST`s and a WebSocket in this folder ». The history's method and status were the same case
with a cost of nothing — a history is thirty days of sends — and are sealed (migration 17).

**Beside the database.** `libraries.json` (the libraries' names) and both `preferences.json`
are plain. A preference holds a setting or an id, never what a note or a request holds:
`devnotes.notes.http.tabs` is the ids of the requests left open — one never saved has no id
and is not written at all —, `devnotes.notes.http.collapsed` those of the folded rows,
`recentTools` those of the tools; a tool keeps none of its inputs. The logs carry no URL, no
header, no body and no cookie; a failure names its code. An answer's body stays in memory: the
only file is the one « Enregistrer dans un fichier » is asked for, staged beside it and removed
when the write fails. A backup is the library copied: nothing more in the clear than in it. A
`.devnotes` archive holds the notes, not the HTTP side.

Two tests read the file rather than the API, and assert exactly this split:
`a_note_is_not_readable_in_the_file_it_was_written_to` (`tests/notes.rs`) and
`nothing_typed_or_answered_is_readable_in_the_file_it_was_written_to` (`tests/http.rs`) — a
collection, a folder, a request for each kind of auth, a send with its answer and a cookie,
every string of which carries one marker the raw bytes must not hold.
`http-tabs.store.spec.ts` holds the same for the preferences.

### What this protects against, and what it does not

The threat is a file read at rest: a stolen laptop, a copied profile directory, a backup
that ended up somewhere it should not have. Against that, a value is unreadable and a
tampered one is refused rather than decrypted into nonsense.

⚠️ It is **not** a defence against someone who can write to the file while you are away.
A sealed value is authenticated on its own and not bound to the row it sits in — no
associated data — so a value could be moved from one row to another and its tag would
still verify. Binding it would mean threading the row identity through every seal and open
call in the stores; it buys nothing against the threat above, where the attacker reads the
file rather than edits it and hands it back.

⚠️ Nor is it a defence against a machine already compromised while DevNotes runs. Since the
notes index (« The notes index »), **the whole open library is in memory in the clear** for as
long as it is open: every note's title, body, source, tags, items and field values, their folded
copies, the folder names and the global `{{field}}` values. That changes nothing at rest — no
index is ever written to disk, and a cache sealed on disk would be a new file format — but it
changes what a read of the process's memory reveals: no longer the notes a search happened to
open, but all of them. What is done about it:

- an index entry wipes its texts when it is dropped (`zeroize`), and so do the folder names
  and global values the index replaces or drops;
- the index is emptied when another library is opened, when a copy is restored, and when the
  application exits (`Engine::wipe_index`, queued by `DevNotesApp::on_exit` behind the last write);
- nothing of it is logged, nor sent in an event (`IndexProgress` carries two counts).

What is not: the copies a view makes are ordinary `String`s, dropped unwiped, as before the
index — the notes `query_notes` matched and the previews it sent, the note open in the editor.
Pages of the heap can reach swap, a hibernation image or a crash dump, wiped or not, and a
process killed before its exit frees its memory without wiping it. The key is in the
process's memory for the length of the session. **There is no « lock » action, and the
migration adds none**: the vault has `vault_state`, `create_vault`, `unlock_vault` and
`change_passphrase`, nothing that closes a library short of opening another or quitting.

### The pieces

- **`vault/key.rs`** — `Vault`: the key, and the two operations. Argon2id (`Cost`: 64 MiB,
  3 passes, 1 lane — 1.16 s on the development machine, which is the point of it) and
  AES-256-GCM with a fresh 96-bit nonce per write, laid out `nonce || ciphertext || tag`,
  base64 for a TEXT column and raw bytes for a file. The key is a `Zeroizing<[u8; 32]>` and
  the hand-written `Debug` prints `Vault(…)`, so it cannot reach a log line.
- **`vault/file.rs`** — `vault.json` beside the database: format version, KDF parameters,
  salt, and **the library's key sealed under the phrase**. ⚠️ The phrase does not derive the
  key the notes are sealed with, it wraps it: the key is random, and a new phrase re-wraps
  the same one. That is what makes a passphrase change a hundred bytes of rewriting rather
  than re-encrypting every note and every attachment — an operation that could not be
  atomic across the database and the files, and would leave a half-readable library if it
  stopped halfway. Opening the wrapped key is also the check: a phrase that fails to open
  it is the wrong phrase, said by the authentication tag, so there is no separate check
  value to attack. Written staged-then-renamed, and `create` refuses to overwrite one.

  ⚠️ The other side of that coin, and the reason it is worth writing down: changing the
  passphrase answers a phrase somebody **learned**, never a key somebody **took**. Whoever
  got hold of the unwrapped key keeps it, exactly as with LUKS or KeePass.

- **`create_vault` refuses a database it finds without a key file.** That is a library
  that lost its key — or one written in the clear before 0.2.0, which is no longer sealed in
  place (see "How far back an upgrade reaches"). A new key over it would open nothing it
  holds, so it answers `LibraryDamaged`, which the gate offers to set aside.
- **`db.rs`** — `Library` carries the `SqliteConnection` **and** the `Vault`, and derefs to
  the connection so the store functions did not have to grow an argument. `split()` hands
  the two fields over separately where the borrow checker needs both at once, and
  `Db = Mutex<Option<Library>>` is empty until `unlock_vault` fills it — a command that
  runs before the unlock answers `StorageError::Locked` rather than reading a database
  nobody opened.

### The gate

`vault_state` answers `absent` / `locked` / `unlocked` / `keyMissing`; `startApplication()` awaits it before the
first render and `app.component.html` puts `VaultGateComponent` in front of the notes page.
⚠️ It does not hide the page, it never creates it — which is what keeps every store free of a
"locked" branch: the canvas queries notes the moment it mounts, and nothing would be there
to answer.

⚠️ The unlocked state lives in Rust and not in the front end: a page reload must not ask
again for a library this process already has open. That is also what keeps `reopenSession()`
working in the end-to-end suite, where the front end reboots and the process does not.

⚠️ **A database without its key file is `keyMissing`, never `absent`.** The file can go missing
in ordinary ways — copied without it, dropped by a sync client — and `absent` would send the
gate to ask for a new phrase over notes no new key opens. The gate shows a panel of its own
instead: put a copy of `vault.json` back, or set the library aside (`set_aside_damaged_library`,
which leaves the key file alone and so comes back `absent`). `vault::create` refuses the same
case on its own, a command being reachable from more than the gate.

Every passphrase field is `autocomplete="off"`: a WebView carries no password manager to fill
or save one — they are browser extensions — so `new-password` / `current-password` would
promise what nothing delivers. A phrase kept in a manager is pasted. One "Afficher" toggle (`aria-pressed`, the
input's `type` flipped rather than a second plain-text field) shows both fields at once, and
on creation the minimum is the field's description from the start rather than a complaint
after the first character.

**The cost in a key file, or in a protected export's recipe, is bounded before anything is
derived** (`vault::file::bounded`: at most 1 GiB, 16 passes, 16 lanes). They are the inputs an
attacker can write, and read unbounded one is a multi-gigabyte allocation or an hour of hashing on
the database thread, at every unlock or at the import of a forged file.

### The gate, drawn

`ui::gate` is the first screen of a launch and of every library switch: nothing else is drawn
until the library is open. `Gate` asks the vault's state and the registry, and draws one panel
in the middle of the window (`surface`, 420 px, 28 px inside), naming its library — a choice menu
when there are several — then asking what it needs: a phrase **twice, held to
`vault::MINIMUM_LENGTH` (12)** for a library that has none yet; the phrase **at any length** to
unlock one; nothing but « set it aside » for a damaged or keyless one; a confirmation before
archiving one whose phrase is forgotten. A wrong phrase says so on the problem line, whose room
is kept so the button never moves; `LibraryDamaged` turns the form into the damaged panel.
Opening another library re-asks everything and resets the library scope.

⚠️ **The phrase is typed into `gate::passphrase::PassphraseField`, never egui's `TextEdit`**,
which keeps an undo history in egui's memory. The field keeps nothing of its own: the text is a
`Zeroizing<String>` the gate's view owns, typed at its end (letters, a paste, an input method's
committed text, Backspace; Enter submits), and `passphrase::take` hands it to the core and
leaves the field empty — the core wipes it once used. A test types a phrase and looks for it in
egui's memory and in the AccessKit tree. `gate::prompt` is the same field in a modal on the
`Passphrase` rung, for a file sealed with a phrase of its own (protect: the floor and twice;
unlock: any length).

The index fills behind the gate after an unlock (`IndexProgress`, `IndexReady`), and `Gate` keeps
how far it got: the views say they are partial until it is whole.

### The floor

**Twelve characters, for a phrase being chosen.** `vault::MINIMUM_LENGTH` crosses as
`MINIMUM_PASSPHRASE_LENGTH`, and `vault::validate` holds it in Rust for a new library, a
changed phrase and a protected export — the export being the one file meant to travel, it faces
the same offline guessing. A length and nothing else: composition rules push people towards one
memorable pattern, and a strength meter is a dependency and a chunk of bundle.

**Not at unlock.** The gate and the import prompt check nothing but emptiness: a wrong phrase
is the key file's to refuse whatever its length, and a length hint on a phrase the user already
has is noise.

⚠️ **The floor is a length, not a `Cost`.** Argon2id makes each guess expensive; only the length
makes the guesses many, and only the second grows exponentially. At 64 MiB a GPU runs about
VRAM ÷ 64 MiB guesses in parallel — on the order of a thousand a second on one consumer card, an
estimate from memory bandwidth rather than a measurement — against the 25–30 bits a human-chosen
eight characters really carries: days, not years. The parameters travel in the key file so that
they can be raised later; re-keying is a different job.

### Changing the passphrase

`change_passphrase` (from Préférences → Sécurité) unlocks with the current phrase, then
rewrites the key file with a fresh salt and the same library key wrapped under the new
one. ⚠️ It refuses before writing anything when the current phrase is wrong — a change
that took it on trust would lock the library behind a phrase nobody chose. The open
session is untouched: the key in memory is the one that was already there.

⚠️ The command asks for the connection only to check that the library is open, then
releases it: holding the mutex across the derivations would freeze every other command.

⚠️ **Rewriting the live key file alone revoked nothing**, which is the whole of #157. A
change is the gesture somebody makes when they think the old phrase leaked — and every
retained backup kept a key file of its own, still wrapped under it, inside the same profile
directory the library is in. Whoever copied the profile copied every phrase the user had
ever retired, and the envelope means **one master key for the life of the library**, so any
key file ever written is a permanent escrow for it. A note written _after_ the change opened
under a phrase abandoned before it.

So `backup::copies::rewrap` is the second half, and `vault::gate::change` is the one place that holds
both. Three things decide its shape:

- It writes the key it is **given** rather than opening each copy with the phrase being
  retired. A backup's file wraps that same master key whatever phrase was current when it
  was taken, so this retires **every** abandoned phrase at once — including one from three
  changes ago, which could never have been opened with the current phrase to be rewrapped
  the obvious way.
- **The live file first.** If it cannot be written the whole change fails having touched
  nothing; it is the only one whose loss is fatal. Each copy then goes through the same
  staged-then-renamed write, so a copy is atomic for itself even though the set is not.
- A copy it cannot rewrite is **counted, not fatal**. Refusing to rotate the phrase because
  one backup's file is locked would block the revocation at the moment it is asked for.
  `PassphraseChange { backupsRewrapped, backupsLeft }` crosses the bridge and `VaultStore`
  turns it into one of three sentences — the report comes from the store and not from the
  dialog, which closes on the click.

⚠️ `damaged/` is deliberately absent: `recovery::set_aside` leaves `vault.json` where it is,
so a set-aside library has no wrapping of its own to retire and opens under the new phrase
like the live one. And the dialog says the part the application cannot act on — a key file
the user copied elsewhere still opens with the old phrase, and only the user knows about it.

## Several libraries, and the registry beside them

There used to be exactly one library and its address was compiled in. `app_data_dir()` for
the directory, `devnotes.sqlite3` for the database, `attachments/` and `backups/` beside
it — four names that are the **address of a library** rather than decoration.

```
data_dir()/com.devnotes.app/
  libraries.json          ← the registry: the list, and which one is open
  preferences.json        ← the application's preferences
  open/                   ← decrypted attachment copies, every library's
  libraries/
    <id>/
      devnotes.sqlite3    vault.json      preferences.json
      attachments/  backups/  damaged/  archived/  replaced/
```

⚠️ **The registry is beside the libraries and no library owns it.** One that is deleted,
moved by hand or sealed under a forgotten passphrase takes nothing else with it — which is
exactly the situation #252 is about, seen from the other end.

⚠️ **Every library has the same shape**, including the one that was already there:
`libraries::registry::gather` moves it — database, sidecars, key file, attachments and the four
directories a library accumulates — into `libraries/<id>/` the first time the registry is
read. That move is best effort and never fatal, and the same move runs again over whatever
is left, so a half-finished one is picked up by the next launch. Uniformity is what makes
the first library deletable like any other and keeps the profile root down to two files.

**An open library carries its own directory.** `db::open` receives the database path, so
`Library::directory()` is its parent, and every command behind the gate — attachments,
export and import, the trash purge, the backups, the passphrase change — asks the library it
already locked. ⚠️ `libraries::open_directory(app)` reads and parses `libraries.json` on
every call, so it is kept for what runs while **no** library is open: `vault_state`,
`create_vault`, `unlock_vault` and the recovery commands. Reading the thumbnail of a
screenshot used to pay that lookup plus two `create_dir_all`; `attachments/` is now created
once, by `vault::gate::install`. A module that reaches for `Paths::profile` directly writes
into the profile, which holds no library. The one directory that lives there on purpose is
`open/`, the decrypted attachment copies: they are ephemeral and swept wholesale, and one
directory means one sweep catches every library's leftovers.

**Switching is a full teardown.** `open_library` empties the connection `Mutex` under the same
lock every other command takes, then `AppState::reset_library_scope` drops what belonged to the
library, panels included. The vault state lives in the core, so the window comes back on the gate
of the library just opened. ⚠️ The other
library has its own passphrase, and asking for it is the only proof the right one is open.

⚠️ **A reload, not a gate over the same stores.** Destroying the notes page is not enough: every
store is `providedIn: 'root'` and outlives it. `SpacesStore` loads once and nothing
reloaded it on a switch, so going back to a library that was already seeded left the rail
listing the other library's spaces and the board asking this database about a space it had
never held (#318) — with the selection, the retained views and the undo record behind them.
Resetting each store by hand was the alternative and was refused: a dozen stores to wire,
and the next one to forget brings the bug back. The cost is the reload itself, and the dark
base showing for as long as it does at every launch.

⚠️ **The gate says which library it asks for, and offers the others.** The File menu is
gated on an open library, so before this the gate asked for _a_ phrase and the only way to
another library was to open the wrong one first. A line at the head of every panel — form,
forgotten phrase, damaged file — names it; with several, that line is a choice menu calling
`openLibrary`, which reloads like any other switch. The one library that predates names
gets no line: "Library: Library" says nothing.

⚠️ **Creating opens.** One gesture rather than two: you have just named it, so you want to
be in it, and the gate then asks for a phrase exactly as a first launch does. The surprise
would be staying where you were.

⚠️ **Neither the open library nor the last one can be deleted**, refused in Rust _and_ in
the store — a command is reachable from more than the interface. Deleting files under a
live connection is how a library that was merely unwanted takes the process down; deleting
the last leaves the gate with nothing to offer, and the next read of the registry would
adopt an empty profile as a library nobody asked for. The deletion itself gets the
treatment emptying the trash gets: a sentence naming what goes, and a confirm somewhere
other than the button that fired it.

⚠️ The registry is **written durably**, like an export file and the key file
(`engine::durable`): staged, flushed to the disk, renamed, then its folder flushed on Unix.
`fs::write` truncates first, so a disk that fills mid-write would leave a registry naming no
libraries at all; and without the flush, a power cut can leave the renamed file empty.
⚠️ **A registry that does not read is never written over** (`registry::rebuilt`): an absent
file is a first launch, an unreadable one is moved aside as `libraries.json.unreadable-<when>`
and the list made again from the folders under `libraries/` that hold one. Their names were in
the file: they come back unnamed.

## Two scopes of preference, one prefix apart

A preference belongs to the **application** or to the **library**, and the line is one
prefix: ⚠️ **`devnotes.notes.*` is the library's, everything else is the application's.**

|                             | file                                        | holds                                                                                                |
| --------------------------- | ------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `PreferencesService`        | `preferences.json`, at the profile root     | theme, language, density, the keys, the tray, autostart, the window, `automaticBackups`              |
| `LibraryPreferencesService` | `preferences.json`, inside the open library | the samples marker, the space and folder it was left on, each space's view, the cards' preview lines |

Both extend `KeyValueStore`, which holds the synchronous cache and the plugin's own
loading — the API stays synchronous where the plugin's is not, because a preference is read
when a component is constructed and an async read would show the interface in one state
then the other.

**The space and the folder a library was left on** (`devnotes.notes.activeSpace`,
`devnotes.notes.activeFolder`) are written on every choice and read when the notes page opens —
before, the library's file is not open, and the title bar has already built `SpacesStore`. A
space or a folder gone since falls back on « Tous les espaces » or every note by itself. The
first launch's own pick of the seeded space is shown, not remembered: nothing was chosen yet.

⚠️ `automaticBackups` stays with the application deliberately: "copy my libraries at
launch" is a habit rather than a property of one corpus. The interface reads it with the
others and hands the core a plain flag (`Engine::keep_launch_copies`) at start and at each
apply, before any unlock reads it: the core reads no file whose format is the interface's.

⚠️ `LibraryPreferencesService` is re-opened on **every** switch, where the application's is
opened once. A space id means nothing in another library, and a samples marker carried
across would leave a fresh library empty with no way to create a note — a note needs a
space.

⚠️ It also **adopts** the library-scoped keys out of the application's file, once. Every
install before the registry kept both scopes in one, and without the adoption the first
launch after the upgrade re-seeds a library that is full.

⚠️ The word "library" was already taken on screen: the sidebar rail was labelled
_Bibliothèque_ while listing **spaces**. It now says _Espaces_, which is what it lists, and
the name is free for what the whole codebase already calls a library — the database, the
vault, "the library is locked".

⚠️ `25-libraries.e2e.ts` is **last**, after `24-forgotten-passphrase`: that one archives
the library and leaves the gate asking for a phrase on a fresh one, which is the state this
file needs. It ends on a gate too, so nothing may be filed after it.

## The copies, and putting one back

`backup::copies::rotate` takes one at unlock, before the sweeps, into `backups/<stamp>/`: a
`VACUUM INTO` of the database plus its key file and `attachments/`, at most one a day, the
last `KEEP` kept. The attachments are **hard-linked** (`backup::copies::link_files`), sealed under the
key the copied `vault.json` wraps, so nothing is re-sealed. The copy runs inside
`unlock_vault`, under the lock: duplicating the bytes there would hold the gate for as long
as they take, and make `backups/` `KEEP` times the attachments. A link is free and
safe because an attachment is **never rewritten**: a new one is a new id, an import remaps the
id, and a purge or the orphan sweep only unlinks — so a file deleted from the library stays
whole in the copies. `backups/` sits inside the library's directory, on the same volume; a
file system that refuses a link (FAT32, exFAT, some network shares) gets a copy instead.
⚠️ A name already in the target is **left alone**, never copied over: it is the same
attachment and often the very same file, and `std::fs::copy` onto a link to its own source
truncates the bytes it is about to read. A restore that could not move the live
`attachments/` aside links into it, which is when that happens. What a link does not do is
protect against the file being damaged on disk; a copy on the same disk barely did either.
None of that used to be visible. There was no list, no date, no size, no way to put one
back, and the switch that controls it stood with nothing beside it — a safety net nobody
can see is one nobody trusts, and one nobody can use.

The **Sécurité** page now says it where the application can be read from: what the copies
are, where they live, how many are kept, and what they do **not** cover — a copy inside
the profile answers an emptied trash, a botched update or a slip of the hand, not a dead
disk — and that the attached files are linked rather than duplicated.

`list_backups` answers `Backup { id, takenAt, bytes, openable }`, newest first. `bytes` is
the database alone: the attachments are shared with the library and the other copies, and
counting them in each would make three copies look like three times the disk. ⚠️
`openable` is the key file: a copy without one opens for nobody, so it is **listed and
never offered** — proposing it would be proposing to lose the library for nothing. ⚠️
`bytes` crosses as `f64`, which specta types as nullable because JSON cannot carry `NaN`;
`backups.repository.ts` puts that back, alongside the ISO instant.

**Restoring is the one gesture in the application that replaces a whole corpus**, and it
is built like it.

- ⚠️ `restore_backup` empties the connection `Mutex` **before a single file moves**, under
  the same lock every other command takes. Renaming a database out from under a live
  connection is how a working library becomes a lost one.
- ⚠️ `backup::copies::replace` moves the live database **and** `vault.json` into
  `replaced/<timestamp>/` before copying the chosen pair in, and moves them back if the
  copy fails. A failed restore must never leave no library at all. Nothing is deleted: a
  folder with a date on it is the difference between a mistake and a loss.
- ⚠️ `vault.json` travels, unlike `recovery::set_aside` where it deliberately stays. The
  copy brings its own wrapping, and a database from one wrapping with a key from another
  opens nothing.
- ⚠️ `attachments/` follows the copy. The live directory goes into
  `replaced/<timestamp>/` with the database — an attachment added since is kept there, not
  lost — and the copy's is linked back.
- ⚠️ The id is matched against the listing rather than joined onto `backups/`. It comes
  from the front end, and `../2026-01-01_00-00-00` joins to a path outside the directory
  whose file name still parses as a stamp.

Afterwards every command answers `Locked`, and the page reloads to the gate, as opening
another library does: a `VaultStore.load()` over the same stores, all `providedIn: 'root'`,
carried the replaced library's notes, undo record and open Preferences past the unlock. The
restored copy needs a passphrase, and asking for it is the only proof the right file is in
place. Where the replaced files went is what `restore_backup` answers: the gate says it.

⚠️ `BackupsState` follows the shape the tag manager and the trash already use: `ask()`
only **proposes**, `pending()` names which copy, and the confirmation is what writes. A library
archived, set aside or restored loses its samples mark: its successor holds no space, where no
note can be created, and the next open seeds only where there is none. The trigger is replaced by that sentence and the confirm sits somewhere else
— a second click on the button that fired it is the guard a double click defeats. The
strip scrolls itself into view, because it replaces a trigger further down a panel that
scrolls and would otherwise appear below the fold.

Journey 12 goes through that gate for real: it replaces the library, unlocks the copy, and finds
the note erased and nothing written after the copy.

## Attachments, and the one plaintext copy

The bytes are sealed on the way in (`attachments::files::store_new`) and opened in memory
on the way out: `read_attachment` decrypts into the `data:` URI the preview already used,
and `save_attachment` writes plaintext where the user chose to put it. The three read commands
hold the lock for the lookup alone (`attachments::files::read_outside_lock`): the file is read
and opened after it, the key travelling as `Library::shared_vault`, since up to 10 MiB read
and decrypted is time every other command would spend waiting.

⚠️ `open_attachment` is the exception, and a deliberate one: the program that opens a
document reads it from disk, so DevNotes writes a decrypted copy under `app_data_dir()/open/`
and opens that — one click, as before. The copy is `<id>/<its own name>` (`Attachment::opened_copy`):
the viewer shows the name the user knows, and two of one name do not meet. Those copies are swept on the way out
(`DevNotesApp::on_exit`) and again at every launch, which is what covers one another application
still held, and a crash. ⚠️ The profile and **not** the OS temporary directory: that one is
shared with every account on the machine, where the copy would be readable by all of them
and a directory somebody else created first would be theirs rather than ours.

## Import, export and copying out

- **Export writes an archive**, `.devnotes`, which is a zip: `bundle.json` at the root
  (`transfer::model::Bundle` — a version, an instant, the spaces cited, the notes and the
  attachment records) and one entry per attachment under `attachments/`, named by its
  `stored_name`. The bundle is deflated, being repetitive text; the attachments are stored as
  they are, a PNG being compressed already. The format reuses the domain types rather than
  duplicating them, so a field added to `Note` is exported without anyone thinking about it.
  Only the spaces actually cited travel: exporting one space should not recreate a whole tree
  on the other side.
- **The file is written and read off the db queue** (1.0.2): an export reads its rows there,
  then opens, seals and zips every attachment on a blocking thread with the key alone
  (`Library::shared_vault`); an import reads and opens the file there before it merges on the
  queue; adding an attachment reads its source there. A large export held every other command
  for its length (20 s for 160 MB in a debug build). `export_notes`, `import_notes` and
  `attach_file` are therefore network-shaped (`Arc<Engine>`, `Backend::spawn`). The file is
  staged then renamed, so a window closed in the middle leaves no half export.
- **⚠️ An export can be sealed, and with a key of its own.** The library key is derived
  from the passphrase typed at launch and never leaves the machine; an export is the one
  file meant to reach another one, so `transfer/protect.rs` derives a second key from a
  phrase the user gives that file, and writes the recipe (version, algorithm, cost, salt)
  in the clear beside the payload — a salt is not a secret, and a reader has to know how
  to derive before it can ask anything else. The sealed `bundle.sealed` **replaces**
  `bundle.json` rather than sitting beside it, or a reader that could not open it would
  quietly fall back on a bundle in the clear. Attachments are opened under the library key
  and resealed under the export’s, so the file is openable by whoever was given the
  phrase and by nobody else.
- **⚠️ An unprotected export is still written, and is still plaintext.** Refusing one would
  break the portability the exchange format exists for. What the interface owes the user
  instead is to ask which of the two it is about to write (`PassphrasePromptComponent`,
  with the warning beside the button) and to say which one it wrote — `ExportReport.protected`
  picks the message. On the way in, `export_is_protected` is what lets the prompt appear
  before the import starts rather than as a failure after it; a refused phrase asks again
  rather than failing, since it is the ordinary answer to a typo.
- **⚠️ Base64 inside the JSON was the obvious alternative and was refused.** It costs a third
  more bytes, and the import path holds the file as a `String`, then a `serde_json::Value`,
  then a `Bundle` — three copies of every screenshot in memory, which a library of a hundred
  captures turns into a gigabyte. `file::Payload` hands entries over one at a time instead.
- **⚠️ A new DevNotes reads an old file; an old DevNotes does not read a new one.** `file::read`
  sniffs the zip magic and falls back to parsing the whole file as JSON, so every `.json`
  export written before the archive still imports. The picker keeps `json` among its
  extensions on the way in for exactly that reason, and offers only `devnotes` on the way out.
  `FORMAT_VERSION` is untouched: the container changed, the data shape did not.
- **Import merges, it never replaces.** Spaces are matched by name, case-insensitively, and a
  note whose id is already taken is counted as skipped rather than overwritten — so the same
  file can be imported twice without duplicating anything. A bundle from a newer format
  version is refused outright rather than half-read.
- **An attachment comes back only with a note that actually arrived.** One belonging to a
  skipped note is already in the library. ⚠️ The file is written **before** the record, the
  rule `attachments.rs` already holds — a record without a file is a broken thumbnail, where
  a file without a record is swept at the next startup, which is also what collects these if
  the transaction rolls back. A record the archive names but does not carry is counted in
  `attachments_missing` rather than swallowed: the note arrives with a preview that will stay
  empty, and the report is the only thing that explains it.
- **What arrives is sealed and measured, never trusted.** The bytes go through
  `sealed::write_sealed` like every other writer on that directory — in the clear it would
  sit readable beside a sealed library, and never open — and the record's `byte_size` is the
  length that arrived, not the one the file declared.
- **An archive entry is read under a ceiling.** `bundle.json` and the recipe may expand to a
  hundred times their compressed size, with a 64 MiB floor so a small entry is never refused over
  its ratio: a guard against a decompression bomb, not against a large export, which grows
  with the corpus. An attachment is read up to `MAX_BYTES` (plus the seal's overhead when the
  file is protected); past it, it is counted in `attachments_missing` and the note still
  arrives.
- **Copying out stops at the clipboard.** `share_notes` renders the selection as Markdown
  (heading, space, context, tags, then a fenced block). The fence is longer than the longest
  run of backticks in the content, otherwise a note that already contains a Markdown block
  would cut its own in half. The menu entry names the format — "Copier la sélection en
  Markdown" — because a format nobody asked for is a surprise, not a feature.

⚠️ **Every one of these reports, including when it changed nothing.** Exporting then
re-importing at once is the first thing anyone tries, and it legitimately imports zero notes:
every id is already there. Without a message that outcome is indistinguishable from a
failure, so `TransferStore` pushes a distinct `file.importedNothing` for it, and an export
names the file it wrote. **An export of nothing is said first**: `count_export` answers how many notes
the scope holds before the save dialog, so an empty space asks for no place and no phrase, and
`export_notes` writes no file for a bundle with no note. The report goes to `StatusNotifier` (`core/services/notifications/`), rendered
under the titlebar by `StatusToastComponent` — not inside the menu, which closes on the click
and which a native file dialog covers anyway.

`transfer::collect` and `transfer::merge` take a `&mut SqliteConnection` rather than living
inside the commands, which is what makes the round trip testable (`tests/transfer.rs`) without
a Tauri runtime.

The file itself is written and read **in Rust**: the serialisation is the domain's, and
sending it across the bridge to be reassembled in TypeScript would mean a second format to
keep in step. The front-end only picks a path, through `FileDialogService`.
