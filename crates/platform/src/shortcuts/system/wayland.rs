//! Under Wayland the desktop holds the keys: its global-shortcuts portal (KDE Plasma, GNOME from
//! 48), else GNOME's own settings, else nobody. Asked on a thread of its own: the portal waits
//! for the person's answer, GNOME's settings are a command to run, neither in a frame.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use super::super::{Global, Holder, Shortcuts, notation};
use super::{Listener, gnome, portal};

type Wanted = Vec<(Global, String)>;

struct Wayland {
    holder: Arc<Mutex<Holder>>,
    wanted: Sender<Wanted>,
}

impl Shortcuts for Wayland {
    /// Answers the keys no desktop could be handed, said as a key held elsewhere is. What the
    /// portal refuses is its own dialog's to say, and GNOME refuses nothing.
    fn set(&self, wanted: &[(Global, String)]) -> Vec<String> {
        let _ = self.wanted.send(wanted.to_vec());
        let unnamed: Vec<String> = wanted
            .iter()
            .filter(|(_, accelerator)| notation::portal(accelerator).is_none())
            .map(|(_, accelerator)| accelerator.clone())
            .collect();
        for accelerator in &unnamed {
            log::warn!("Global shortcut {accelerator} has no name a Wayland desktop reads");
        }
        unnamed
    }

    /// Never let go: the desktop takes the key before a field could, and asking again would ask
    /// the person again.
    fn release(&self) {}

    fn holder(&self) -> Holder {
        self.holder.lock().map_or(Holder::Nobody, |holder| *holder)
    }
}

/// The way this desktop offers, and how to bind with it.
enum Way {
    Portal(portal::Session),
    Gnome,
    Nobody,
}

pub(super) fn start(described: Wanted, on_pressed: Listener) -> Box<dyn Shortcuts> {
    let holder = Arc::new(Mutex::new(Holder::Nobody));
    let (wanted, inbox) = mpsc::channel();
    let told = Arc::clone(&holder);
    let started = std::thread::Builder::new()
        .name("shortcuts".to_owned())
        .spawn(move || serve(&described, &inbox, &told, on_pressed));
    if let Err(error) = started {
        log::warn!("No global shortcuts: {error}");
    }
    Box::new(Wayland { holder, wanted })
}

fn serve(
    described: &Wanted,
    inbox: &Receiver<Wanted>,
    holder: &Mutex<Holder>,
    on_pressed: Listener,
) {
    let mut way = found(on_pressed);
    if let Ok(mut told) = holder.lock() {
        *told = match way {
            Way::Portal(_) => Holder::Portal,
            Way::Gnome => Holder::DesktopSettings,
            Way::Nobody => Holder::Nobody,
        };
    }
    let mut bound: Option<Wanted> = None;
    while let Ok(mut wanted) = inbox.recv() {
        // Only the last of a burst: each binding through the portal asks the person.
        while let Ok(later) = inbox.try_recv() {
            wanted = later;
        }
        if bound.as_ref() == Some(&wanted) {
            continue;
        }
        let done = match &mut way {
            Way::Portal(session) => session
                .bind(&wanted, described)
                .map_err(|error| error.to_string()),
            Way::Gnome => gnome::bind(&wanted, described).map_err(|error| error.to_string()),
            Way::Nobody => Ok(()),
        };
        match done {
            Ok(()) => bound = Some(wanted),
            Err(error) => log::warn!("The desktop took no global shortcut: {error}"),
        }
    }
}

fn found(on_pressed: Listener) -> Way {
    match portal::open(on_pressed) {
        Ok(session) => return Way::Portal(session),
        Err(error) => log::info!("No global-shortcuts portal: {error}"),
    }
    if gnome::offered() {
        return Way::Gnome;
    }
    log::warn!("No global shortcuts under this Wayland desktop: bind `devnotes --action` there");
    Way::Nobody
}
