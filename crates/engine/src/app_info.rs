//! What the application says about itself: its names are `brand`'s (D36), its author and
//! toolchain are read by `build.rs` from what Cargo hands it and from `rust-toolchain.toml`. No
//! version here: the front asks the running binary, which cannot go stale.

/// A constant rather than a command: the titlebar reads the name synchronously.
pub struct AppMetadata {
    /// What the user is shown, which is not the technical name (`brand::SLUG`).
    pub name: &'static str,
    /// Opened by the about card, as an `https` link.
    pub repository: &'static str,
    pub author: &'static str,
    pub author_handle: &'static str,
    /// The toolchain the project pins, for the about card.
    pub rust_version: &'static str,
}

pub const METADATA: AppMetadata = AppMetadata {
    name: brand::NAME,
    repository: env!("CARGO_PKG_REPOSITORY"),
    author: env!("ENGINE_AUTHOR"),
    author_handle: brand::AUTHOR_HANDLE,
    rust_version: env!("ENGINE_RUST_VERSION"),
};
