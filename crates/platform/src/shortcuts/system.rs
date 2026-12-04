//! The keys themselves, which only a desktop can answer for: the OS checklist's
//! (`docs/recette/recette.html`).

use std::sync::Arc;

use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

use super::{Active, Global, NoShortcuts, Shortcuts, action_of, take_each};

#[cfg(target_os = "linux")]
mod gnome;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
mod wayland;

type Listener = Arc<dyn Fn(Global) + Send + Sync>;

struct System {
    manager: GlobalHotKeyManager,
    active: Active,
}

impl Shortcuts for System {
    fn set(&self, wanted: &[(Global, String)]) -> Vec<String> {
        self.release();
        let (taken, unavailable) = take_each(wanted, |key| self.manager.register(key));
        if let Ok(mut active) = self.active.lock() {
            *active = taken;
        }
        unavailable
    }

    fn release(&self) {
        let Ok(mut active) = self.active.lock() else {
            return;
        };
        let keys: Vec<HotKey> = active.drain(..).map(|(key, _)| key).collect();
        if let Err(error) = self.manager.unregister_all(&keys) {
            log::warn!("Global shortcuts not released: {error}");
        }
    }
}

/// ⚠️ Called on the window's thread: on Windows its message loop serves the keys. `described`
/// names each key where the desktop lists it, under Wayland.
#[cfg_attr(
    not(target_os = "linux"),
    expect(clippy::needless_pass_by_value, reason = "Wayland alone keeps the names")
)]
pub fn system(
    described: Vec<(Global, String)>,
    on_pressed: impl Fn(Global) + Send + Sync + 'static,
) -> Box<dyn Shortcuts> {
    let on_pressed: Listener = Arc::new(on_pressed);
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return wayland::start(described, on_pressed);
    }
    let _ = described;
    grabbed(on_pressed)
}

/// Taken by the application from the system: Windows, macOS, X11.
fn grabbed(on_pressed: Listener) -> Box<dyn Shortcuts> {
    let manager = match GlobalHotKeyManager::new() {
        Ok(manager) => manager,
        Err(error) => {
            log::warn!("No global shortcuts: {error}");
            return Box::new(NoShortcuts);
        }
    };
    let active = Active::default();
    let heard = Arc::clone(&active);
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        // Without this filter the release would replay the action.
        if event.state() == HotKeyState::Pressed
            && let Some(action) = action_of(&heard, event.id())
        {
            on_pressed(action);
        }
    }));
    Box::new(System { manager, active })
}
