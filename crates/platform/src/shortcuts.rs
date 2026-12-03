//! Keys taken from the whole machine: first come, first served, and the loser gets no error from
//! the system, so what could not be taken is answered and said. Under Wayland no application
//! listens outside its windows: the desktop holds them for it, through its global-shortcuts
//! portal or in its own settings, or nobody does and the person binds the command by hand.

#[cfg(target_os = "linux")]
mod notation;
mod system;

use std::str::FromStr;
use std::sync::{Arc, Mutex};

use global_hotkey::hotkey::HotKey;

pub use system::system;

/// Whether the system hears a key by its position rather than by the character it types: macOS
/// registers a key code, Windows a virtual key and X11 or a Wayland desktop a keysym, both the
/// layout's. A key is recorded as it will be heard, or it answers on another key than the one
/// pressed (on AZERTY, A and Q swap).
pub const BY_POSITION: bool = cfg!(target_os = "macos");

/// What a key can be bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    Palette,
    Capture,
    NewNote,
}

impl Global {
    /// Its name for `devnotes --action`, which a second launch hands over.
    pub fn name(self) -> &'static str {
        match self {
            Self::Palette => "palette",
            Self::Capture => "capture",
            Self::NewNote => "new-note",
        }
    }

    #[cfg(target_os = "linux")]
    fn named(name: &str) -> Option<Self> {
        [Self::Palette, Self::Capture, Self::NewNote]
            .into_iter()
            .find(|global| global.name() == name)
    }
}

/// Who holds the keys, which the preferences say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    /// The application itself, from the system: Windows, macOS, X11.
    Application,
    /// A Wayland desktop, through its global-shortcuts portal, which asked the person first.
    Portal,
    /// GNOME's own settings, where a custom shortcut runs `devnotes --action <name>`.
    DesktopSettings,
    /// Nobody: a Wayland desktop offering neither, where the person binds the command.
    Nobody,
}

pub trait Shortcuts {
    /// Takes `wanted` from scratch, or a replaced key would keep firing. Answers the keys it
    /// could not take, as they were written.
    fn set(&self, wanted: &[(Global, String)]) -> Vec<String>;
    /// Lets go of all of them: a key of ours would never reach a field listening for one.
    fn release(&self);
    fn holder(&self) -> Holder {
        Holder::Application
    }
}

/// Where the system takes no key, and the tests that have no use for one.
pub struct NoShortcuts;

impl Shortcuts for NoShortcuts {
    fn set(&self, _wanted: &[(Global, String)]) -> Vec<String> {
        Vec::new()
    }

    fn release(&self) {}
}

/// What a shortcut of the desktop's runs for `global`: this executable, an `AppImage` by its own
/// path, since the image mounted for this run goes with it.
pub fn command(global: Global) -> String {
    let executable = std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .map_or_else(|| "devnotes".to_owned(), |path| path.display().to_string());
    format!("{} --action {}", shell_quoted(&executable), global.name())
}

/// As a shell reads it back whole: GNOME splits a custom shortcut's command as a shell does.
fn shell_quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+:=@%,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// A list and not three constants: the keys change with the preferences.
type Active = Arc<Mutex<Vec<(HotKey, Global)>>>;

/// What was taken, and what was not: unreadable, or held by another application.
fn take_each<E: std::fmt::Display>(
    wanted: &[(Global, String)],
    mut register: impl FnMut(HotKey) -> Result<(), E>,
) -> (Vec<(HotKey, Global)>, Vec<String>) {
    let mut taken = Vec::new();
    let mut unavailable = Vec::new();
    for (action, accelerator) in wanted {
        let Ok(key) = HotKey::from_str(accelerator) else {
            log::warn!("Global shortcut {accelerator} unreadable");
            unavailable.push(accelerator.clone());
            continue;
        };
        match register(key) {
            Ok(()) => taken.push((key, *action)),
            Err(error) => {
                log::warn!("Global shortcut {accelerator} unavailable: {error}");
                unavailable.push(accelerator.clone());
            }
        }
    }
    (taken, unavailable)
}

fn action_of(active: &Active, id: u32) -> Option<Global> {
    let active = active.lock().ok()?;
    active
        .iter()
        .find(|(key, _)| key.id() == id)
        .map(|(_, action)| *action)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted() -> Vec<(Global, String)> {
        vec![
            (Global::Palette, "Ctrl+Alt+P".to_owned()),
            (Global::Capture, "Ctrl+Alt+V".to_owned()),
        ]
    }

    #[test]
    fn what_is_free_is_taken_and_found_again_by_its_id() {
        let (taken, unavailable) = take_each(&wanted(), |_| Ok::<(), String>(()));
        let id = taken[1].0.id();

        assert!(unavailable.is_empty());
        assert_eq!(
            action_of(&Arc::new(Mutex::new(taken)), id),
            Some(Global::Capture)
        );
    }

    #[test]
    fn a_key_another_application_holds_is_answered_and_the_others_still_taken() {
        let held = HotKey::from_str("Ctrl+Alt+P").unwrap();

        let (taken, unavailable) = take_each(&wanted(), |key| {
            if key == held {
                Err("already registered")
            } else {
                Ok(())
            }
        });

        assert_eq!(unavailable, ["Ctrl+Alt+P"]);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].1, Global::Capture);
    }

    #[test]
    fn a_key_that_does_not_read_is_answered_as_written() {
        let wanted = [(Global::NewNote, "Ctrl+Nothing".to_owned())];

        let (taken, unavailable) = take_each(&wanted, |_| Ok::<(), String>(()));

        assert!(taken.is_empty());
        assert_eq!(unavailable, ["Ctrl+Nothing"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn each_key_is_found_again_by_its_name() {
        for global in [Global::Palette, Global::Capture, Global::NewNote] {
            assert_eq!(Global::named(global.name()), Some(global));
        }
    }

    #[test]
    fn each_key_is_named_as_the_command_line_asks_for_it() {
        assert!(command(Global::NewNote).ends_with(" --action new-note"));
    }

    #[test]
    fn a_path_is_one_word_for_a_shell() {
        for (path, word) in [
            ("/usr/bin/devnotes", "/usr/bin/devnotes"),
            ("/a-b_c.d+e:f=g@h%i,j", "/a-b_c.d+e:f=g@h%i,j"),
            ("/home/a b/DevNotes", "'/home/a b/DevNotes'"),
            ("/home/Dev'Notes", r"'/home/Dev'\''Notes'"),
            ("/home/$a", "'/home/$a'"),
            ("/home/é", "'/home/é'"),
            ("", "''"),
        ] {
            assert_eq!(shell_quoted(path), word, "{path}");
        }
    }

    #[test]
    fn an_id_nobody_took_is_nothing() {
        let (taken, _) = take_each(&wanted(), |_| Ok::<(), String>(()));
        let active = Arc::new(Mutex::new(taken));

        assert_eq!(action_of(&active, 0), None);
        assert_eq!(action_of(&Active::default(), 1), None);
    }

    #[test]
    fn where_no_key_is_taken_nothing_is_said_to_be_missing() {
        assert!(NoShortcuts.set(&wanted()).is_empty());
        assert_eq!(NoShortcuts.holder(), Holder::Application);
    }

    #[test]
    fn the_keys_shipped_all_read() {
        for key in ["Ctrl+Alt+P", "Ctrl+Alt+V", "Ctrl+Alt+N", "Ctrl+Shift+F12"] {
            assert!(HotKey::from_str(key).is_ok(), "{key}");
        }
    }
}
