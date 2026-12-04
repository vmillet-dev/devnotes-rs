//! What the binary starts on the desktop before the window: only a desktop answers for it, the
//! OS checklist's (`docs/recette/recette.html`).

use std::sync::Arc;

use engine::app_info::METADATA;
use platform::autostart::Autostart;
use platform::desktop::Opener;
use platform::dialog::FileDialog;
use platform::shortcuts::Shortcuts;
use platform::tray::{NoTray, Picture, Tray};
use platform::updater::{Source, Updater};
use ui::{Inbox, Input, Preferences, Settings};

/// Who sends a toast on Windows.
const IDENTIFIER: &str = "com.devnotes.app";

/// The address and the key the published versions already use (D26).
const UPDATES: Source<'_> = Source {
    version: env!("CARGO_PKG_VERSION"),
    endpoint: "https://github.com/vmillet-dev/devnotes-rs/releases/latest/download/latest.json",
    public_key: "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEZBMjJGNDA1RkVGMEEzNkYKUldSdm8vRCtCZlFpK3IzSFdQSFZ0YlM3VTh5eXNpVDhueWp2SzNPYyt6VmVHQVJ6eWs1ZDBzeE4K",
};

/// ⚠️ Here, on the thread the window's loop will run on: on Windows that loop serves the icon
/// and the keys.
pub(crate) fn start(preferences: &Preferences, inbox: &Inbox) -> ui::Desktop {
    ui::Desktop {
        tray: start_tray(preferences, inbox.clone()),
        shortcuts: take_shortcuts(preferences, inbox.clone()),
        autostart: autostart(),
        notifier: platform::notify::system(METADATA.name, IDENTIFIER),
        dialog: dialog(inbox.clone()),
        updater: updater(),
        clipboard: platform::clipboard::system(),
        opener: opener(),
    }
}

#[cfg(not(feature = "e2e"))]
fn opener() -> Arc<dyn Opener + Send + Sync> {
    platform::desktop::system()
}

/// A scenario starts no program of the machine: what an attachment opens is read on the disk.
#[cfg(feature = "e2e")]
fn opener() -> Arc<dyn Opener + Send + Sync> {
    platform::desktop::from_scenario()
}

#[cfg(not(feature = "e2e"))]
fn updater() -> Arc<dyn Updater + Send + Sync> {
    platform::updater::system(&UPDATES)
}

/// A scenario is asked by nobody but the server it serves itself.
#[cfg(feature = "e2e")]
fn updater() -> Arc<dyn Updater + Send + Sync> {
    platform::updater::from_scenario(&UPDATES)
}

fn dialog(inbox: Inbox) -> Arc<dyn FileDialog + Send + Sync> {
    platform::dialog::system(move || inbox.post(Input::NoFileDialog))
}

fn start_tray(preferences: &Preferences, inbox: Inbox) -> Box<dyn Tray> {
    let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icons/32x32.png")) else {
        return Box::new(NoTray);
    };
    let picture = Picture { rgba: icon.rgba, width: icon.width, height: icon.height };
    let language = Settings::read(preferences).locale.language();
    platform::tray::system(picture, &ui::tray_labels(language), move |asked| {
        inbox.post(Input::Tray(asked));
    })
}

/// Named in the language of the launch where a Wayland desktop lists them.
#[cfg(not(feature = "e2e"))]
fn take_shortcuts(preferences: &Preferences, inbox: Inbox) -> Box<dyn Shortcuts> {
    let language = Settings::read(preferences).locale.language();
    platform::shortcuts::system(ui::global_keys(language), move |key| inbox.post(Input::Shortcut(key)))
}

/// A scenario presses no key of the machine (`--action` stands for it), and one held by a
/// person's own copy would open every run on a banner.
#[cfg(feature = "e2e")]
fn take_shortcuts(_preferences: &Preferences, _inbox: Inbox) -> Box<dyn Shortcuts> {
    Box::new(platform::shortcuts::NoShortcuts)
}

#[cfg(not(feature = "e2e"))]
fn autostart() -> Arc<dyn Autostart + Send + Sync> {
    platform::autostart::system()
}

/// A scenario flips the switch: it must not leave an entry in the session of whoever runs it.
#[cfg(feature = "e2e")]
fn autostart() -> Arc<dyn Autostart + Send + Sync> {
    Arc::new(platform::autostart::NoAutostart)
}
