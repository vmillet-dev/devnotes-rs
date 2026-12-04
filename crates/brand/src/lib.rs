//! The application's names, written once in the root `Cargo.toml`'s `[workspace.metadata]` and
//! read here alone (D36). Every name in the code, on the disk and in the packages is one of these,
//! or made from one.
//!
//! Each is also a macro that expands to its literal (`brand::slug!()`), for a constant another
//! crate builds with `concat!`: `concat!(brand::slug!(), ".sqlite3")`.

include!(concat!(env!("OUT_DIR"), "/values.rs"));

/// What a person is shown: the window, the menus, the request header.
pub const NAME: &str = display_name!();

/// The author's handle, on the about card.
pub const AUTHOR_HANDLE: &str = author_handle!();

/// The technical name: the binary, the library's file, the preference keys, the system's names.
pub const SLUG: &str = slug!();

/// The profile's folder, and the packages' bundle identifier.
pub const IDENTIFIER: &str = identifier!();

/// The extension of an exported library, without its dot.
pub const EXTENSION: &str = file_extension!();

/// The website, without a trailing slash.
pub const SITE: &str = site!();
