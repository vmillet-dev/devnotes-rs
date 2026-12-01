//! The icon of the notification area and its menu. Its labels arrive translated: the language is
//! the interface's. A desktop without a tray answers `exists() == false`; a closed window hides
//! all the same, and a second launch calls it back.

mod system;

pub use system::system;

/// What the icon and its menu ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Reveal,
    NewNote,
    Capture,
    Palette,
    Quit,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Labels {
    /// The application's name, shown over the icon.
    pub tooltip: String,
    pub open: String,
    pub new_note: String,
    pub capture: String,
    pub palette: String,
    pub quit: String,
}

/// Straight RGBA, as the window's icon is decoded.
pub struct Picture {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

pub trait Tray {
    fn exists(&self) -> bool;
    fn set_labels(&self, labels: &Labels);
    /// At the exit: an icon left behind stays in the area until the mouse passes over it.
    fn remove(&self);
}

/// A desktop without a tray, and the tests that have no use for one.
pub struct NoTray;

impl Tray for NoTray {
    fn exists(&self) -> bool {
        false
    }

    fn set_labels(&self, _labels: &Labels) {}

    fn remove(&self) {}
}

const OPEN: &str = "open";
const NEW_NOTE: &str = "new-note";
const CAPTURE: &str = "capture";
const PALETTE: &str = "palette";
const QUIT: &str = "quit";

/// The menu, top to bottom, which each system draws: an entry's id and label, `None` the line
/// before Quit.
fn entries(labels: &Labels) -> [Option<(&'static str, &str)>; 6] {
    [
        Some((OPEN, &labels.open)),
        Some((NEW_NOTE, &labels.new_note)),
        Some((CAPTURE, &labels.capture)),
        Some((PALETTE, &labels.palette)),
        None,
        Some((QUIT, &labels.quit)),
    ]
}

/// What the menu's entry `item` asks: the system hands its id back, and a scenario names one.
pub fn asked_by(item: &str) -> Option<Asked> {
    match item {
        OPEN => Some(Asked::Reveal),
        NEW_NOTE => Some(Asked::NewNote),
        CAPTURE => Some(Asked::Capture),
        PALETTE => Some(Asked::Palette),
        QUIT => Some(Asked::Quit),
        _ => None,
    }
}

/// The picture as a `StatusNotifierItem` carries it: ARGB, byte by byte, where ours is RGBA.
#[cfg(target_os = "linux")]
fn argb(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_entry_of_the_menu_asks_its_own_thing() {
        assert_eq!(asked_by(OPEN), Some(Asked::Reveal));
        assert_eq!(asked_by(NEW_NOTE), Some(Asked::NewNote));
        assert_eq!(asked_by(CAPTURE), Some(Asked::Capture));
        assert_eq!(asked_by(PALETTE), Some(Asked::Palette));
        assert_eq!(asked_by(QUIT), Some(Asked::Quit));
        assert_eq!(asked_by("separator"), None);
    }

    #[test]
    fn the_menu_opens_on_open_and_ends_on_quit_below_a_line() {
        let labels = Labels {
            open: "Ouvrir".to_owned(),
            quit: "Quitter".to_owned(),
            ..Labels::default()
        };

        let entries = entries(&labels);

        assert_eq!(entries[0], Some((OPEN, "Ouvrir")));
        assert_eq!(entries[4], None);
        assert_eq!(entries[5], Some((QUIT, "Quitter")));
        assert!(
            entries
                .iter()
                .flatten()
                .all(|(id, _)| asked_by(id).is_some())
        );
    }

    #[test]
    fn without_a_tray_nothing_can_call_the_window_back() {
        assert!(!NoTray.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_pixel_moves_its_alpha_to_the_front() {
        let red_then_blue = [255, 0, 0, 128, 0, 0, 255, 255];

        assert_eq!(argb(&red_then_blue), [128, 255, 0, 0, 255, 0, 0, 255]);
    }
}
