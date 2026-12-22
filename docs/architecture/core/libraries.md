# Libraries

A library on the disk: how it is sealed and opened, several of them and their registry, the two
scopes of preference, the copies, attachments, import and export. [Home](../README.md)

**In short**

- A library is a folder: its database, its key file, its attachments and its copies.
- Values typed or answered are **sealed** (AES-256-GCM); what SQL filters on stays plain.
- The passphrase **wraps** a random key: changing it rewrites a hundred bytes, not the library.
- Nothing answers until the gate unlocks a library; switching library is a full teardown.
- Every file is written staged, flushed and renamed (`engine::durable`).

## Encryption at rest

The library is sealed with a key the passphrase unwraps once a launch. Nothing is kept of the
phrase: no keychain, no « remember me », no recovery.

### Why not SQLCipher

Measured. SQLCipher encrypts and authenticates every 4 KiB page: ~112 ms on `query_notes` over
the 8 000-note corpus, 88 % of it in the HMAC, and a vendored OpenSSL to build on every CI
system. Sealing values costs ~28 ms on the same corpus, in pure Rust (`aes-gcm`, `argon2`,
`getrandom`, `zeroize`): no C, no `build.rs`.

### What is sealed, and what is not

**Sealed is what was typed or answered; plain is what SQL filters, sorts, groups and joins on.**
Sealing the second would move every query into Rust over the whole corpus. The table is every
column of `db/schema.rs`: a column added there is added here.

| Table                 | Sealed                                                                            | Plain                                                                                                                                                       |
| --------------------- | --------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `spaces`              | `name`                                                                            | `id`, `pinned`                                                                                                                                              |
| `folders`             | `name`                                                                            | `id`, `space_id`, `parent_id`, `colour`, `created_at`, the board's `x`, `y`, `w`, `h`                                                                       |
| `notes`               | `title`, `content`, `source`                                                      | `id`, `space_id`, `folder_id`, `kind`, `language`, `priority`, `pinned`, `created_at`, `updated_at`, `deleted_at`, `lifecycle_kind`, `lifecycle_expires_at` |
| `note_positions`      | —                                                                                 | `note_id`, `x`, `y`                                                                                                                                         |
| `note_tags`           | —                                                                                 | `note_id`, `tag`                                                                                                                                            |
| `note_items`          | `text`                                                                            | `note_id`, `position`, `done`                                                                                                                               |
| `note_revisions`      | `content`                                                                         | `id`, `note_id`, `taken_at`                                                                                                                                 |
| `note_placeholders`   | `value`                                                                           | `note_id`, `name`                                                                                                                                           |
| `global_placeholders` | `value`                                                                           | `name`                                                                                                                                                      |
| `drawing_pictures`    | `thumbnail`, `picture`, `light_thumbnail`, `light_picture`                        | `note_id`                                                                                                                                                   |
| `attachments`         | `file_name`, and the file itself                                                  | `id`, `note_id`, `mime_type`, `byte_size`, `created_at`                                                                                                     |
| `http_collections`    | `name`, `settings` (auth, headers, transport)                                     | `id`, `position`, `created_at`                                                                                                                              |
| `http_folders`        | `name`, `settings`                                                                | `id`, `collection_id`, `parent_id`, `position`, `created_at`                                                                                                |
| `http_requests`       | `name`, `document` (URL, parameters, headers, body, auth, and the rest)           | `id`, `collection_id`, `folder_id`, `position`, `created_at`, `updated_at`, and ⚠️ `kind`, `method`                                                         |
| `http_history`        | `summary` (name, URL, method, status, time, size, failure, environment), `record` | `id`, `sent_at`, `request_id`                                                                                                                               |
| `http_cookies`        | `cookie` (name, value, domain, path, flags)                                       | `id`, `expires_at`                                                                                                                                          |
| `http_environments`   | `document` (name, colour, protection, variables and their values)                 | `id`, `kind` (`globals` or `environment`), `position`, `created_at`                                                                                         |

⚠️ **What a reader of the raw file learns, without the key**: how many notes, spaces, folders,
requests, cookies and environments there are and how they nest; every instant; each note's
language, kind, priority, pin and item states; every tag and `{{field}}` name; each attachment's
type and size; each request's kind and method; when each send was made and from which request
(not to where, nor how it ended). And everywhere the **length** of each sealed value: AES-GCM
hides none. `docs/security.md` says it to the people deciding what to keep here.

⚠️ **One bit wrong on the disk costs the value it is in, whole**, and `quick_check` does not see
it. A value read among others therefore goes through `Vault::read`: one that does not open reads as
« ⚠️ » (`UNREADABLE`) rather than vanish, the list it is in still answers, and the interface says it
once the index has read the library. `Vault::open` stays for what the answer is written back from,
and for the names the attachments' sweep deletes by. A `NotePatch` writes only what changed: a mark
read is not saved.

⚠️ `http_requests.kind` and `.method` are plain for no query (the tree is read whole and ordered
in Rust). Sealing them means moving them into `document` by a pass over every request at unlock,
since SQL holds no key. Left as it is, deliberately: they give away « four `POST`s and a
WebSocket in this folder ».

**Beside the database**, plain: `libraries.json` (the libraries' names) and both
`preferences.json`. A preference holds a setting or an id, never what a note or a request holds
(`notes.http.tabs` is the ids of the requests left open; a tool keeps none of its inputs). The
logs carry no URL, header, body nor cookie. An answer's body stays in memory unless « Save to a
file » is asked. An archive holds the notes, not the HTTP side.

Two tests read the raw file and hold this split, with a marker in every string written:
`a_note_is_not_readable_in_the_file_it_was_written_to` (`tests/notes/storage.rs`) and
`nothing_typed_or_answered_is_readable_in_the_file_it_was_written_to` (`tests/http.rs`).
Journey 14 does the same on the whole profile.

### What this protects against, and what it does not

**Against**: a file read at rest — a stolen laptop, a copied profile, a backup left somewhere.
A value is unreadable, and a tampered one is refused rather than decrypted into nonsense.

**Not against**:

- ⚠️ someone who can **write** the file while you are away: a sealed value is not bound to its
  row (no associated data), so it can be moved to another row and still verify;
- ⚠️ a machine compromised **while the application runs**: the index holds the whole open
  library in the clear for as long as it is open (→ "The notes index"). An entry wipes its texts
  when dropped (`zeroize`); the index is emptied when another library opens, a copy is restored,
  or the application exits (`Engine::wipe_index`). The copies a view makes are ordinary
  `String`s, the key stays in memory for the session, and pages can reach swap or a crash dump.
  There is no « lock » action: a library closes when another opens or the application quits.

### The pieces

- **`vault/key.rs`** — `Vault`, the key and its two operations: Argon2id (`Cost`: 64 MiB, 3
  passes, 1 lane, about a second) and AES-256-GCM with a fresh 96-bit nonce a write, laid out
  `nonce ‖ ciphertext ‖ tag` (base64 in a TEXT column, raw bytes in a file). The key is a
  `Zeroizing<[u8; 32]>`, and `Debug` prints `Vault(…)`.
- **`vault/file.rs`** — `vault.json` beside the database: format version, KDF parameters, salt,
  and **the library's key wrapped under the phrase**. ⚠️ The phrase does not derive the key the
  notes are sealed with, it wraps it: the key is random, so a new phrase rewrites the key file
  alone. Opening the wrapped key is the check — a wrong phrase fails its tag, and no separate
  check value exists to attack. `create` never overwrites one.
- **The cost is bounded before anything is derived** (`vault::file::bounded`: at most 1 GiB, 16
  passes, 16 lanes). A key file or an export's recipe is a file someone can forge.
- **`Library`** (`db.rs`) carries the connection **and** the `Vault`, and derefs to the
  connection; `split()` hands both where the borrow checker needs them at once.

### The gate

`vault_state` answers one of four states, and `ui::gate::Gate` draws one panel for it in the
middle of the window (420 px), naming its library — a choice menu when there are several:

| `VaultState` | The gate asks                                             | Service function       |
| ------------ | --------------------------------------------------------- | ---------------------- |
| `Absent`     | a new phrase, twice, at least 12 characters               | `create_vault`         |
| `Locked`     | the phrase, any length                                    | `unlock_vault`         |
| `KeyMissing` | nothing: put `vault.json` back, or set the library aside  | `set_aside_damaged_library` |
| `Unlocked`   | nothing: the gate gives way                               | —                      |

- `LibraryDamaged` (from an open's `quick_check`) turns the form into « set it aside ».
- « Forgotten your phrase? », only on a library that exists, asks for a confirmation in place of
  the form, then archives it sealed (`archive_locked_library`, → "Damaged or forgotten: a library
  set aside").
- ⚠️ **A database without its key file is `KeyMissing`, never `Absent`**: a copy made without
  it, a sync that dropped it. `Absent` would ask for a new phrase over notes no new key opens;
  `create_vault` refuses that case on its own too.
- A wrong phrase says so on the problem line, whose room is kept so the button never moves.
- The index fills behind the gate after an unlock; `Gate` keeps how far it got.

⚠️ **The phrase is typed into `gate::passphrase::PassphraseField`, never egui's `TextEdit`**,
which keeps an undo history in egui's memory. The text is a `Zeroizing<String>` the gate's view
owns; `passphrase::take` hands it to the core and empties the field, and the core wipes it once
used. A test types a phrase and looks for it in egui's memory and in the AccessKit tree.
`gate::prompt` is the same field in a modal, for a file sealed with a phrase of its own.

### The floor

**Twelve characters, for a phrase being chosen** (`vault::MINIMUM_LENGTH`), held in Rust for a
new library, a changed phrase and a protected export. A length and nothing else: composition
rules push people towards one memorable pattern.

**Not at unlock**: a wrong phrase is the key file's to refuse, whatever its length.

⚠️ **The floor is a length, not a `Cost`.** Argon2id makes each guess expensive; only the length
makes the guesses many, exponentially. At 64 MiB a consumer GPU tries on the order of a thousand
phrases a second, against the 25–30 bits a human-chosen eight characters carry: days, not years.

### Changing the passphrase

`change_passphrase` (Preferences → Security) unlocks with the current phrase, then rewraps the
same key under the new one with a fresh salt. ⚠️ It refuses before writing anything when the
current phrase is wrong. The open session is untouched, and the connection is held only to check
that the library is open: the derivations run outside the lock.

⚠️ **Every retained copy's key file is rewrapped too** (`backup::copies::rewrap`, called by
`vault::gate::change`). A change is what someone does when they think the old phrase leaked, and
every copy kept a key file wrapping the same key under an older phrase — one key for the life of
the library, so any key file ever written opens it.

- It writes the key it is **given**, so it retires every abandoned phrase at once.
- **The live file first**: if it fails, nothing was touched. Each copy is then written staged and
  renamed.
- A copy it cannot rewrite is **counted, not fatal** (`PassphraseChange`): refusing the rotation
  over one locked file would block it when it is asked for.

⚠️ It answers a phrase somebody **learned**, never a key somebody **took**. A key file copied
elsewhere still opens with the old phrase; the dialog says so.

## Several libraries, and the registry beside them

```
<profile>/                (com.devnotes.app, D16)
  libraries.json          the registry: the list, and which one is open
  preferences.json        the application's preferences
  open/                   decrypted attachment copies, every library's
  libraries/
    <id>/
      <slug>.sqlite3   vault.json   preferences.json
      attachments/  backups/  damaged/  archived/  replaced/
```

The names come from `layout.rs`, and the database's from the slug (D36): they are the address
of an installed library (→ "The application's names").

- ⚠️ **The registry is beside the libraries; no library owns it.** One deleted, moved by hand or
  archived takes nothing else with it.
- **An open library carries its own folder** (`Library::directory()`), and everything behind the
  gate asks it. ⚠️ `libraries::open_directory` reads the registry on every call: it is for what
  runs while **no** library is open (the vault state, create, unlock, recovery).
- ⚠️ **The registry is written durably** (`engine::durable`): staged, flushed, renamed, its
  folder flushed on Unix. **One that does not read is never written over**
  (`registry::rebuilt`): it is moved aside as `libraries.json.unreadable-<when>` and the list is
  made again from the folders under `libraries/`, unnamed.
- **Switching is a full teardown.** `open_library` empties the connection `Mutex` and the index,
  `AppState::reset_library_scope` drops everything that belonged to the library (→ "State
  between frames"), and the gate asks for the other library's phrase — the only proof the right
  one is open.
- **Creating opens**: the gate then asks for a phrase, as a first launch does.
- ⚠️ **Neither the open library nor the last one can be deleted**, refused in Rust. Deleting
  under a live connection takes the process down; deleting the last leaves the gate nothing to
  offer.

## Two scopes of preference, one prefix apart

A preference belongs to the **application** or to the **library**: ⚠️ **keys under `notes.` are
the library's, the rest the application's**. The code names a key without the slug; the file
holds it under it (`devnotes.notes.activeSpace`, D36).

| Scope       | File                                        | Holds                                                                                                   |
| ----------- | ------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| application | `preferences.json` at the profile root      | theme, language, density, the keys, the tray, autostart, the window, the area, `automaticBackups`       |
| library     | `preferences.json` in the open library      | the samples mark, the space and folder it was left on, each space's view, preview lines, open requests  |

Both are `services::preferences::Preferences` (→ "Preferences, settings and the notifiers"):
the application's is read by `main` before the window, the library's on the db queue each time
a library opens, so a space id never crosses into another library and a samples mark never
leaves a fresh library without a space.

- **The space and folder a library was left on** (`notes.activeSpace`, `notes.activeFolder`)
  are written at every choice; one gone since falls back on all spaces, or every note.
- ⚠️ `automaticBackups` stays with the application: copying at launch is a habit, not a property
  of a corpus. The interface hands the core a plain flag (`Engine::keep_launch_copies`).

## The copies, and putting one back

`backup::copies::rotate` takes a copy at unlock, before the sweeps, into `backups/<stamp>/`:

- a `VACUUM INTO` of the database, its key file, and `attachments/` **hard-linked**
  (`backup::copies::link_files`) — sealed under the key the copied `vault.json` wraps, so nothing
  is re-sealed;
- at most one a day, the last three kept (`KEEP`), let go of once the index has read the library
  (`backup::prune`). One dated after now, taken while the clock was wrong, holds no other off and
  is the first to go. ⚠️ While the library holds a value that no longer opens, the oldest copy
  stays in place of the third: each launch copies the damage, and three days of them would let go
  of the last copy taken before it.

A link is safe because an attachment is **never rewritten**: a new one is a new id, a purge only
unlinks. A file system that refuses links (FAT32, exFAT, some shares) gets a copy. ⚠️ A name
already in the target is left alone: `std::fs::copy` onto a link to its own source truncates
it.

`list_backups` answers each `Backup { id, taken_at, bytes, openable }`, newest first. `bytes` is
the database alone (the attachments are shared). ⚠️ A copy without its key file is listed, never
offered (`openable`).

**Restoring replaces a whole corpus**, and is built like it:

- ⚠️ `restore_backup` empties the connection `Mutex` and the index **before a file moves**.
- ⚠️ The live database, `vault.json` and `attachments/` go into `replaced/<timestamp>/`, and come
  back if the copy fails: a failed restore never leaves no library. Nothing is deleted: what will
  not come back (a file another program holds) stays there, and the answer says where
  (`LeftAside`). The gate then asks again, the library being closed.
- ⚠️ `vault.json` travels with the copy (unlike a library set aside): a database from one
  wrapping with a key from another opens nothing.
- The id is matched against the listing, never joined onto `backups/` (`../…` would escape it).

Afterwards the gate asks for the copy's phrase and says where the replaced files went.
`BackupsState` proposes (`ask`), names the copy (`pending`) and writes only on a confirmation
placed elsewhere than the button that asked. A library archived, set aside or restored loses its
samples mark, so the next open seeds where no space exists. Journey 12 restores for real.

## Attachments, and the one plaintext copy

The bytes are sealed on the way in (`attachments::files::store_new`, up to `MAX_BYTES`, 10 MiB),
written **before** the record (a file without a record is swept at the next launch; a record
without a file would be a broken thumbnail), and opened in memory on the way out. The read
service functions hold the lock for the lookup alone and read and open the file after it, the
key travelling as `Library::shared_vault`.

⚠️ **`open_attachment` writes a decrypted copy**, because the program that opens a document reads
it from disk: `<profile>/open/<id>/<its name>` (`Attachment::opened_copy`). The copies are swept
at exit and at every launch, which covers a program still holding one, and a crash. ⚠️ The
profile, not the system's temporary folder: that one is shared with every account on the machine.

## Import, export and copying out

- **Export writes an archive** (`.devnotes`, from `file-extension`), a zip: `bundle.json`
  (`transfer::model::Bundle` — version, instant, the spaces cited, the notes, the attachment
  records) and one entry an attachment under `attachments/`. Only the spaces cited travel. The
  format reuses the model's types: a field added to `Note` is exported with it.
- **Off the db queue**: an export reads its rows in a job, then opens, seals and zips the
  attachments on a blocking thread with the key alone; an import reads the file there before it
  merges in a job. `export_notes`, `import_notes` and `attach_file` are network-shaped
  (`Arc<Engine>`, `Backend::spawn`). The file is staged then renamed.
- **⚠️ An export can be sealed with a phrase of its own** (`transfer/protect.rs`): the recipe
  (version, algorithm, cost, salt) in the clear, and `bundle.sealed` **in place of**
  `bundle.json`, never beside it. Attachments are resealed under the export's key.
- **⚠️ An unprotected export is still written, in the clear.** The interface asks which one it
  is about to write (`gate::prompt`) and the report says which it wrote, and how many attachments
  were left out, their file missing or not opened by the key. `export_is_protected`
  lets the import ask for the phrase before it starts; a refused phrase asks again.
- **Old files still import**: `file::read` sniffs the zip magic and falls back on a whole-file
  JSON, so the import's picker offers `json` beside the extension. `FORMAT_VERSION` moves only
  when the data's shape does; a newer one is refused, not half-read.
- **Import merges, never replaces.** Spaces match by name, case-insensitively; a note whose id
  is taken is skipped, so importing a file twice duplicates nothing. An attachment comes back
  only with a note that arrived; one the archive names but does not carry is counted
  (`attachments_missing`).
- **What arrives is measured, never trusted**: sealed like every other write, its `byte_size`
  the length that arrived. An entry is read under a ceiling (a hundred times its compressed
  size, 64 MiB at least; an attachment up to `MAX_BYTES`).
- **Copying out stops at the clipboard**: `share_notes` renders the selection as Markdown, its
  fence longer than the longest run of backticks inside.

⚠️ **Every one of these reports, even when nothing changed.** Re-importing a file just exported
imports zero notes, which must not look like a failure; an export names the file it wrote. **An
export of nothing is said first**: `count_export` answers before the save dialog, and no file is
written for a bundle without a note. The reports go to the status toast (`StatusNotifier`).
`transfer::bundle::collect` and `transfer::bundle::merge` take a `Library`, so the round trip is
tested without an engine (`tests/transfer.rs`).
