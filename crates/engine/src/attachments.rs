//! A note's files, sealed beside the library: written before their record, read back by id.

pub mod files;
pub mod model;
pub mod sealed;
pub mod store;

use crate::Engine;
use crate::db::{Db, lock};
use crate::error::{AppError, StorageError};
use crate::index::Changed;
use crate::sensitive::Sensitive;
use files::{
    directory, read_outside_lock, read_within_limit, remove_files, store_new, write_plain,
    write_plaintext_copy,
};
use model::Attachment;

/// ⚠️ `path` is not checked, and cannot be: it is the native picker's answer. The source is read
/// off the db queue — up to 10 MiB, perhaps on a network share — and only what is stored waits
/// in it.
pub async fn attach_file(
    engine: std::sync::Arc<Engine>,
    note_id: String,
    path: String,
) -> Result<Attachment, AppError> {
    let read = crate::tools::off_thread(move || -> Result<_, AppError> {
        let file_name = model::display_name(&path)?;
        let bytes = read_within_limit(&path)?;
        model::validate_size(bytes.len() as u64, &file_name)?;
        Ok((file_name, bytes))
    })
    .await?;
    let (file_name, bytes) = read?;
    let attachment = crate::db::run(engine, move |engine| {
        engine.write(|db| {
            let answer = store_new(note_id, file_name, &bytes, db)?;
            let changed = Changed { attachments: true, ..Changed::default() };
            Ok((answer, changed))
        })
    })
    .await?;
    let name = Sensitive(&attachment.file_name);
    log::info!("file {} {name} attached to {}", attachment.id, attachment.note_id);
    Ok(attachment)
}

pub fn list_attachments(engine: &Engine, note_id: &str) -> Result<Vec<Attachment>, AppError> {
    let db = &engine.db;
    let mut connection = lock(db)?;

    Ok(store::list(&mut connection, note_id)?)
}

/// The file's type and its bytes.
pub fn read_attachment(engine: &Engine, id: &str) -> Result<(String, Vec<u8>), AppError> {
    let (attachment, bytes) = read_outside_lock(&engine.db, id)?;

    Ok((attachment.mime_type, bytes))
}

/// The decrypted copy of an attachment, for the desktop to open: the shell opens the path it
/// answers.
///
/// ⚠️ The one place a decrypted copy reaches the disk: the program the desktop picks reads a
/// path. It goes under the profile's `open/` ([`sealed::plaintext_directory`]) and is swept
/// on exit and at the next launch, since that program may still hold it on close.
pub fn decrypted_copy(engine: &Engine, id: &str) -> Result<std::path::PathBuf, AppError> {
    let (attachment, bytes) = read_outside_lock(&engine.db, id)?;
    let directory = sealed::plaintext_directory(&engine.paths);

    Ok(write_plaintext_copy(&directory, &attachment, &bytes)?)
}

/// The decrypted copies of every library: at the launch, before any is unlocked, and at the exit.
pub fn sweep_copies(engine: &Engine) -> Result<(), AppError> {
    sealed::sweep_plaintext(&engine.paths);
    Ok(())
}

/// The path comes from a native picker; the write stays here.
pub fn save_attachment(engine: &Engine, id: &str, path: &str) -> Result<(), AppError> {
    let db = &engine.db;
    let (_, bytes) = read_outside_lock(db, id)?;

    write_plain(path, &bytes)?;
    log::info!("attachment {id} saved to {}", Sensitive(path));
    Ok(())
}

/// An image the interface read, as raw RGBA, stored as a PNG.
pub fn attach_image(
    engine: &Engine,
    note_id: String,
    file_name: &str,
    (width, height): (u32, u32),
    rgba: &[u8],
) -> Result<Attachment, AppError> {
    let attachment = engine.write(|db| {
        let png = model::encode_png(width, height, rgba)?;
        model::validate_size(png.len() as u64, &model::png_name(file_name))?;
        let answer = store_new(note_id, model::png_name(file_name), &png, db)?;
        let changed = Changed { attachments: true, ..Changed::default() };
        Ok((answer, changed))
    })?;
    let name = Sensitive(&attachment.file_name);
    log::info!("image {} {name} attached to {}", attachment.id, attachment.note_id);
    Ok(attachment)
}

pub fn delete_attachment(engine: &Engine, id: &str) -> Result<(), AppError> {
    engine.write(|db| {
        delete(db, id)?;
        let changed = Changed { attachments: true, ..Changed::default() };
        Ok(((), changed))
    })?;
    log::info!("attachment {id} deleted");
    Ok(())
}

/// The record, then the file, which is removed outside the lock.
fn delete(db: &Db, id: &str) -> Result<(), StorageError> {
    let mut connection = lock(db)?;
    let directory = directory(&connection);
    let stored_name = store::find(&mut connection, id)?
        .ok_or_else(|| StorageError::AttachmentNotFound(id.to_string()))?
        .stored_name();
    store::delete(connection.db(), id)?;
    drop(connection);

    remove_files(&directory, &[stored_name]);

    Ok(())
}
