//! The only reader of `[workspace.metadata]` in the root `Cargo.toml` (D36): Cargo hands no
//! metadata to a crate, so the values are read here and written as macros that expand to them.

use std::fmt::Write as _;
use std::path::Path;

const MANIFEST: &str = "../../Cargo.toml";

/// What a value must look like.
type Holds = fn(&str) -> bool;

/// Each value, and what it must look like: a value that cannot name a file, a folder, a URL or a
/// key stops the build rather than an installed copy.
const VALUES: [(&str, Holds); 6] = [
    ("display-name", |value| !value.trim().is_empty()),
    ("author-handle", |value| value.starts_with('@')),
    ("slug", |value| word(value, "-")),
    ("identifier", |value| value.split('.').count() >= 2 && value.split('.').all(|part| word(part, "-"))),
    ("file-extension", |value| word(value, "")),
    ("site", |value| value.starts_with("https://") && !value.ends_with('/')),
];

/// Lowercase ASCII letters and digits, and `also`, not empty and not starting with `also`.
fn word(value: &str, also: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    value.chars().next().is_some_and(plain) && value.chars().all(|c| plain(c) || also.contains(c))
}

fn main() {
    println!("cargo::rerun-if-changed={MANIFEST}");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let text = std::fs::read_to_string(Path::new(&manifest_dir).join(MANIFEST))
        .expect("the root manifest is readable");
    let manifest: toml::Table = toml::from_str(&text).expect("the root manifest is TOML");
    let values = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("metadata"))
        .expect("the root manifest has [workspace.metadata]");

    let mut macros = String::new();
    for (key, holds) in VALUES {
        let value = values
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_else(|| panic!("[workspace.metadata] {key} is a string"));
        assert!(holds(value), "[workspace.metadata] {key} = {value:?} cannot be used");
        let name = key.replace('-', "_");
        let _ = writeln!(
            macros,
            "#[macro_export]\nmacro_rules! {name} {{\n    () => {{\n        {value:?}\n    }};\n}}"
        );
    }
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out).join("values.rs"), macros).expect("values.rs is written");
}
