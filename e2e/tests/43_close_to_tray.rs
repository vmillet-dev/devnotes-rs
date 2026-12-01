//! Closing with « Close to tray » on hides the window and keeps the application, tray icon or not,
//! the same on every system; a second launch, the palette's global action or the tray's menu brings
//! it back, the palette open when asked. Off, the close button ends the application. Under Linux
//! the tray itself is driven too: a watcher served on a bus of the scenario's own, started after
//! the application as a session's panel may be, gets the item, and its menu answers.

use e2e::{App, step};
use egui::{Key, Modifiers};

const CARDS: usize = 6;

/// Closed as its close button does; how many times the window had gone out of sight before.
/// Nothing is read while it is away: macOS minimises it, and a minimised window paints nothing.
fn close(app: &mut App) -> u32 {
    let before = put_away(app);
    app.act_hiding("close");
    before
}

fn put_away(app: &mut App) -> u32 {
    let tree = app.tree();
    tree.text("window-put-away")
        .and_then(|count| count.parse().ok())
        .expect("the e2e flavour counts the window put away")
}

/// Back in sight, having gone once more: the close hid it, and what brought it back found the
/// same process, its library still open.
fn back(app: &mut App, before: u32, also: impl Fn(&e2e::Tree) -> bool) {
    let once_more = (before + 1).to_string();
    app.eventually("the window went out of sight once, and is back", |tree| {
        tree.has("window-shown")
            && tree.text("window-put-away").as_deref() == Some(once_more.as_str())
            && also(tree)
    });
}

fn with_the_palette(tree: &e2e::Tree) -> bool {
    tree.focused().starts_with("palette-input")
}

fn close_the_palette(app: &mut App) {
    app.press(Key::Escape, Modifiers::NONE);
    app.eventually("the palette is closed", |tree| !tree.has("palette-input"));
}

#[test]
fn close_to_tray() {
    let profile = tempfile::tempdir().unwrap();
    let mut app = App::launch("43_close_to_tray", profile.path());
    app.create_library();
    app.eventually("the samples are drawn", |tree| {
        tree.count("note-card") == CARDS && tree.has("window-shown")
    });

    step(
        "closed, it hides, and a second launch, as the menu's entry, brings it back",
        || {
            let before = close(&mut app);
            app.launch_again();
            back(&mut app, before, |tree| {
                tree.count("note-card") == CARDS && !tree.has("palette-input")
            });
        },
    );

    step(
        "hidden, the palette's global action brings it back with the palette",
        || {
            let before = close(&mut app);
            app.act("palette");
            back(&mut app, before, with_the_palette);
            close_the_palette(&mut app);
        },
    );

    step("the tray's Palette does the same", || {
        let before = close(&mut app);
        app.act("tray:palette");
        back(&mut app, before, with_the_palette);
        close_the_palette(&mut app);
    });

    step("the tray's Open brings the window back as it was", || {
        let before = close(&mut app);
        app.act("tray:open");
        back(&mut app, before, |tree| tree.count("note-card") == CARDS);
    });

    // The tray's Quit, out of sight: nothing is left to ask, and the process ends.
    close(&mut app);
    app.ends_on("tray:quit");
}

#[test]
fn with_the_preference_off_the_close_button_ends_the_application() {
    let profile = tempfile::tempdir().unwrap();
    std::fs::write(
        profile.path().join("preferences.json"),
        r#"{ "devnotes.closeToTray": "false" }"#,
    )
    .unwrap();
    let mut app = App::launch("43_close_to_tray", profile.path());
    app.wait_for("vault-confirmation");

    app.ends_on("close");
}

#[cfg(target_os = "linux")]
#[test]
fn the_linux_tray_answers_a_watcher_started_after_it() {
    let bus = linux::Bus::start();
    let profile = tempfile::tempdir().unwrap();
    let mut app = App::launch_on_bus("43_close_to_tray", profile.path(), &bus.address);
    app.create_library();
    app.eventually("the samples are drawn", |tree| {
        tree.count("note-card") == CARDS
    });

    let watcher = linux::Watcher::serve(&bus.address);
    let menu = linux::Menu::of(&watcher);
    step(
        "a watcher started after the application gets its item and menu",
        || {
            assert_eq!(menu.entries.len(), 6, "{:?}", menu.entries);
            assert_eq!(menu.entries[4].1, "separator");
        },
    );

    step(
        "hidden, the menu's Palette brings the window back with the palette",
        || {
            let before = close(&mut app);
            menu.click(menu.entries[3].0);
            back(&mut app, before, with_the_palette);
            close_the_palette(&mut app);
        },
    );

    menu.click(menu.entries[5].0);
    app.ended();
}

/// A session bus, a `StatusNotifierWatcher` and a host's calls, as a panel makes them.
#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::Duration;

    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

    /// An entry of a menu as dbusmenu sends it: id, properties, children.
    type Entry = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

    /// The scenario's own: the machine's may have a panel on it, or no bus at all.
    pub(super) struct Bus {
        daemon: Child,
        pub(super) address: String,
    }

    impl Bus {
        pub(super) fn start() -> Self {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon runs");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().expect("its address"))
                .read_line(&mut address)
                .expect("dbus-daemon says its address");
            Bus {
                daemon,
                address: address.trim().to_owned(),
            }
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    /// The one call an item makes of a watcher; a host's calls are made from here.
    struct Registry {
        told: Sender<String>,
    }

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Registry {
        /// By its bus name, or by its path from its own connection.
        #[expect(
            clippy::needless_pass_by_value,
            reason = "zbus hands the header over by value"
        )]
        fn register_status_notifier_item(
            &self,
            service: &str,
            #[zbus(header)] header: zbus::message::Header<'_>,
        ) {
            let name = if service.starts_with('/') {
                header.sender().map(ToString::to_string).unwrap_or_default()
            } else {
                service.to_owned()
            };
            let _ = self.told.send(name);
        }
    }

    pub(super) struct Watcher {
        connection: Connection,
        registered: Receiver<String>,
    }

    impl Watcher {
        pub(super) fn serve(address: &str) -> Self {
            let (told, registered) = mpsc::channel();
            let connection = zbus::blocking::connection::Builder::address(address)
                .unwrap()
                .name("org.kde.StatusNotifierWatcher")
                .unwrap()
                .serve_at("/StatusNotifierWatcher", Registry { told })
                .unwrap()
                .build()
                .unwrap();
            Watcher {
                connection,
                registered,
            }
        }
    }

    /// The item's menu as a host reads it: each entry's id and type (`standard`, `separator`).
    pub(super) struct Menu {
        proxy: Proxy<'static>,
        pub(super) entries: Vec<(i32, String)>,
    }

    impl Menu {
        /// Of the first item to register: a condition, waited for.
        pub(super) fn of(watcher: &Watcher) -> Self {
            let item = watcher
                .registered
                .recv_timeout(Duration::from_secs(30))
                .expect("an item registers with the watcher");
            let sni = Proxy::new(
                &watcher.connection,
                item.clone(),
                "/StatusNotifierItem",
                "org.kde.StatusNotifierItem",
            )
            .unwrap();
            let path: OwnedObjectPath = sni.get_property("Menu").unwrap();
            let proxy = Proxy::new(
                &watcher.connection,
                item,
                path.as_str().to_owned(),
                "com.canonical.dbusmenu",
            )
            .unwrap();
            let (_, (_, _, children)): (u32, Entry) = proxy
                .call("GetLayout", &(0_i32, 1_i32, Vec::<String>::new()))
                .unwrap();
            let entries = children.iter().map(entry).collect();
            Menu { proxy, entries }
        }

        pub(super) fn click(&self, id: i32) {
            self.proxy
                .call::<_, _, ()>("Event", &(id, "clicked", Value::from(0_i32), 0_u32))
                .unwrap();
        }
    }

    fn entry(child: &OwnedValue) -> (i32, String) {
        let child = Structure::try_from(child.try_clone().unwrap()).expect("an entry");
        let fields = child.fields();
        let id = i32::try_from(&fields[0]).expect("an entry's id");
        let properties =
            HashMap::<String, OwnedValue>::try_from(fields[1].try_clone().unwrap()).unwrap();
        let kind = properties
            .get("type")
            .and_then(|kind| kind.downcast_ref::<String>().ok())
            .unwrap_or_else(|| "standard".to_owned());
        (id, kind)
    }
}
