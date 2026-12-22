//! The bytes are not here: the database holds a record, and the file lives in the library's
//! `attachments/` under a name derived from the id — two `image.png` must not overwrite each
//! other, and a name from outside has no business deciding a write path.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::count::saturating_u32;
use crate::error::{FileContext, StorageError, ValidationError};

/// 10 MB: past that it is no longer a screenshot pasted next to a note.
pub const MAX_BYTES: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub id: String,
    pub note_id: String,
    /// The original name, the one displayed. Never used as a path.
    pub file_name: String,
    pub mime_type: String,
    /// `u32` and not `u64`: Specta refuses what JSON cannot carry without loss.
    pub byte_size: u32,
    pub created_at: DateTime<Utc>,
}

impl Attachment {
    pub fn stored_name(&self) -> String {
        stored_name(&self.id, &self.file_name)
    }

    /// Where its decrypted copy goes under the copies' directory: a folder of its own, so two
    /// of one name do not meet, and the file under its own name, as the program opening it shows.
    pub fn opened_copy(&self) -> PathBuf {
        PathBuf::from(contained(&self.id)).join(copy_name(&self.id, &self.file_name))
    }

    /// Whether opening it may run it: any type that is not a document known here. Read off its
    /// name, as the system will; the record's own type is what an import wrote.
    pub fn may_run(&self) -> bool {
        mime_of(&self.file_name) == UNKNOWN
    }
}

/// Past this, the name is cut before its extension: the profile's path comes first.
const COPY_NAME_CHARS: usize = 100;

/// A name Windows takes as a file: what it forbids replaced, no trailing dot or space, no
/// device name (`CON`, `NUL`…), which fall back on the stored name.
fn copy_name(id: &str, file_name: &str) -> String {
    let replaced: String = file_name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let mut name = replaced.trim_end_matches(['.', ' ']).trim_start().to_string();
    if name.chars().count() > COPY_NAME_CHARS {
        let extension = extension_of(&name).map(|extension| format!(".{extension}"));
        let kept = COPY_NAME_CHARS - extension.as_ref().map_or(0, String::len);
        name = name.chars().take(kept).collect::<String>() + extension.as_deref().unwrap_or("");
    }
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if name.is_empty() || device {
        return stored_name(id, file_name);
    }
    name
}

/// What an id may contribute to a file name. ⚠️ An imported id is whatever the file said, and
/// `stored_name` is joined onto the attachments directory by the writes and by the sweeps that
/// delete: filtering here makes a traversing name unrepresentable for every caller.
fn contained(id: &str) -> String {
    let kept: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();

    // Only an id this application did not generate reaches this, and the import replaces
    // those. Two collide rather than one writing outside the directory.
    if kept.is_empty() {
        return "attachment".to_string();
    }

    kept
}

/// Lowercase and alphanumeric: separators, `..` or colons would escape the directory.
fn extension_of(file_name: &str) -> Option<String> {
    let candidate = file_name.rsplit_once('.')?.1;
    if candidate.is_empty() || candidate.len() > 8 || !candidate.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }

    Some(candidate.to_ascii_lowercase())
}

pub fn stored_name(id: &str, file_name: &str) -> String {
    let id = contained(id);

    match extension_of(file_name) {
        Some(extension) => format!("{id}.{extension}"),
        None => id,
    }
}

const UNKNOWN: &str = "application/octet-stream";

/// Deliberately short: an unknown type stays attachable, it is simply not previewed, and asked
/// about before it is opened.
pub fn mime_of(file_name: &str) -> String {
    let mime = match extension_of(file_name).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("bmp") => "image/bmp",
        Some("pdf") => "application/pdf",
        Some("json") => "application/json",
        Some("txt" | "log" | "md") => "text/plain",
        Some("csv") => "text/csv",
        Some("zip") => "application/zip",
        _ => UNKNOWN,
    };

    mime.to_string()
}

/// Stripped of any path: an import must not show `../../secrets/key.pem` as a note's own.
pub fn display_name(path: &str) -> Result<String, ValidationError> {
    let trimmed = path.rsplit(['/', '\\']).next().unwrap_or_default().trim().to_string();

    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err(ValidationError::new("fileName", "unreadable file name"));
    }

    Ok(trimmed)
}

/// The caller supplies a readable timestamp, this guarantees the extension, without which
/// `mime_of` answers `application/octet-stream` and skips the preview.
pub fn png_name(base: &str) -> String {
    let trimmed = base.trim();
    let stem = if trimmed.is_empty() { "capture" } else { trimmed };

    if stem.to_ascii_lowercase().ends_with(".png") { stem.to_string() } else { format!("{stem}.png") }
}

/// Encodes raw RGBA — what the system clipboard hands over — into PNG.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, StorageError> {
    let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() < expected {
        return Err(StorageError::File(format!(
            "clipboard image of {width}×{height} carries {} bytes, {expected} expected",
            rgba.len()
        )));
    }

    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().context("png header")?;
        writer.write_image_data(&rgba[..expected]).context("png data")?;
    }

    Ok(png)
}

/// The limit is said in megabytes, the unit a person reads it in.
pub const MAX_MEGABYTES: u32 = 10;

const _: () = assert!(MAX_BYTES == MAX_MEGABYTES as u64 * 1024 * 1024);

pub fn validate_size(byte_size: u64, name: &str) -> Result<u32, StorageError> {
    if byte_size > MAX_BYTES {
        return Err(StorageError::TooLarge { name: name.to_string(), limit_mb: MAX_MEGABYTES });
    }

    Ok(saturating_u32(byte_size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment(id: &str, file_name: &str) -> Attachment {
        Attachment {
            id: id.to_string(),
            note_id: "n-1".to_string(),
            file_name: file_name.to_string(),
            mime_type: mime_of(file_name),
            byte_size: 3,
            created_at: DateTime::<Utc>::UNIX_EPOCH,
        }
    }

    #[test]
    fn a_stored_name_is_the_id_and_the_extension_lowercased() {
        let cases = [
            ("a-1", "Capture.PNG", "a-1.png"),
            ("a-1", "archive.tar.gz", "a-1.gz"),
            ("a-1", "notes", "a-1"),
            ("3f2504e0-4f89-41d3-9a0c-0305e82c3301", "x.png", "3f2504e0-4f89-41d3-9a0c-0305e82c3301.png"),
        ];

        for (id, file_name, stored) in cases {
            assert_eq!(stored_name(id, file_name), stored, "{file_name}");
        }
    }

    /// The type an import wrote changes nothing: the system goes by the name.
    #[test]
    fn only_a_document_known_by_its_name_is_opened_without_asking() {
        for name in ["capture.PNG", "facture.pdf", "notes.md", "data.csv", "logs.zip"] {
            assert!(!attachment("a-1", name).may_run(), "{name}");
        }
        for name in ["facture.pdf.exe", "run.bat", "a.lnk", "page.html", "a.docm", "setup", "photo.png."] {
            let imported = Attachment { mime_type: "application/pdf".to_string(), ..attachment("a-1", name) };
            assert!(imported.may_run(), "{name}");
        }
    }

    /// An import decides the id: a record claiming `../vault` must not reach the key file.
    #[test]
    fn a_stored_name_is_one_plain_component_whatever_id_it_is_given() {
        use std::path::{Component, Path};

        let hostile = [
            "../vault",
            "..\\vault",
            "../../../../Users/me/Startup/run",
            "/etc/passwd",
            "C:\\Windows\\System32\\drivers\\etc\\hosts",
            "..",
            ".",
            "",
            "a/b",
        ];

        for id in hostile {
            for file_name in ["capture.png", "no-extension"] {
                let name = stored_name(id, file_name);
                let parts: Vec<Component<'_>> = Path::new(&name).components().collect();
                assert!(
                    matches!(parts.as_slice(), [Component::Normal(_)]),
                    "{id:?} + {file_name:?} gave {name:?}"
                );
            }
        }
        assert_eq!(stored_name("../../etc", "x.png"), "etc.png");
        assert_eq!(stored_name("", "x.png"), "attachment.png");
    }

    #[test]
    fn a_stored_name_drops_an_extension_that_is_not_plain_letters_and_digits() {
        let cases = [
            ("a-1", "x.p/ng", "a-1"),
            ("a-1", "x.ph:p", "a-1"),
            ("a-1", "x.abcdefghi", "a-1"),
            ("a-1", "x.", "a-1"),
        ];

        for (id, file_name, stored) in cases {
            assert_eq!(stored_name(id, file_name), stored, "{id:?} {file_name:?}");
        }
    }

    /// An unknown type stays attachable; it is only not previewed.
    #[test]
    fn a_type_is_read_from_the_extension() {
        let cases = [
            ("a.PNG", "image/png"),
            ("a.jpeg", "image/jpeg"),
            ("a.jpg", "image/jpeg"),
            ("a.svg", "image/svg+xml"),
            ("a.pdf", "application/pdf"),
            ("a.log", "text/plain"),
            ("a.csv", "text/csv"),
            ("a.exe", "application/octet-stream"),
            ("a", "application/octet-stream"),
        ];

        for (file_name, mime) in cases {
            assert_eq!(mime_of(file_name), mime, "{file_name}");
        }
    }

    #[test]
    fn a_displayed_name_is_the_file_s_own_without_any_path() {
        let cases = [
            ("../../secrets/key.pem", "key.pem"),
            ("C:\\Users\\me\\report.pdf", "report.pdf"),
            ("  spaced.txt ", "spaced.txt"),
        ];

        for (path, shown) in cases {
            assert_eq!(display_name(path), Ok(shown.to_string()), "{path}");
        }
        for unreadable in ["", "folder/", ".", "..", "  "] {
            assert_eq!(display_name(unreadable).unwrap_err().field, "fileName", "{unreadable:?}");
        }
    }

    /// Without its extension a pasted image would not be previewed.
    #[test]
    fn a_pasted_image_is_named_as_a_png() {
        let cases = [
            ("", "capture.png"),
            (" shot ", "shot.png"),
            ("Screen.PNG", "Screen.PNG"),
            ("photo.jpg", "photo.jpg.png"),
        ];

        for (base, named) in cases {
            assert_eq!(png_name(base), named, "{base:?}");
        }
    }

    /// What the clipboard hands over is raw RGBA; bytes past the image are not read.
    #[test]
    fn raw_pixels_are_encoded_as_a_png() {
        let red = [255, 0, 0, 255];

        let png = encode_png(1, 1, &red).unwrap();

        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(encode_png(1, 1, &[red, red].concat()).unwrap(), png);
    }

    #[test]
    fn an_image_without_pixels_or_short_of_them_is_refused() {
        for (width, height, bytes) in [(0, 1, 4), (1, 0, 4), (2, 2, 15)] {
            let rgba = vec![0; bytes];

            assert!(
                matches!(encode_png(width, height, &rgba), Err(StorageError::File(_))),
                "{width}×{height} with {bytes} bytes"
            );
        }
    }

    #[test]
    fn a_file_is_attached_up_to_ten_megabytes_and_refused_past_them() {
        assert_eq!(validate_size(MAX_BYTES, "big.bin").unwrap(), 10 * 1024 * 1024);
        assert!(matches!(
            validate_size(MAX_BYTES + 1, "big.bin"),
            Err(StorageError::TooLarge { name, limit_mb: 10 }) if name == "big.bin"
        ));
    }

    /// Two copies of one name must not meet: each sits in a folder of its own.
    #[test]
    fn an_opened_copy_sits_in_a_folder_of_its_own_under_its_own_name() {
        assert_eq!(attachment("a-1", "Rapport.pdf").opened_copy(), PathBuf::from("a-1").join("Rapport.pdf"));
        assert_eq!(attachment("../a-1", "x.pdf").opened_copy(), PathBuf::from("a-1").join("x.pdf"));
    }

    /// What Windows forbids is replaced; a device name or nothing left falls back on the
    /// stored name.
    #[test]
    fn an_opened_copy_is_named_as_windows_accepts_a_file() {
        let cases = [
            ("a<b>:c?.txt", "a_b__c_.txt"),
            ("tab\tname.txt", "tab_name.txt"),
            ("name. . ", "name"),
            ("  lead.txt", "lead.txt"),
            ("CON.txt", "a-1.txt"),
            ("nul", "a-1"),
            ("com1.log", "a-1.log"),
            ("LPT9", "a-1"),
            ("COM10.txt", "COM10.txt"),
            ("console.txt", "console.txt"),
            ("...", "a-1"),
        ];

        for (file_name, copy) in cases {
            let opened = attachment("a-1", file_name).opened_copy();
            assert_eq!(opened, PathBuf::from("a-1").join(copy), "{file_name:?}");
        }
    }

    /// The profile's path comes first: a long name is cut, its extension kept.
    #[test]
    fn a_long_opened_copy_name_is_cut_before_its_extension() {
        let long = "a".repeat(150);

        let with_extension = attachment("a-1", &format!("{long}.pdf")).opened_copy();
        let without = attachment("a-1", &long).opened_copy();

        let name = |path: &std::path::Path| path.file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name(&with_extension), format!("{}.pdf", "a".repeat(96)));
        assert_eq!(name(&without), "a".repeat(100));
    }
}
