//! The icon itself, which only a desktop can answer for: the OS checklist's
//! (`docs/recette/recette.html`).

use std::sync::Arc;

use super::{Asked, Labels, Picture, Tray};

type Listener = Arc<dyn Fn(Asked) + Send + Sync>;

/// ⚠️ Called on the window's thread: on Windows the icon lives on the thread whose message loop
/// serves it, the one winit runs.
pub fn system(
    picture: Picture,
    labels: &Labels,
    on_asked: impl Fn(Asked) + Send + Sync + 'static,
) -> Box<dyn Tray> {
    native::start(picture, labels, Arc::new(on_asked))
}

#[cfg(not(target_os = "linux"))]
mod native {
    use std::cell::RefCell;

    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::super::{Asked, Labels, NoTray, Picture, Tray, asked_by, entries};
    use super::Listener;

    struct System(RefCell<Option<TrayIcon>>);

    impl Tray for System {
        fn exists(&self) -> bool {
            self.0.borrow().is_some()
        }

        fn set_labels(&self, labels: &Labels) {
            if let Some(tray) = self.0.borrow().as_ref() {
                replace_menu(tray, labels);
            }
        }

        fn remove(&self) {
            self.0.borrow_mut().take();
        }
    }

    pub(super) fn start(picture: Picture, labels: &Labels, on_asked: Listener) -> Box<dyn Tray> {
        listen(on_asked);
        match build(picture, labels) {
            Ok(tray) => Box::new(System(RefCell::new(Some(tray)))),
            Err(error) => {
                log::warn!("No system tray: {error}");
                Box::new(NoTray)
            }
        }
    }

    fn listen(on_asked: Listener) {
        let on_menu = std::sync::Arc::clone(&on_asked);
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(asked) = asked_by(event.id().as_ref()) {
                on_menu(asked);
            }
        }));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                on_asked(Asked::Reveal);
            }
        }));
    }

    fn menu(labels: &Labels) -> Result<Menu, tray_icon::menu::Error> {
        let menu = Menu::new();
        for entry in entries(labels) {
            match entry {
                Some((id, label)) => menu.append(&MenuItem::with_id(id, label, true, None))?,
                None => menu.append(&PredefinedMenuItem::separator())?,
            }
        }
        Ok(menu)
    }

    fn build(picture: Picture, labels: &Labels) -> Result<TrayIcon, String> {
        let icon = Icon::from_rgba(picture.rgba, picture.width, picture.height)
            .map_err(|error| error.to_string())?;
        let menu = menu(labels).map_err(|error| error.to_string())?;
        TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(&labels.tooltip)
            .with_menu(Box::new(menu))
            // The menu stays on the right click, where Windows expects it.
            .with_menu_on_left_click(false)
            .build()
            .map_err(|error| error.to_string())
    }

    fn replace_menu(tray: &TrayIcon, labels: &Labels) {
        match menu(labels) {
            Ok(menu) => tray.set_menu(Some(Box::new(menu))),
            Err(error) => log::warn!("The tray menu was not updated: {error}"),
        }
    }
}

/// An item the desktop shows, `StatusNotifierItem` and its menu over D-Bus (D29): no GTK in the
/// process, nor any library opened at run time. It is registered on a thread of its own, the
/// session bus answering at its pace, and the rest of the application reaches it by message.
#[cfg(target_os = "linux")]
mod native {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};

    use ksni::blocking::TrayMethods;
    use ksni::menu::{MenuItem, StandardItem};

    use super::super::{Asked, Labels, Picture, Tray, argb, asked_by, entries};
    use super::Listener;

    struct Item {
        icon: ksni::Icon,
        labels: Labels,
        on_asked: Listener,
        /// Follows the watcher: a panel may start after us (a session's autostart), restart, or an
        /// extension be turned on later, and the item registers again each time.
        shown: Arc<AtomicBool>,
    }

    impl ksni::Tray for Item {
        fn id(&self) -> String {
            "devnotes".to_owned()
        }

        fn title(&self) -> String {
            self.labels.tooltip.clone()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            vec![self.icon.clone()]
        }

        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip {
                title: self.labels.tooltip.clone(),
                ..ksni::ToolTip::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            (self.on_asked)(Asked::Reveal);
        }

        fn watcher_online(&self) {
            self.shown.store(true, Ordering::Relaxed);
        }

        /// Always kept: the watcher may come back.
        fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
            log::info!("No system tray for now: {reason:?}");
            self.shown.store(false, Ordering::Relaxed);
            true
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            entries(&self.labels)
                .into_iter()
                .map(|entry| match entry {
                    Some((id, label)) => StandardItem {
                        // A lone underscore marks the access key there.
                        label: label.replace('_', "__"),
                        activate: Box::new(move |item: &mut Self| {
                            if let Some(asked) = asked_by(id) {
                                (item.on_asked)(asked);
                            }
                        }),
                        ..StandardItem::default()
                    }
                    .into(),
                    None => MenuItem::Separator,
                })
                .collect()
        }
    }

    enum Message {
        Labels(Labels),
        Remove,
    }

    struct System {
        /// False while no desktop watches items, and from the exit on.
        exists: Arc<AtomicBool>,
        messages: Sender<Message>,
    }

    impl Tray for System {
        fn exists(&self) -> bool {
            self.exists.load(Ordering::Relaxed)
        }

        fn set_labels(&self, labels: &Labels) {
            let _ = self.messages.send(Message::Labels(labels.clone()));
        }

        fn remove(&self) {
            self.exists.store(false, Ordering::Relaxed);
            let _ = self.messages.send(Message::Remove);
        }
    }

    pub(super) fn start(picture: Picture, labels: &Labels, on_asked: Listener) -> Box<dyn Tray> {
        let Picture {
            rgba,
            width,
            height,
        } = picture;
        let exists = Arc::new(AtomicBool::new(false));
        let item = Item {
            icon: ksni::Icon {
                width: i32::try_from(width).unwrap_or_default(),
                height: i32::try_from(height).unwrap_or_default(),
                data: argb(&rgba),
            },
            labels: labels.clone(),
            on_asked,
            shown: Arc::clone(&exists),
        };
        let (messages, inbox) = mpsc::channel();
        let started = std::thread::Builder::new()
            .name("tray".to_owned())
            .spawn(move || serve(item, &inbox));
        if let Err(error) = started {
            log::warn!("No system tray: {error}");
        }
        Box::new(System { exists, messages })
    }

    /// ⚠️ `shown` is set before `spawn`: a watcher missing at the launch is said by
    /// `watcher_offline`, on this thread, before `spawn` returns.
    fn serve(item: Item, inbox: &Receiver<Message>) {
        let shown = Arc::clone(&item.shown);
        shown.store(true, Ordering::Relaxed);
        let tray = match item.assume_sni_available(true).spawn() {
            Ok(tray) => tray,
            Err(error) => {
                shown.store(false, Ordering::Relaxed);
                log::warn!("No system tray: {error}");
                return;
            }
        };
        for message in inbox {
            match message {
                Message::Labels(labels) => {
                    tray.update(|item| item.labels = labels);
                }
                Message::Remove => break,
            }
        }
        tray.shutdown().wait();
    }
}
