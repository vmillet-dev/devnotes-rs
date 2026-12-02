//! No user-facing text leaves this module: a `String` would put French in the English UI and
//! make callers parse prose. The front maps `code` onto a translation key.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("Invalid field \"{field}\": {detail}")]
pub struct ValidationError {
    /// The offending field, spelled the way the front names it.
    pub field: &'static str,
    pub detail: String,
}

impl ValidationError {
    pub fn new(field: &'static str, detail: impl Into<String>) -> Self {
        Self {
            field,
            detail: detail.into(),
        }
    }
}

/// Each variant becomes a code the front end translates; `Display` is only the technical
/// detail.
#[derive(Debug, Error)]
pub enum StorageError {
    /// Never a silent `Ok`: the front would believe the write went through.
    #[error("Note not found: {0}")]
    NoteNotFound(String),
    #[error("Space not found: {0}")]
    SpaceNotFound(String),
    #[error("A space named \"{0}\" already exists")]
    DuplicateSpaceName(String),
    #[error("Folder not found: {0}")]
    FolderNotFound(String),
    #[error("A folder named \"{0}\" already exists in this space")]
    DuplicateFolderName(String),
    #[error("Attachment not found: {0}")]
    AttachmentNotFound(String),
    #[error("HTTP collection, folder or request not found: {0}")]
    HttpItemNotFound(String),
    #[error("HTTP environment not found: {0}")]
    HttpEnvironmentNotFound(String),
    #[error("An environment named \"{0}\" already exists")]
    DuplicateEnvironmentName(String),
    /// A rule that needs the database to be checked: a folder moved into itself.
    #[error(transparent)]
    Invalid(#[from] ValidationError),
    #[error("Revision not found: {0}")]
    RevisionNotFound(String),
    #[error("Library not found: {0}")]
    LibraryNotFound(String),
    /// Refused on a library that is open: deleting it or setting it aside would move files
    /// out from under a live connection.
    #[error("The library is open")]
    LibraryOpen,
    #[error("The last library cannot be deleted")]
    LastLibrary,
    #[error("Nothing to set aside at {0}")]
    NothingToSetAside(String),
    #[error("Backup not found: {0}")]
    BackupNotFound(String),
    /// A copy whose key file did not travel with it: it opens for nobody.
    #[error("Backup {0} cannot be opened: its key file is missing")]
    BackupUnopenable(String),
    #[error("File error: {0}")]
    File(String),
    /// Past what an attachment may weigh: the person is told the file and the limit.
    #[error("\"{name}\" is larger than {limit_mb} MB")]
    TooLarge { name: String, limit_mb: u32 },
    #[error("Unreadable export file: {0}")]
    ImportFormat(String),
    #[error("Note \"{id}\" unreadable: field \"{field}\" is out of format")]
    CorruptRow { id: String, field: &'static str },
    #[error("Database carrying migration \"{0}\", unknown to this version of DevNotes")]
    SchemaTooRecent(String),
    #[error("Migration failed: {0}")]
    Migration(String),
    /// Its own variant because the answer is: this file will not get better by retrying.
    #[error("The library is damaged: {0}")]
    Damaged(String),
    /// Deriving a key, sealing a value, or opening one that will not open.
    #[error("Vault error: {0}")]
    Vault(String),
    /// Says only that: which of the passphrase and the file is wrong is not for a caller to
    /// narrow down.
    #[error("Wrong passphrase")]
    WrongPassphrase,
    /// A protected export offered without its phrase: not a failure, the interface asks.
    #[error("This file is protected by a passphrase")]
    PassphraseRequired,
    /// A command panicked while holding the connection.
    #[error("Storage unavailable: a previous operation failed")]
    Unavailable,
    /// A command reached the library before the passphrase: a caller that jumped the queue.
    #[error("The library is locked")]
    Locked,
    /// `#[from]`: required by `Connection::transaction`.
    #[error("Storage error: {0}")]
    Sqlite(#[from] diesel::result::Error),
}

/// Turns any failure into a [`StorageError::File`] named after what it was about.
pub trait FileContext<T> {
    fn context(self, what: impl std::fmt::Display) -> Result<T, StorageError>;
}

impl<T, E: std::fmt::Display> FileContext<T> for Result<T, E> {
    fn context(self, what: impl std::fmt::Display) -> Result<T, StorageError> {
        self.map_err(|error| StorageError::File(format!("{what}: {error}")))
    }
}

/// A new variant does not compile until the interface's exhaustive `match`
/// (`ui::services::errors`) and both locales have its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    NoteNotFound,
    SpaceNotFound,
    DuplicateSpaceName,
    FolderNotFound,
    DuplicateFolderName,
    AttachmentNotFound,
    HttpItemNotFound,
    HttpEnvironmentNotFound,
    DuplicateEnvironmentName,
    RevisionNotFound,
    LibraryNotFound,
    LibraryOpen,
    LastLibrary,
    NothingToSetAside,
    BackupNotFound,
    BackupUnopenable,
    FileAccess,
    /// `name` is the file refused, `limit` the most an attachment may weigh, in megabytes.
    FileTooLarge,
    ImportFormat,
    /// The `field` parameter names the offending field.
    InvalidInput,
    /// Poisoned mutex: a command panicked while holding the connection.
    StorageUnavailable,
    /// The unlock screen clears the field on this one rather than showing a banner.
    WrongPassphrase,
    /// A command ran before the library was unlocked.
    Locked,
    /// The import needs the phrase the export was protected with.
    PassphraseRequired,
    /// SQLite says the file is corrupt: the one code the interface answers with an action.
    LibraryDamaged,
    Storage,
    /// The `name` parameter names the `{{variable}}` with no value.
    HttpVariable,
    HttpInvalidUrl,
    HttpUnresolved,
    HttpRefused,
    HttpTls,
    HttpTimeout,
    HttpTooManyRedirects,
    /// The `path` parameter names the file a body or a part would have sent.
    HttpFileUnreadable,
    /// `path` is the file, `limit` what a send reads at most, in megabytes.
    HttpFileTooLarge,
    /// What « Annuler » answers: the front, which asked, says nothing.
    HttpCancelled,
    HttpFell,
    HttpGraphqlVariables,
    /// The `status` parameter is what the server answered instead of switching protocols.
    HttpWebsocketRefused,
    HttpNetwork,
    /// A socket's URL on another scheme; `twin` is the same on `ws(s)://`, when it has one.
    HttpWebsocketScheme,
    /// `header` is its name as written; `source` and `name` say who wrote it, as for a limit.
    HttpHeaderName,
    HttpHeaderValue,
    /// A script before the send stopped it: `failure` is how, `level`, `name` and `owner`
    /// whose script it was, `line` where, `message` what the script threw.
    HttpScript,
    HttpScriptSkipped,
    /// `method` is what the script wrote.
    HttpScriptMethod,
    /// The scripts made the request one that a protected `environment` asks about: `method`.
    HttpScriptProtected,
    /// A script asked to send the file at `path`, which the user has not said yes to.
    HttpScriptFile,
    /// A run's data file: `fault` is `unreadable` or `empty`.
    HttpRunData,
}

#[derive(Debug)]
pub struct AppError {
    pub code: ErrorCode,
    /// Values to interpolate into the translated message, e.g. `{ "name": "Personal" }`.
    pub params: BTreeMap<String, String>,
    pub detail: String,
}

impl AppError {
    pub(crate) fn new(code: ErrorCode, detail: String) -> Self {
        Self {
            code,
            params: BTreeMap::new(),
            detail,
        }
    }

    pub(crate) fn with(code: ErrorCode, detail: String, key: &str, value: &str) -> Self {
        Self::new(code, detail).and(key, value)
    }

    pub(crate) fn and(mut self, key: &str, value: &str) -> Self {
        self.params.insert(key.to_string(), value.to_string());
        self
    }

    /// What a log line says of this error: its code, and its detail only for the codes whose
    /// detail holds nothing typed or sealed — never a name, a file, a URL or a script's words.
    #[must_use]
    pub fn for_log(&self) -> String {
        use ErrorCode as C;
        let plain = matches!(
            self.code,
            C::NoteNotFound
                | C::SpaceNotFound
                | C::FolderNotFound
                | C::AttachmentNotFound
                | C::HttpItemNotFound
                | C::HttpEnvironmentNotFound
                | C::RevisionNotFound
                | C::LibraryNotFound
                | C::BackupNotFound
                | C::BackupUnopenable
                | C::LibraryOpen
                | C::LastLibrary
                | C::StorageUnavailable
                | C::WrongPassphrase
                | C::Locked
                | C::PassphraseRequired
                | C::LibraryDamaged
                | C::Storage
                | C::HttpTimeout
                | C::HttpTooManyRedirects
                | C::HttpCancelled
                | C::HttpFell
                | C::HttpWebsocketRefused
                | C::HttpScriptSkipped
                | C::HttpRunData
        );
        if plain {
            format!("{:?}: {}", self.code, self.detail)
        } else {
            format!("{:?}", self.code)
        }
    }

    pub fn storage_unavailable() -> Self {
        Self::new(
            ErrorCode::StorageUnavailable,
            "Storage unavailable: a previous operation failed".to_string(),
        )
    }
}

impl From<ValidationError> for AppError {
    fn from(error: ValidationError) -> Self {
        Self::with(
            ErrorCode::InvalidInput,
            error.to_string(),
            "field",
            error.field,
        )
    }
}

impl From<StorageError> for AppError {
    fn from(error: StorageError) -> Self {
        let detail = error.to_string();

        match error {
            StorageError::NoteNotFound(id) => {
                Self::with(ErrorCode::NoteNotFound, detail, "id", &id)
            }
            StorageError::SpaceNotFound(id) => {
                Self::with(ErrorCode::SpaceNotFound, detail, "id", &id)
            }
            StorageError::DuplicateSpaceName(name) => {
                Self::with(ErrorCode::DuplicateSpaceName, detail, "name", &name)
            }
            StorageError::FolderNotFound(id) => {
                Self::with(ErrorCode::FolderNotFound, detail, "id", &id)
            }
            StorageError::DuplicateFolderName(name) => {
                Self::with(ErrorCode::DuplicateFolderName, detail, "name", &name)
            }
            StorageError::AttachmentNotFound(id) => {
                Self::with(ErrorCode::AttachmentNotFound, detail, "id", &id)
            }
            StorageError::HttpItemNotFound(id) => {
                Self::with(ErrorCode::HttpItemNotFound, detail, "id", &id)
            }
            StorageError::HttpEnvironmentNotFound(id) => {
                Self::with(ErrorCode::HttpEnvironmentNotFound, detail, "id", &id)
            }
            StorageError::DuplicateEnvironmentName(name) => {
                Self::with(ErrorCode::DuplicateEnvironmentName, detail, "name", &name)
            }
            StorageError::Invalid(error) => error.into(),
            StorageError::RevisionNotFound(id) => {
                Self::with(ErrorCode::RevisionNotFound, detail, "id", &id)
            }
            StorageError::LibraryNotFound(id) => {
                Self::with(ErrorCode::LibraryNotFound, detail, "id", &id)
            }
            StorageError::LibraryOpen => Self::new(ErrorCode::LibraryOpen, detail),
            StorageError::LastLibrary => Self::new(ErrorCode::LastLibrary, detail),
            StorageError::NothingToSetAside(path) => {
                Self::with(ErrorCode::NothingToSetAside, detail, "path", &path)
            }
            StorageError::BackupNotFound(id) => {
                Self::with(ErrorCode::BackupNotFound, detail, "id", &id)
            }
            StorageError::BackupUnopenable(id) => {
                Self::with(ErrorCode::BackupUnopenable, detail, "id", &id)
            }
            StorageError::Unavailable => Self::new(ErrorCode::StorageUnavailable, detail),
            StorageError::WrongPassphrase => Self::new(ErrorCode::WrongPassphrase, detail),
            StorageError::PassphraseRequired => Self::new(ErrorCode::PassphraseRequired, detail),
            StorageError::Locked => Self::new(ErrorCode::Locked, detail),
            StorageError::Damaged(_) => Self::new(ErrorCode::LibraryDamaged, detail),
            StorageError::File(_) => Self::new(ErrorCode::FileAccess, detail),
            StorageError::TooLarge { name, limit_mb } => {
                Self::with(ErrorCode::FileTooLarge, detail, "name", &name)
                    .and("limit", &limit_mb.to_string())
            }
            StorageError::ImportFormat(_) => Self::new(ErrorCode::ImportFormat, detail),
            // Nothing here gives the front anything to do beyond reporting the failure.
            StorageError::SchemaTooRecent(_)
            | StorageError::Migration(_)
            | StorageError::Vault(_)
            | StorageError::CorruptRow { .. }
            | StorageError::Sqlite(_) => Self::new(ErrorCode::Storage, detail),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::runner::DataFault;
    use crate::http::send::SendError;

    fn text(text: &str) -> String {
        text.to_string()
    }

    /// Each failure of the storage, with the code it answers and the value its sentence states.
    fn storage_errors() -> Vec<(StorageError, ErrorCode, Option<&'static str>)> {
        use ErrorCode as C;
        use StorageError as E;
        vec![
            (E::NoteNotFound(text("x")), C::NoteNotFound, Some("id")),
            (E::SpaceNotFound(text("x")), C::SpaceNotFound, Some("id")),
            (
                E::DuplicateSpaceName(text("x")),
                C::DuplicateSpaceName,
                Some("name"),
            ),
            (E::FolderNotFound(text("x")), C::FolderNotFound, Some("id")),
            (
                E::DuplicateFolderName(text("x")),
                C::DuplicateFolderName,
                Some("name"),
            ),
            (
                E::AttachmentNotFound(text("x")),
                C::AttachmentNotFound,
                Some("id"),
            ),
            (
                E::HttpItemNotFound(text("x")),
                C::HttpItemNotFound,
                Some("id"),
            ),
            (
                E::HttpEnvironmentNotFound(text("x")),
                C::HttpEnvironmentNotFound,
                Some("id"),
            ),
            (
                E::DuplicateEnvironmentName(text("x")),
                C::DuplicateEnvironmentName,
                Some("name"),
            ),
            (
                E::RevisionNotFound(text("x")),
                C::RevisionNotFound,
                Some("id"),
            ),
            (
                E::LibraryNotFound(text("x")),
                C::LibraryNotFound,
                Some("id"),
            ),
            (E::LibraryOpen, C::LibraryOpen, None),
            (E::LastLibrary, C::LastLibrary, None),
            (
                E::NothingToSetAside(text("x")),
                C::NothingToSetAside,
                Some("path"),
            ),
            (E::BackupNotFound(text("x")), C::BackupNotFound, Some("id")),
            (
                E::BackupUnopenable(text("x")),
                C::BackupUnopenable,
                Some("id"),
            ),
            (E::File(text("x")), C::FileAccess, None),
            (E::ImportFormat(text("x")), C::ImportFormat, None),
            (E::Damaged(text("x")), C::LibraryDamaged, None),
            (E::WrongPassphrase, C::WrongPassphrase, None),
            (E::PassphraseRequired, C::PassphraseRequired, None),
            (E::Unavailable, C::StorageUnavailable, None),
            (E::Locked, C::Locked, None),
            // Nothing here gives the interface anything to do beyond reporting the failure.
            (
                E::CorruptRow {
                    id: text("x"),
                    field: "tags",
                },
                C::Storage,
                None,
            ),
            (E::SchemaTooRecent(text("x")), C::Storage, None),
            (E::Migration(text("x")), C::Storage, None),
            (E::Vault(text("x")), C::Storage, None),
            (E::Sqlite(diesel::result::Error::NotFound), C::Storage, None),
        ]
    }

    #[test]
    fn a_failure_of_the_storage_answers_its_code_and_what_its_sentence_states() {
        for (error, code, named) in storage_errors() {
            let answered = AppError::from(error);

            assert_eq!(answered.code, code);
            let stated: Vec<_> = answered
                .params
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            let expected: Vec<_> = named.iter().map(|key| (*key, "x")).collect();
            assert_eq!(stated, expected, "{code:?}");
            assert!(!answered.detail.is_empty());
        }
    }

    #[test]
    fn a_file_too_large_says_its_name_and_the_limit() {
        let answered = AppError::from(StorageError::TooLarge {
            name: text("film.mp4"),
            limit_mb: 25,
        });

        assert_eq!(answered.code, ErrorCode::FileTooLarge);
        assert_eq!(
            (
                answered.params["name"].as_str(),
                answered.params["limit"].as_str()
            ),
            ("film.mp4", "25")
        );
    }

    #[test]
    fn an_input_refused_names_its_field_wherever_it_was_refused() {
        let refused = || ValidationError::new("folderId", "a folder cannot move into itself");

        for answered in [
            AppError::from(refused()),
            AppError::from(StorageError::from(refused())),
        ] {
            assert_eq!(
                (answered.code, answered.params["field"].as_str()),
                (ErrorCode::InvalidInput, "folderId")
            );
        }
    }

    /// It aborts startup: `storage` is the honest code, and its version is in the detail.
    #[test]
    fn a_schema_too_recent_says_the_migration_it_does_not_know() {
        let answered = AppError::from(StorageError::SchemaTooRecent(text("2099-01-01-000000")));

        assert_eq!(answered.code, ErrorCode::Storage);
        assert!(answered.detail.contains("2099-01-01-000000"));
    }

    #[test]
    fn a_storage_unavailable_is_the_same_wherever_it_is_said() {
        assert_eq!(
            AppError::storage_unavailable().code,
            AppError::from(StorageError::Unavailable).code
        );
        assert!(AppError::storage_unavailable().params.is_empty());
    }

    /// ⚠️ Never a name, a file, a URL or a script's words: a log is read by others.
    #[test]
    fn a_log_never_says_what_was_typed() {
        let typed = || text("s3cret-typed");
        let errors = [
            AppError::from(StorageError::DuplicateSpaceName(typed())),
            StorageError::DuplicateFolderName(typed()).into(),
            StorageError::DuplicateEnvironmentName(typed()).into(),
            StorageError::NothingToSetAside(typed()).into(),
            StorageError::File(typed()).into(),
            StorageError::TooLarge {
                name: typed(),
                limit_mb: 1,
            }
            .into(),
            StorageError::ImportFormat(typed()).into(),
            ValidationError::new("title", typed()).into(),
            SendError::Variable(typed()).into(),
            SendError::InvalidUrl(typed()).into(),
            SendError::Unresolved(typed()).into(),
            SendError::Refused(typed()).into(),
            SendError::Tls(typed()).into(),
            SendError::FileUnreadable(typed()).into(),
            SendError::FileTooLarge(typed()).into(),
            SendError::GraphqlVariables(typed()).into(),
            SendError::Network(typed()).into(),
            SendError::SocketScheme {
                twin: Some(typed()),
            }
            .into(),
        ];
        for error in errors {
            let line = error.for_log();
            assert!(!line.contains("s3cret"), "{line}");
            assert_eq!(line, format!("{:?}", error.code));
        }
    }

    /// An identifier, an instant, a count: nothing anyone typed.
    #[test]
    fn a_log_says_the_detail_of_a_failure_that_holds_nothing_typed() {
        let errors = [
            AppError::from(StorageError::NoteNotFound(text("n-1"))),
            StorageError::BackupNotFound(text("2026-07-25_09-05-07")).into(),
            StorageError::Locked.into(),
            StorageError::Damaged(text("page 3")).into(),
            StorageError::CorruptRow {
                id: text("n-1"),
                field: "tags",
            }
            .into(),
            SendError::Handshake(403).into(),
            SendError::Fell.into(),
            DataFault::Empty.into(),
        ];
        for error in errors {
            assert_eq!(
                error.for_log(),
                format!("{:?}: {}", error.code, error.detail)
            );
        }
    }
}
