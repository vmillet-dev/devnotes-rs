//! The egui interface: the application's frame, its state and its screens. It
//! calls the core directly, in the same process.

// The modules are private, so that rustc reports what nothing in the crate uses any more.
#![allow(unreachable_pub, reason = "`pub` inside the crate says: for its other modules")]

mod action;
mod api;
mod app;
mod backend;
mod banners;
mod gate;
mod http;
mod inputs;
mod keys;
mod notes;
mod palette;
mod services;
mod state;
#[cfg(test)]
mod testing;
mod theme;
mod titlebar;
mod tools;
mod widgets;

pub use app::{App, Desktop, Startup};
pub use backend::current_action;
pub use inputs::{Inbox, Input, channel};
pub use services::errors::ErrorNotifier;
pub use services::global_keys::described as global_keys;
pub use services::preferences::Preferences;
pub use services::settings::Settings;
pub use services::tray::labels as tray_labels;
