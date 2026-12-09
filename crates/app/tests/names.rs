//! The names Cargo and the file system keep literal (D36): edited by hand at a rename, each is
//! held here against the values, so that none is left behind.

use std::path::{Path, PathBuf};

fn here(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(file)
}

fn read(file: &str) -> String {
    std::fs::read_to_string(here(file)).unwrap()
}

/// A path with the slug written `{slug}`: one still spelling another slug stays as it was.
fn shaped(path: &toml::Value) -> String {
    path.as_str().unwrap().replace(brand::SLUG, "{slug}")
}

#[test]
fn the_binary_and_the_packages_are_named_by_the_values() {
    let manifest: toml::Table = toml::from_str(&read("Cargo.toml")).unwrap();
    let metadata = &manifest["package"]["metadata"];
    let packager = &metadata["packager"];
    let rpm = &metadata["generate-rpm"];

    assert_eq!(manifest["bin"][0]["name"].as_str(), Some(brand::SLUG));
    assert_eq!(packager["product-name"].as_str(), Some(brand::NAME));
    assert_eq!(packager["identifier"].as_str(), Some(brand::IDENTIFIER));
    assert_eq!(packager["binaries"][0]["path"].as_str(), Some(brand::SLUG));
    assert_eq!(packager["deb"]["package-name"].as_str(), Some(brand::SLUG));
    assert_eq!(rpm["name"].as_str(), Some(brand::SLUG));

    let mut deb: Vec<String> = packager["deb"]["files"].as_table().unwrap().values().map(shaped).collect();
    deb.sort();
    assert_eq!(deb, ["usr/share/doc/{slug}/changelog.gz", "usr/share/doc/{slug}/copyright"]);
    let assets: Vec<String> = rpm["assets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|asset| format!("{} → {}", shaped(&asset["source"]), shaped(&asset["dest"])))
        .collect();
    assert_eq!(
        assets,
        [
            "target/release/{slug} → /usr/bin/{slug}",
            "packaging/{slug}.desktop → /usr/share/applications/{slug}.desktop",
            "icons/32x32.png → /usr/share/icons/hicolor/32x32/apps/{slug}.png",
            "icons/128x128.png → /usr/share/icons/hicolor/128x128/apps/{slug}.png",
            "icons/icon.png → /usr/share/icons/hicolor/512x512/apps/{slug}.png",
            "../../LICENSE → /usr/share/licenses/{slug}/LICENSE",
            "target/release/notes/changelog.gz → /usr/share/doc/{slug}/changelog.gz",
        ]
    );
}

#[test]
fn the_desktop_entry_the_copyright_and_the_icon_are_named_by_the_values() {
    let entry = read(&format!("packaging/{}.desktop", brand::SLUG));
    let copyright = read("packaging/copyright");

    for line in
        [format!("Exec={}", brand::SLUG), format!("Icon={}", brand::SLUG), format!("Name={}", brand::NAME)]
    {
        assert!(entry.lines().any(|written| written == line), "{line}");
    }
    let upstream = format!("Upstream-Name: {}", brand::NAME);
    assert!(copyright.lines().any(|written| written == upstream), "{upstream}");
    assert!(here(&format!("icons/{}.svg", brand::SLUG)).is_file());
}
