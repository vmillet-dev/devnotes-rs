//! Nothing here knows the database.
//!
//! The export is a zip: the bundle at the root, one entry per attachment under `attachments/`,
//! pulled one at a time. Not base64 inside the JSON, which costs a third more bytes and holds
//! every screenshot three times in memory on import. The library's key never leaves: the files
//! are opened on the way out, then written in the clear or resealed under this file's phrase.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::model::{Bundle, ExportReport, IncomingBundle};
use super::protect::{self, Recipe};
use crate::attachments::model::{Attachment, MAX_BYTES};
use crate::count::saturating_u32;
use crate::error::{FileContext, StorageError};
use crate::vault::key::{SEALED_OVERHEAD, Vault};

const BUNDLE_ENTRY: &str = "bundle.json";
const ATTACHMENTS_ENTRY: &str = "attachments";

/// ⚠️ Present only in a protected export, and instead of `bundle.json`, never beside it: a
/// reader that cannot open it must find no plaintext bundle to fall back on.
const SEALED_ENTRY: &str = "bundle.sealed";

/// Beside the sealed payload, in the clear: a reader needs the salt and the cost to derive
/// the key, and neither is secret.
const RECIPE_ENTRY: &str = "recipe.json";

/// What a zip opens with. A plain JSON export from before the archive is still read.
const ZIP_MAGIC: [u8; 4] = [b'P', b'K', 0x03, 0x04];

/// How far an entry may expand past its compressed size: JSON deflates to about a tenth, and a
/// hundred times is a decompression bomb, not an export.
const MAX_EXPANSION: u64 = 100;
/// A floor under that ratio, so a small entry is never refused over it.
const MIN_CEILING: u64 = 64 * 1024 * 1024;
/// A bundle written as plain JSON, outside an archive: as much as an archive's may expand to.
const PLAIN_CEILING: u64 = MIN_CEILING * 4;

fn zip_error(error: &zip::result::ZipError) -> StorageError {
    StorageError::File(error.to_string())
}

fn deflated() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
}

/// A PNG is compressed already, and ciphertext does not compress at all.
fn stored_as_is() -> SimpleFileOptions {
    SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
}

/// ⚠️ Staged beside the target, in the same directory, then renamed: a truncating write
/// destroys the previous export the day the disk fills, and a rename across volumes is not
/// atomic. Without `passphrase` the file is plaintext, which the interface says before writing.
pub fn write(
    path: &str,
    bundle: &Bundle,
    attachments: &Path,
    library: &Vault,
    passphrase: Option<&str>,
) -> Result<ExportReport, StorageError> {
    let json = serde_json::to_string_pretty(bundle)
        .map_err(|error| StorageError::File(error.to_string()))?;

    let protection = passphrase.map(protect::seal_with).transpose()?;

    let staged = staging_path(path);
    let (stored, unreadable) = match archive(
        &staged,
        &json,
        &bundle.attachments,
        attachments,
        library,
        protection.as_ref(),
    ) {
        Ok(stored) => stored,
        Err(error) => {
            let _ = std::fs::remove_file(&staged);
            return Err(error);
        }
    };

    if let Err(error) = crate::durable::replace(&staged, Path::new(path)) {
        let _ = std::fs::remove_file(&staged);
        return Err(StorageError::File(format!("{path}: {error}")));
    }

    Ok(ExportReport {
        notes: saturating_u32(bundle.notes.len()),
        spaces: saturating_u32(bundle.spaces.len()),
        folders: saturating_u32(bundle.folders.len()),
        attachments: stored,
        attachments_unreadable: unreadable,
        protected: passphrase.is_some(),
    })
}

fn archive(
    staged: &Path,
    json: &str,
    records: &[Attachment],
    source: &Path,
    library: &Vault,
    protection: Option<&(Vault, Recipe)>,
) -> Result<(u32, u32), StorageError> {
    let target = File::create(staged).context(staged.display().to_string())?;
    let mut writer = ZipWriter::new(target);

    // The recipe first, in the clear: a reader derives the key before asking for a phrase.
    if let Some((_, recipe)) = protection {
        let written = serde_json::to_string_pretty(recipe)
            .map_err(|error| StorageError::File(error.to_string()))?;
        writer
            .start_file(RECIPE_ENTRY, deflated())
            .map_err(|error| zip_error(&error))?;
        writer.write_all(written.as_bytes()).context(RECIPE_ENTRY)?;
    }

    if let Some((vault, _)) = protection {
        writer
            .start_file(SEALED_ENTRY, stored_as_is())
            .map_err(|error| zip_error(&error))?;
        writer
            .write_all(&vault.seal_bytes(json.as_bytes())?)
            .context(SEALED_ENTRY)?;
    } else {
        writer
            .start_file(BUNDLE_ENTRY, deflated())
            .map_err(|error| zip_error(&error))?;
        writer.write_all(json.as_bytes()).context(BUNDLE_ENTRY)?;
    }

    let (mut stored, mut unreadable) = (0, 0);
    for record in records {
        let name = record.stored_name();

        // A record whose file is missing leaves the export rather than failing it; the import
        // reports it as `attachments_missing`.
        let Ok(sealed) = std::fs::read(source.join(&name)) else {
            continue;
        };

        // One that cannot be opened is left out and counted: the export is the one copy that
        // needs no passphrase, and a damaged file must not cost it.
        let Ok(plain) = library.open_bytes(&sealed) else {
            unreadable += 1;
            continue;
        };
        let bytes = match protection {
            Some((vault, _)) => vault.seal_bytes(&plain)?,
            None => plain,
        };

        writer
            .start_file(format!("{ATTACHMENTS_ENTRY}/{name}"), stored_as_is())
            .map_err(|error| zip_error(&error))?;
        writer.write_all(&bytes).context(name)?;
        stored += 1;
    }

    writer.finish().map_err(|error| zip_error(&error))?;

    Ok((stored, unreadable))
}

/// The bundle, and whatever carries the attachment bytes that belong with it. Answers
/// [`StorageError::PassphraseRequired`] for a protected file offered without one: only looking
/// inside can tell.
pub fn read(
    path: &str,
    passphrase: Option<&str>,
) -> Result<(IncomingBundle, Payload), StorageError> {
    let Some(mut archive) = open_archive(path)? else {
        let file = File::open(path).context(path)?;
        let raw = read_at_most(file, PLAIN_CEILING)
            .context(path)?
            .ok_or_else(|| {
                StorageError::ImportFormat(format!("the file is past {PLAIN_CEILING} bytes"))
            })?;
        let json = String::from_utf8(raw)
            .map_err(|_| StorageError::ImportFormat("the bundle is not text".to_string()))?;
        return Ok((super::model::read_bundle(&json)?, Payload::Empty));
    };

    let Some(recipe) = read_recipe(&mut archive)? else {
        let raw = entry(&mut archive, BUNDLE_ENTRY)?;
        let json = String::from_utf8(raw)
            .map_err(|_| StorageError::ImportFormat("the bundle is not text".to_string()))?;

        return Ok((
            super::model::read_bundle(&json)?,
            Payload::Archive {
                archive: Box::new(archive),
                vault: None,
            },
        ));
    };

    let Some(passphrase) = passphrase else {
        return Err(StorageError::PassphraseRequired);
    };

    let vault = protect::open_with(passphrase, &recipe)?;
    let sealed = entry(&mut archive, SEALED_ENTRY)?;

    // The payload's own tag is the check: the file carries no separate verifier.
    let raw = vault
        .open_bytes(&sealed)
        .map_err(|_| StorageError::WrongPassphrase)?;
    let json = String::from_utf8(raw)
        .map_err(|_| StorageError::ImportFormat("the bundle is not text".to_string()))?;

    Ok((
        super::model::read_bundle(&json)?,
        Payload::Archive {
            archive: Box::new(archive),
            vault: Some(vault),
        },
    ))
}

/// Whether a file will want a phrase, asked without one so the interface can prompt. Reads the
/// recipe alone: going through [`read`] would parse the whole bundle only to throw it away.
pub fn is_protected(path: &str) -> Result<bool, StorageError> {
    let Some(mut archive) = open_archive(path)? else {
        return Ok(false);
    };

    Ok(read_recipe(&mut archive)?.is_some())
}

/// `None` for a file that is not a zip: a `.json` export, with no attachments and no phrase.
fn open_archive(path: &str) -> Result<Option<ZipArchive<File>>, StorageError> {
    let mut file = File::open(path).context(path)?;

    let mut magic = [0u8; 4];
    let zipped = file.read_exact(&mut magic).is_ok() && magic == ZIP_MAGIC;
    file.seek(SeekFrom::Start(0)).context(path)?;

    if !zipped {
        return Ok(None);
    }

    Ok(Some(ZipArchive::new(file).map_err(|error| {
        StorageError::ImportFormat(error.to_string())
    })?))
}

fn read_recipe(archive: &mut ZipArchive<File>) -> Result<Option<Recipe>, StorageError> {
    if archive.by_name(RECIPE_ENTRY).is_err() {
        return Ok(None);
    }

    let raw = entry(archive, RECIPE_ENTRY)?;
    let recipe: Recipe = serde_json::from_slice(&raw)
        .map_err(|error| StorageError::ImportFormat(format!("unreadable recipe: {error}")))?;

    Ok(Some(recipe))
}

fn entry(archive: &mut ZipArchive<File>, name: &str) -> Result<Vec<u8>, StorageError> {
    let mut entry = archive
        .by_name(name)
        .map_err(|_| StorageError::ImportFormat(format!("no {name} in the archive")))?;

    let ceiling = entry
        .compressed_size()
        .saturating_mul(MAX_EXPANSION)
        .max(MIN_CEILING);

    read_at_most(&mut entry, ceiling)
        .context(name)?
        .ok_or_else(|| StorageError::ImportFormat(format!("{name} expands past {ceiling} bytes")))
}

/// `None` past `limit`. Read through `take`, so a stream announcing less cannot deliver more.
fn read_at_most(reader: impl Read, limit: u64) -> std::io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;

    Ok((bytes.len() as u64 <= limit).then_some(bytes))
}

/// The attachment bytes of an import, handed over one at a time. `Debug` says nothing about
/// the key it may hold.
pub enum Payload {
    /// A `.json` export: it carried no attachments.
    Empty,
    Archive {
        archive: Box<ZipArchive<File>>,
        /// `None` for a plaintext archive; the export's own key for a protected one.
        vault: Option<Vault>,
    },
}

impl std::fmt::Debug for Payload {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => formatter.write_str("Payload::Empty"),
            Self::Archive { vault, .. } => formatter.write_str(if vault.is_some() {
                "Payload::Archive(protected)"
            } else {
                "Payload::Archive"
            }),
        }
    }
}

impl Payload {
    /// `None` when the archive lacks the bytes, holds more than an attachment may, or holds
    /// them under a key that will not open: the import reports all three as missing.
    pub fn take(&mut self, stored_name: &str) -> Option<Vec<u8>> {
        let Self::Archive { archive, vault } = self else {
            return None;
        };

        let mut entry = archive
            .by_name(&format!("{ATTACHMENTS_ENTRY}/{stored_name}"))
            .ok()?;
        let limit = MAX_BYTES + vault.as_ref().map_or(0, |_| SEALED_OVERHEAD as u64);
        let bytes = read_at_most(&mut entry, limit).ok()??;

        let plain = match vault {
            Some(vault) => vault.open_bytes(&bytes).ok()?,
            None => bytes,
        };

        (plain.len() as u64 <= MAX_BYTES).then_some(plain)
    }
}

fn staging_path(path: &str) -> PathBuf {
    let target = Path::new(path);
    let name = target
        .file_name()
        .map_or_else(|| OsString::from("export"), OsStr::to_os_string);

    let mut staged = OsString::from(".");
    staged.push(name);
    staged.push(format!(".{}.tmp", Uuid::new_v4()));

    target.with_file_name(staged)
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;

    use super::*;
    use crate::attachments::sealed::write_sealed;
    use crate::notes::fixtures::{NOW, at, note};
    use crate::notes::model::Note;
    use crate::vault::key::Cost;

    fn library() -> Vault {
        Vault::derive("the library", b"0123456789abcdef", Cost::FOR_TESTS).unwrap()
    }

    fn attachment(id: &str, file_name: &str) -> Attachment {
        Attachment {
            id: id.to_string(),
            note_id: "n-1".to_string(),
            file_name: file_name.to_string(),
            mime_type: crate::attachments::model::mime_of(file_name),
            byte_size: 5,
            created_at: DateTime::<chrono::Utc>::UNIX_EPOCH,
        }
    }

    fn bundle(attachments: Vec<Attachment>) -> Bundle {
        Bundle {
            version: crate::transfer::model::FORMAT_VERSION,
            exported_at: at(NOW),
            spaces: Vec::new(),
            folders: Vec::new(),
            notes: vec![note()],
            attachments,
        }
    }

    /// A scratch folder holding the library's sealed attachment files, and the export's path.
    struct Scratch {
        _folder: tempfile::TempDir,
        attachments: PathBuf,
        export: String,
    }

    fn scratch() -> Scratch {
        let folder = tempfile::tempdir().unwrap();
        let attachments = folder.path().join("attachments");
        std::fs::create_dir_all(&attachments).unwrap();
        let export = folder
            .path()
            .join("notes.devnotes")
            .to_string_lossy()
            .to_string();
        Scratch {
            _folder: folder,
            attachments,
            export,
        }
    }

    fn sealed_beside(scratch: &Scratch, record: &Attachment, bytes: &[u8]) {
        write_sealed(
            &library(),
            &scratch.attachments.join(record.stored_name()),
            bytes,
        )
        .unwrap();
    }

    fn entries(path: &str) -> Vec<String> {
        let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut names: Vec<String> = (0..archive.len())
            .map(|at| archive.by_index(at).unwrap().name().unwrap().to_string())
            .collect();
        names.sort();
        names
    }

    fn entry_bytes(path: &str, name: &str) -> Vec<u8> {
        let mut archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut bytes = Vec::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
    }

    /// A zip of these entries, each written as given.
    fn zip_of(path: &Path, files: &[(&str, &[u8])]) {
        let mut writer = ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in files {
            writer.start_file(*name, deflated()).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    fn notes_of(read: &(IncomingBundle, Payload)) -> &[Note] {
        &read.0.bundle.notes
    }

    /// The library's key never leaves: its files are opened on the way out.
    #[test]
    fn a_plain_export_is_an_archive_of_the_bundle_and_the_attachments_in_the_clear() {
        let scratch = scratch();
        let record = attachment("a-1", "shot.png");
        sealed_beside(&scratch, &record, b"pixels");

        let report = write(
            &scratch.export,
            &bundle(vec![record]),
            &scratch.attachments,
            &library(),
            None,
        )
        .unwrap();

        assert_eq!(
            entries(&scratch.export),
            ["attachments/a-1.png", "bundle.json"]
        );
        assert_eq!(
            entry_bytes(&scratch.export, "attachments/a-1.png"),
            b"pixels"
        );
        let json = String::from_utf8(entry_bytes(&scratch.export, "bundle.json")).unwrap();
        assert!(json.contains(&note().title));
        assert_eq!(
            (report.notes, report.attachments, report.protected),
            (1, 1, false)
        );
    }

    /// No plaintext bundle to fall back on: the sealed one replaces it, the recipe beside it.
    #[test]
    fn a_protected_export_carries_its_recipe_and_its_sealed_bundle_and_nothing_in_the_clear() {
        let scratch = scratch();
        let record = attachment("a-1", "shot.png");
        sealed_beside(&scratch, &record, b"pixels");

        let report = write(
            &scratch.export,
            &bundle(vec![record]),
            &scratch.attachments,
            &library(),
            Some("export phrase"),
        )
        .unwrap();

        assert_eq!(
            entries(&scratch.export),
            ["attachments/a-1.png", "bundle.sealed", "recipe.json"]
        );
        let sealed = entry_bytes(&scratch.export, "bundle.sealed");
        assert!(!String::from_utf8_lossy(&sealed).contains(&note().title));
        assert_ne!(
            entry_bytes(&scratch.export, "attachments/a-1.png"),
            b"pixels"
        );
        assert!(report.protected);
    }

    #[test]
    fn an_export_reads_back_with_its_attachments() {
        let scratch = scratch();
        let record = attachment("a-1", "shot.png");
        sealed_beside(&scratch, &record, b"pixels");
        write(
            &scratch.export,
            &bundle(vec![record]),
            &scratch.attachments,
            &library(),
            None,
        )
        .unwrap();

        let mut read = read(&scratch.export, None).unwrap();

        assert_eq!(notes_of(&read), [note()]);
        assert_eq!(read.1.take("a-1.png"), Some(b"pixels".to_vec()));
        assert_eq!(read.1.take("a-2.png"), None);
        assert!(!is_protected(&scratch.export).unwrap());
    }

    /// Only looking inside can tell: the payload's own tag is the check.
    #[test]
    fn a_protected_export_asks_for_its_phrase_refuses_another_and_opens_with_its_own() {
        let scratch = scratch();
        let record = attachment("a-1", "shot.png");
        sealed_beside(&scratch, &record, b"pixels");
        write(
            &scratch.export,
            &bundle(vec![record]),
            &scratch.attachments,
            &library(),
            Some("export phrase"),
        )
        .unwrap();

        assert!(is_protected(&scratch.export).unwrap());
        assert!(matches!(
            read(&scratch.export, None),
            Err(StorageError::PassphraseRequired)
        ));
        assert!(matches!(
            read(&scratch.export, Some("another")),
            Err(StorageError::WrongPassphrase)
        ));
        let mut opened = read(&scratch.export, Some("export phrase")).unwrap();
        assert_eq!(notes_of(&opened), [note()]);
        assert_eq!(opened.1.take("a-1.png"), Some(b"pixels".to_vec()));
    }

    /// The export is the one copy that needs no passphrase: a damaged file must not cost it.
    #[test]
    fn an_attachment_missing_or_not_opened_by_the_library_s_key_is_left_out() {
        let scratch = scratch();
        let missing = attachment("a-1", "gone.png");
        let damaged = attachment("a-2", "damaged.png");
        std::fs::write(
            scratch.attachments.join(damaged.stored_name()),
            b"not sealed",
        )
        .unwrap();

        let report = write(
            &scratch.export,
            &bundle(vec![missing, damaged]),
            &scratch.attachments,
            &library(),
            None,
        )
        .unwrap();

        assert_eq!((report.attachments, report.attachments_unreadable), (0, 1));
        assert_eq!(entries(&scratch.export), ["bundle.json"]);
    }

    /// ⚠️ A rename across volumes is not atomic: the staging file shares its target's folder.
    #[test]
    fn the_staging_file_sits_next_to_its_target() {
        let target = std::env::temp_dir()
            .join("documents")
            .join("library.devnotes");

        let staged = staging_path(&target.to_string_lossy());

        assert_eq!(staged.parent(), target.parent());
        assert_ne!(staged.file_name(), target.file_name());
    }

    /// Staged beside the target, then renamed: the previous export is never truncated.
    #[test]
    fn an_export_replaces_the_previous_one_whole_and_leaves_no_staging_file() {
        let scratch = scratch();
        std::fs::write(&scratch.export, b"the previous export").unwrap();

        write(
            &scratch.export,
            &bundle(Vec::new()),
            &scratch.attachments,
            &library(),
            None,
        )
        .unwrap();

        assert_eq!(entries(&scratch.export), ["bundle.json"]);
        let folder = Path::new(&scratch.export).parent().unwrap();
        let mut beside: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        beside.sort();
        assert_eq!(beside, ["attachments", "notes.devnotes"]);
    }

    #[test]
    fn an_export_that_cannot_be_written_leaves_nothing_behind() {
        let scratch = scratch();
        let nowhere = Path::new(&scratch.export)
            .with_file_name("missing")
            .join("notes.devnotes");

        let refused = write(
            &nowhere.to_string_lossy(),
            &bundle(Vec::new()),
            &scratch.attachments,
            &library(),
            None,
        );

        assert!(matches!(refused, Err(StorageError::File(_))));
        assert!(!nowhere.parent().unwrap().exists());
    }

    /// Asked before an import starts: the recipe alone answers, whatever the bundle holds.
    #[test]
    fn whether_a_file_is_protected_is_answered_without_reading_its_bundle() {
        let scratch = scratch();
        zip_of(
            Path::new(&scratch.export),
            &[("bundle.json", b"not json at all")],
        );

        assert!(!is_protected(&scratch.export).unwrap());
        assert!(read(&scratch.export, None).is_err());
    }

    /// A target the rename cannot replace: the staging file it wrote goes too.
    #[test]
    fn an_export_that_cannot_replace_its_target_leaves_no_staging_file() {
        let scratch = scratch();
        std::fs::create_dir_all(&scratch.export).unwrap();
        std::fs::write(Path::new(&scratch.export).join("kept"), b"inside").unwrap();

        let refused = write(
            &scratch.export,
            &bundle(Vec::new()),
            &scratch.attachments,
            &library(),
            None,
        );

        assert!(matches!(refused, Err(StorageError::File(_))));
        let folder = Path::new(&scratch.export).parent().unwrap();
        let staged = std::fs::read_dir(folder)
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!staged);
        assert!(Path::new(&scratch.export).join("kept").is_file());
    }

    /// A plain JSON export from before the archive is still read: no attachments, no phrase.
    #[test]
    fn a_json_export_from_before_the_archive_is_read_without_attachments() {
        let scratch = scratch();
        std::fs::write(
            &scratch.export,
            serde_json::to_string(&bundle(Vec::new())).unwrap(),
        )
        .unwrap();

        let mut read = read(&scratch.export, None).unwrap();

        assert_eq!(notes_of(&read), [note()]);
        assert_eq!(read.1.take("a-1.png"), None);
        assert!(!is_protected(&scratch.export).unwrap());
    }

    #[test]
    fn a_file_that_is_no_export_is_refused_as_a_format() {
        let scratch = scratch();
        let path = Path::new(&scratch.export);
        let json = serde_json::to_vec(&bundle(Vec::new())).unwrap();
        let refused = || {
            matches!(
                read(&scratch.export, Some("phrase")),
                Err(StorageError::ImportFormat(_))
            )
        };

        zip_of(path, &[("other.txt", b"x")]);
        assert!(refused(), "an archive without a bundle");
        zip_of(path, &[("bundle.json", &[0xff, 0xfe])]);
        assert!(refused(), "an archived bundle that is not text");
        zip_of(path, &[("recipe.json", b"garbage"), ("bundle.json", &json)]);
        assert!(refused(), "an unreadable recipe");
        std::fs::write(path, b"PK\x03\x04 and nothing else").unwrap();
        assert!(refused(), "a broken archive");
        std::fs::write(path, [0xff, 0xfe]).unwrap();
        assert!(refused(), "a plain file that is not text");
    }

    /// A hundred times its compressed size, past a floor, is a decompression bomb.
    #[test]
    fn an_entry_that_expands_past_its_ceiling_is_refused() {
        let scratch = scratch();
        let bomb = vec![b' '; usize::try_from(MIN_CEILING).unwrap() + 1];
        zip_of(Path::new(&scratch.export), &[("bundle.json", &bomb)]);

        let refused = read(&scratch.export, None);

        assert!(
            matches!(refused, Err(StorageError::ImportFormat(said)) if said.contains("expands past"))
        );
    }

    /// A bundle written as plain JSON, past what an archive may expand to, is refused before it
    /// is read whole.
    #[test]
    fn a_plain_bundle_past_its_ceiling_is_refused() {
        let scratch = scratch();
        let file = File::create(&scratch.export).unwrap();
        file.set_len(PLAIN_CEILING + 1).unwrap();
        drop(file);

        let refused = read(&scratch.export, None);

        assert!(matches!(refused, Err(StorageError::ImportFormat(said)) if said.contains("past")));
    }

    /// More than an attachment may hold is reported missing, like bytes the archive lacks.
    #[test]
    fn an_attachment_entry_past_ten_megabytes_is_not_taken() {
        let scratch = scratch();
        let json = serde_json::to_vec(&bundle(Vec::new())).unwrap();
        let big = vec![0u8; usize::try_from(MAX_BYTES).unwrap() + 1];
        zip_of(
            Path::new(&scratch.export),
            &[("bundle.json", &json), ("attachments/a-1.bin", &big)],
        );

        let mut read = read(&scratch.export, None).unwrap();

        assert_eq!(read.1.take("a-1.bin"), None);
    }

    /// What it prints says whether a key is held, never the key.
    #[test]
    fn a_payload_prints_whether_it_is_protected_and_nothing_more() {
        let scratch = scratch();
        write(
            &scratch.export,
            &bundle(Vec::new()),
            &scratch.attachments,
            &library(),
            Some("export phrase"),
        )
        .unwrap();
        let protected = read(&scratch.export, Some("export phrase")).unwrap().1;

        assert_eq!(format!("{protected:?}"), "Payload::Archive(protected)");
        assert_eq!(format!("{:?}", Payload::Empty), "Payload::Empty");
    }
}
