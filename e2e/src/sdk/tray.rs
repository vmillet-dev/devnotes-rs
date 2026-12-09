use super::App;

/// The icon in the system's tray, and its menu.
pub struct Tray<'a>(pub(super) &'a mut App);

/// An entry of the tray's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEntry {
    Open,
    NewNote,
    PasteFromClipboard,
    Palette,
    Quit,
}

impl Tray<'_> {
    /// Chooses an entry of the menu: under Linux on the item itself, served on the journey's bus; on
    /// the others, whose icon no driver reaches, as the menu hands it over.
    pub fn choose(&mut self, entry: TrayEntry) {
        #[cfg(target_os = "linux")]
        self.0.session.as_ref().expect("the journey has its own bus").click(entry);
        #[cfg(not(target_os = "linux"))]
        self.0.driver.hand_over(Some(match entry {
            TrayEntry::Open => "tray:open",
            TrayEntry::NewNote => "tray:new-note",
            TrayEntry::PasteFromClipboard => "tray:capture",
            TrayEntry::Palette => "tray:palette",
            TrayEntry::Quit => "tray:quit",
        }));
    }
}

/// A session bus, a `StatusNotifierWatcher` and a host's calls, as a panel makes them.
#[cfg(target_os = "linux")]
pub(super) mod linux {
    use std::cell::OnceCell;
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{self, Receiver, Sender};

    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

    use super::TrayEntry;
    use crate::driver::PATIENCE;

    /// An entry of a menu as dbusmenu sends it: id, properties, children.
    type Entry = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

    /// The journey's own: the machine's may have a panel on it, or no bus at all.
    pub(crate) struct Session {
        daemon: Child,
        pub(crate) address: String,
        watcher: OnceCell<Watcher>,
        menu: OnceCell<Menu>,
    }

    impl Session {
        pub(crate) fn start() -> Self {
            let mut daemon = Command::new("dbus-daemon")
                .args(["--session", "--nofork", "--print-address"])
                .stdout(Stdio::piped())
                .spawn()
                .expect("dbus-daemon runs");
            let mut address = String::new();
            BufReader::new(daemon.stdout.take().expect("its address"))
                .read_line(&mut address)
                .expect("dbus-daemon says its address");
            Session {
                daemon,
                address: address.trim().to_owned(),
                watcher: OnceCell::new(),
                menu: OnceCell::new(),
            }
        }

        /// The panel comes after the application, as a session's may.
        pub(super) fn click(&self, entry: TrayEntry) {
            let watcher = self.watcher.get_or_init(|| Watcher::serve(&self.address));
            self.menu.get_or_init(|| Menu::of(watcher)).click(entry);
        }
    }

    impl Drop for Session {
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
        #[expect(clippy::needless_pass_by_value, reason = "zbus hands the header over by value")]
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

    struct Watcher {
        connection: Connection,
        registered: Receiver<String>,
    }

    impl Watcher {
        fn serve(address: &str) -> Self {
            let (told, registered) = mpsc::channel();
            let connection = zbus::blocking::connection::Builder::address(address)
                .unwrap()
                .name("org.kde.StatusNotifierWatcher")
                .unwrap()
                .serve_at("/StatusNotifierWatcher", Registry { told })
                .unwrap()
                .build()
                .unwrap();
            Watcher { connection, registered }
        }
    }

    /// The item's menu as a host reads it, its separators left out.
    struct Menu {
        proxy: Proxy<'static>,
        entries: Vec<i32>,
    }

    impl Menu {
        /// Of the first item to register: a condition, waited for.
        fn of(watcher: &Watcher) -> Self {
            let item = watcher
                .registered
                .recv_timeout(PATIENCE)
                .expect("an item registers with the watcher");
            let sni = Proxy::new(
                &watcher.connection,
                item.clone(),
                "/StatusNotifierItem",
                "org.kde.StatusNotifierItem",
            )
            .unwrap();
            let path: OwnedObjectPath = sni.get_property("Menu").unwrap();
            let proxy =
                Proxy::new(&watcher.connection, item, path.as_str().to_owned(), "com.canonical.dbusmenu")
                    .unwrap();
            let (_, (_, _, children)): (u32, Entry) =
                proxy.call("GetLayout", &(0_i32, 1_i32, Vec::<String>::new())).unwrap();
            let entries = children.iter().filter_map(entry).collect();
            Menu { proxy, entries }
        }

        fn click(&self, entry: TrayEntry) {
            let at = match entry {
                TrayEntry::Open => 0,
                TrayEntry::NewNote => 1,
                TrayEntry::PasteFromClipboard => 2,
                TrayEntry::Palette => 3,
                TrayEntry::Quit => 4,
            };
            self.proxy
                .call::<_, _, ()>("Event", &(self.entries[at], "clicked", Value::from(0_i32), 0_u32))
                .unwrap();
        }
    }

    /// An entry's id; `None` for a separator.
    fn entry(child: &OwnedValue) -> Option<i32> {
        let child = Structure::try_from(child.try_clone().unwrap()).expect("an entry");
        let fields = child.fields();
        let id = i32::try_from(&fields[0]).expect("an entry's id");
        let properties = HashMap::<String, OwnedValue>::try_from(fields[1].try_clone().unwrap()).unwrap();
        let kind = properties.get("type").and_then(|kind| kind.downcast_ref::<String>().ok());
        (kind.as_deref() != Some("separator")).then_some(id)
    }
}
