//! GNOME without the portal (before 48, Ubuntu 24.04's 46): a custom shortcut of its own settings
//! for each key, running `devnotes --action <name>`, which a second launch hands over. Written
//! with `gsettings`, as the person's Keyboard settings would; they stay there if DevNotes is
//! uninstalled, which no package's removal could reach.

use std::io;
use std::process::Command;

use super::super::{Global, notation};

const LIST: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ENTRY: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const BASE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
/// Ours, among the person's: rewritten or removed with the preference, theirs left alone.
const OURS: &str = "devnotes-";

/// A GNOME session whose settings take custom shortcuts.
pub(super) fn offered() -> bool {
    let gnome = std::env::var("XDG_CURRENT_DESKTOP")
        .is_ok_and(|desktops| desktops.split(':').any(|desktop| desktop == "GNOME"));
    gnome && gsettings(&["get", LIST, "custom-keybindings"]).is_ok()
}

pub(super) fn bind(wanted: &[(Global, String)], described: &[(Global, String)]) -> io::Result<()> {
    let listed = notation::gvariant_list(&gsettings(&["get", LIST, "custom-keybindings"])?);
    let mut kept: Vec<String> = listed
        .into_iter()
        .filter(|path| !path.starts_with(&format!("{BASE}{OURS}")))
        .collect();
    for global in [Global::Palette, Global::Capture, Global::NewNote] {
        let path = format!("{BASE}{OURS}{}/", global.name());
        let entry = format!("{ENTRY}:{path}");
        let binding = wanted
            .iter()
            .find(|(named, _)| *named == global)
            .and_then(|(_, accelerator)| notation::gnome(accelerator));
        let Some(binding) = binding else {
            for key in ["name", "command", "binding"] {
                gsettings(&["reset", &entry, key])?;
            }
            continue;
        };
        let words = described
            .iter()
            .find(|(named, _)| *named == global)
            .map_or(global.name(), |(_, words)| words.as_str());
        let name = format!("DevNotes — {words}");
        gsettings(&["set", &entry, "name", &notation::gvariant(&name)])?;
        let command = super::super::command(global);
        gsettings(&["set", &entry, "command", &notation::gvariant(&command)])?;
        gsettings(&["set", &entry, "binding", &notation::gvariant(&binding)])?;
        kept.push(path);
    }
    let list: Vec<String> = kept.iter().map(|path| notation::gvariant(path)).collect();
    gsettings(&[
        "set",
        LIST,
        "custom-keybindings",
        &format!("[{}]", list.join(", ")),
    ])?;
    Ok(())
}

fn gsettings(arguments: &[&str]) -> io::Result<String> {
    let output = Command::new("gsettings").args(arguments).output()?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(said.trim().to_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
