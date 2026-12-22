# The binary and the desktop

`crates/app`, the binary, and `crates/platform`, what is asked of the operating system: the
profile, one instance, the window, the tray, the global keys, closing and quitting.
[Home](../README.md)

**In short**

- One process per profile, claimed before anything else is written.
- A panic is logged without its message, said in a dialog, and ends the process (D18).
- Every desktop subject is a trait in `platform` with a fake for tests; what only a real desktop
  can run sits in a `system.rs` and is checked by hand (`docs/recette/recette.html`).
- The close button hides the window; « Quit » alone ends the process.

## The binary, its profile and its window

`main` (`crates/app/src/main.rs`), in order:

1. **The panic hook** (`logging::install_panic_hook`), first, for the script host too.
2. **`--script-host`**: the binary relaunched to run a request's scripts serves them and exits —
   no window, no log (→ "Request scripts, in a process of their own").
3. **The arguments**: `--profile <dir>` puts the whole profile, its logs and the window's
   geometry in that folder (tests and development); `--action <name>` asks the running instance
   for `palette`, `capture`, `new-note` or `quit`. Without `--profile`,
   `platform::paths::Locations::installed` resolves the profile named by the `identifier`
   (`com.devnotes.app`, D16): roaming data on Windows, `$XDG_DATA_HOME` and `$XDG_CONFIG_HOME`
   on Linux, the logs under the local data folder.
4. **The claim** (`platform::instance::claim`), before the log: a second launch writes nothing.
5. **The log** (→ "The three outputs"), the installed profile closed to the machine's other
   accounts (`paths::keep_private`, `0700` on Unix: the copy an attachment is opened from is in
   the clear), then a check that what winit needs is installed (`libxkbcommon-x11` under X11).
6. **The window**, opened **hidden** at the geometry `platform::window` read back, drawn on the
   first frame. Its creation closure starts the tokio runtime and the `Engine` (D20). eframe's
   persistence stays off: it would write egui's state, text fields included, in clear.

**One application per profile (D16).** `instance::claim` binds a local socket named after a
digest of the profile's canonical path (a named pipe on Windows, the abstract namespace on
Linux). A second launch that cannot bind it connects, sends `reveal` or `action <name>`, and
exits; the first hears it on a thread of its own. Two profiles never collide, so a journey never
meets a development instance. A claim that fails otherwise stops the launch: a second writer
would leave the index silently wrong.

- ⚠️ Any user of the machine reaches the abstract namespace: the first instance reads who
  connected (`peer_creds`) and listens to its own user alone.
- ⚠️ Windows answers a pipe already taken with « access denied », not « address in use ».

**A panic ends the process (D18)**, whatever the thread. The hook logs where and on which
thread, **never the message** (a panic slicing a string quotes it), flushes the log, tells the
person in a system dialog in their language naming the log's folder (never in the `e2e`
flavour), and exits with 101. Nothing is caught: a job that panicked halfway leaves state no one
can vouch for, and SQLite's journal keeps what was committed, which the next open checks. The
release is `panic = "abort"`.

**One graphics API** (`app::renderer`). eframe's own setup opens Vulkan, DX12 and OpenGL
together, each keeping every GPU's driver loaded (~55 MB on a machine with two GPUs). On Windows
DX12 alone is opened when a real GPU answers it; otherwise, and whenever `WGPU_BACKEND` is set,
eframe chooses. The device reserves memory by small blocks (`MemoryHints::MemoryUsage`). Under
Linux, X11 (XWayland) is taken whenever `DISPLAY` exists (D15).

**The geometry** is written on exit: size, place, maximised (the size before maximising kept
under it), never whether the window was visible, never a full screen.

## What the desktop answers

`ui::Desktop`, built by `crates/app/src/desktop.rs` on the thread the window's loop will run on
(under Windows that loop serves the tray and the keys). Its `Default` answers nothing, so no test
touches the session.

| Field       | `platform` module | What it does                                                                                          |
| ----------- | ----------------- | ----------------------------------------------------------------------------------------------------- |
| `tray`      | `tray`            | the icon and its menu (`tray::entries`), translated, rebuilt when the language moves                  |
| `shortcuts` | `shortcuts`       | the three global keys, first come first served; let go while a field listens (→ "Shortcuts: two vocabularies, two storage paths") |
| `autostart` | `autostart`       | read at the launch; the switch pushed only when it differs                                            |
| `notifier`  | `notify`          | a toast, never load-bearing: a palette copy over another application                                  |
| `dialog`    | `dialog`          | the file dialog; `None` for a cancel **and** for a dialog that could not open; the XDG portal first under Linux (D29) |
| `updater`   | `updater`         | checks and installs (→ "Application updates")                                                         |
| `clipboard` | `clipboard`       | what egui's text does not carry (a page's HTML, an image); a clipboard that cannot open answers `None` |
| `opener`    | `desktop`         | opens an attachment's copy with the system's program                                                  |

`platform::links` opens `http` and `https` links only. The `e2e` flavour takes no global key,
writes no autostart entry, opens no program (`desktop::from_scenario`) and is updated by its own
server (`updater::from_scenario`).

⚠️ `AppState::new` starts with `NoClipboard` and `NoOpener`: a screen test never pastes the
machine's clipboard nor starts one of its programs.

## What Linux offers, desktop by desktop

| Desktop                                         | Tray icon                                                    | Global keys                                                                 |
| ----------------------------------------------- | ------------------------------------------------------------ | --------------------------------------------------------------------------- |
| KDE Plasma, XFCE, Cinnamon, MATE, Budgie        | StatusNotifierItem over D-Bus (D29)                           | X11's grab; under Wayland the global-shortcuts portal (Plasma ≥ 5.27)       |
| GNOME ≥ 48                                      | with the AppIndicator extension only                         | the global-shortcuts portal                                                  |
| GNOME 46 (Ubuntu 24.04)                         | with the AppIndicator extension only                         | GNOME's own custom shortcuts, written with `gsettings`                       |
| anything else under Wayland                     | —                                                            | nobody: Preferences → Shortcuts shows the three commands to bind by hand    |

- **The tray** registers on a thread of its own and follows the watcher: a panel that starts
  after us, restarts or is turned on later gets the item again. Without a watcher it answers
  `exists() == false`, and a closed window hides all the same. Windows and macOS use
  `tray-icon`.
- **Under Wayland** (whenever `WAYLAND_DISPLAY` is set) X11's grab fires only while one of our
  windows has the focus, so the desktop holds the keys (`Holder`), found in this order:
  - *the portal*: a session bound once per change of the keys, the desktop asking the person
    and sending `Activated`; keys written `CTRL+ALT+p` (`shortcuts::notation`);
  - *GNOME's settings*: a custom shortcut `<slug>-<name>` a key, running `<binary> --action
    <name>`; the person's own are left alone, and ours stay if the application is uninstalled;
  - *nobody*.

  Neither way lets go while a field listens: the desktop would take the key first.

## Closing is not quitting

The close button **hides** the window while « Close to tray » is on, whether the desktop shows
the icon or not: the process stays to answer the global keys, and a second launch (the menu
entry, or a desktop shortcut running `--action`) brings it back. Off, it ends the application,
as « Quit » always does (`AppState::quitting`). The preferences say which, and a desktop that
shows no icon gets a note (`AppState::tray_shown`, read from the tray each frame).

⚠️ A hidden window draws nothing, so a close held for a question (requests not saved, the
editor's draft) brings the window up first. An exit whose note could not be saved stops there once
(→ "Editing a note").

`App::on_exit`, in this order:

1. what is typed and not written yet: a session that ends may not ask the window to close;
2. the HTTP sends cancelled;
3. the plain copies of attachments swept, the index wiped;
4. the db queue drained (D19, 30 s at most);
5. the global keys released, the tray removed;
6. the geometry written;
7. last, an update installed. ⚠️ Under Windows the update client ends the process there, so
   nothing may follow; under Linux a detached shell waits for the process to be gone before
   starting the new `AppImage`, which would otherwise find the profile taken.
