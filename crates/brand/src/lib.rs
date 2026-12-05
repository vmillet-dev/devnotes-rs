//! The application's names, written once in the root `Cargo.toml`'s `[workspace.metadata]` and
//! read here alone (D36). Every name in the code, on the disk and in the packages is one of these,
//! or made from one.

/// What a person is shown: the window, the menus, the request header.
pub const NAME: &str = env!("BRAND_DISPLAY_NAME");

/// The author's handle, on the about card.
pub const AUTHOR_HANDLE: &str = env!("BRAND_AUTHOR_HANDLE");

/// The technical name: the binary, the library's file, the preference keys, the system's names.
pub const SLUG: &str = env!("BRAND_SLUG");

/// The profile's folder, and the packages' bundle identifier.
pub const IDENTIFIER: &str = env!("BRAND_IDENTIFIER");

/// The extension of an exported library, without its dot.
pub const EXTENSION: &str = env!("BRAND_FILE_EXTENSION");

/// The website, without a trailing slash.
pub const SITE: &str = env!("BRAND_SITE");
