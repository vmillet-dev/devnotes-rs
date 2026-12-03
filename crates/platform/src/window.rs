//! The window's size and place, remembered between two launches. Never whether it was
//! visible: the window starts hidden and shows itself when its first frame is ready.

use std::ffi::OsStr;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// In points, the unit of egui's viewport.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

/// A session with no X server left (D15): winit 0.30 can neither place nor hide a window there.
pub fn is_native_wayland() -> bool {
    cfg!(target_os = "linux")
        && only_wayland(
            std::env::var_os("DISPLAY").as_deref(),
            std::env::var_os("WAYLAND_DISPLAY").as_deref(),
        )
}

/// Whether a window put out of sight can be called back. Nothing hides one under native Wayland, and
/// on macOS a click on the Dock brings back a window that is minimised, not one that is hidden.
pub fn can_hide() -> bool {
    !cfg!(target_os = "macos") && !is_native_wayland()
}

fn only_wayland(x11: Option<&OsStr>, wayland: Option<&OsStr>) -> bool {
    x11.is_none() && wayland.is_some()
}

/// `None` for a first launch, and for a file that does not read: the default size is a fine
/// answer to either.
pub fn read(file: &Path) -> Option<Geometry> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(&text)
        .inspect_err(|error| log::warn!("The window geometry is unreadable: {error}"))
        .ok()
}

/// Staged then renamed: a crash halfway leaves the previous geometry, never half of one.
pub fn write(file: &Path, geometry: &Geometry) -> io::Result<()> {
    if let Some(directory) = file.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let staged = file.with_extension("json.part");
    std::fs::write(&staged, serde_json::to_vec_pretty(geometry)?)?;
    std::fs::rename(&staged, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACED: Geometry = Geometry {
        x: 40.0,
        y: 30.0,
        width: 1_200.0,
        height: 800.0,
        maximized: false,
    };

    #[test]
    fn a_display_of_x11_wins_over_wayland() {
        let named = Some(OsStr::new(":0"));

        assert!(only_wayland(None, named));
        assert!(!only_wayland(named, named));
        assert!(!only_wayland(None, None));
    }

    #[test]
    fn a_geometry_written_reads_back_the_same() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("nested").join("window.json");

        write(&file, &PLACED).unwrap();

        assert_eq!(read(&file), Some(PLACED));
        assert!(!file.with_extension("json.part").exists());
    }

    #[test]
    fn a_missing_or_damaged_file_reads_as_none() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("window.json");
        assert_eq!(read(&file), None);

        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(read(&file), None);
    }

    /// The file as it was first written, for a window already placed.
    #[test]
    fn a_geometry_is_stored_under_its_own_names() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("window.json");
        write(&file, &PLACED).unwrap();

        let stored: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let expected = serde_json::json!({"x": 40.0, "y": 30.0, "width": 1200.0, "height": 800.0, "maximized": false});
        assert_eq!(stored, expected);
    }

    #[test]
    fn a_geometry_written_again_replaces_the_one_before() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("window.json");
        write(&file, &PLACED).unwrap();
        let moved = Geometry {
            x: -8.0,
            maximized: true,
            ..PLACED
        };

        write(&file, &moved).unwrap();
        assert_eq!(read(&file), Some(moved));
    }

    #[test]
    fn a_geometry_is_written_nowhere_a_folder_cannot_be() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("file"), "").unwrap();

        assert!(write(&directory.path().join("file").join("window.json"), &PLACED).is_err());
    }
}
