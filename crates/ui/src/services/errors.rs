//! What failed: each failure stands until it is dismissed, the same one once.

use engine::error::{AppError, ErrorCode};
use i18n::{Key, Message, keys};

use super::notices::Notices;

#[derive(Debug, Default)]
pub struct ErrorNotifier {
    notices: Notices,
}

impl ErrorNotifier {
    /// `fallback` says what was attempted; a cause the core named says it better. The detail is
    /// the log's, never the screen's: it is the core's English, a path perhaps.
    pub fn report(&mut self, fallback: Key, error: &AppError) {
        log::warn!("{}: {}", fallback.path(), error.for_log());
        self.notify(message_of(error).unwrap_or_else(|| Message::new(fallback)));
    }

    /// The same, the fallback carrying what was typed: « Folder “Runbooks” could not be
    /// created ».
    pub fn report_message(&mut self, fallback: Message, error: &AppError) {
        log::warn!("{}: {}", fallback.key.path(), error.for_log());
        self.notify(message_of(error).unwrap_or(fallback));
    }

    /// What is refused before the core is asked: nothing to log.
    pub fn notify(&mut self, message: Message) {
        self.notices.push_once(message);
    }

    /// The last one.
    pub fn notice(&self) -> Option<&Message> {
        self.shown().next().map(|(_, message)| message)
    }

    /// Those still shown, the latest first.
    pub fn shown(&self) -> impl Iterator<Item = (u64, &Message)> {
        self.notices.shown()
    }

    pub fn dismiss(&mut self, number: u64) {
        self.notices.dismiss(number);
    }
}

/// The sentence an error's code says, with its values; `None` when the action's own message
/// says it better.
pub fn message_of(error: &AppError) -> Option<Message> {
    let key = key_of(error)?;
    Some(
        error
            .params
            .iter()
            .fold(Message::new(key), |message, (name, value)| {
                message.with(name.as_str(), value.as_str())
            }),
    )
}

/// Exhaustive: a code added to the core does not compile until its sentence is decided.
fn key_of(error: &AppError) -> Option<Key> {
    use keys::errors as e;
    Some(match error.code {
        ErrorCode::NoteNotFound => e::NOTE_GONE,
        ErrorCode::SpaceNotFound => e::SPACE_GONE,
        ErrorCode::DuplicateSpaceName => e::SPACE_NAME_TAKEN,
        ErrorCode::FolderNotFound => e::FOLDER_GONE,
        ErrorCode::DuplicateFolderName => e::FOLDER_NAME_TAKEN,
        ErrorCode::AttachmentNotFound => e::ATTACHMENT_GONE,
        ErrorCode::HttpItemNotFound => e::HTTP_ITEM_GONE,
        ErrorCode::HttpEnvironmentNotFound => e::HTTP_ENVIRONMENT_GONE,
        ErrorCode::DuplicateEnvironmentName => e::ENVIRONMENT_NAME_TAKEN,
        ErrorCode::RevisionNotFound => e::REVISION_GONE,
        ErrorCode::LibraryNotFound => e::LIBRARY_GONE,
        ErrorCode::LibraryOpen => e::LIBRARY_OPEN,
        ErrorCode::LastLibrary => e::LAST_LIBRARY,
        ErrorCode::NothingToSetAside => e::NOTHING_TO_SET_ASIDE,
        ErrorCode::BackupNotFound => e::BACKUP_GONE,
        ErrorCode::BackupUnopenable => e::BACKUP_UNOPENABLE,
        ErrorCode::FileAccess => e::FILE_ACCESS,
        ErrorCode::FileTooLarge => e::FILE_TOO_LARGE,
        ErrorCode::ImportFormat => e::IMPORT_FORMAT,
        // A field of the code is no sentence: the action's own message says it better.
        ErrorCode::InvalidInput | ErrorCode::Storage => return None,
        ErrorCode::StorageUnavailable => e::STORAGE_UNAVAILABLE,
        ErrorCode::WrongPassphrase => e::WRONG_PASSPHRASE,
        ErrorCode::Locked => e::LOCKED,
        ErrorCode::PassphraseRequired => e::PASSPHRASE_REQUIRED,
        ErrorCode::LibraryDamaged => e::LIBRARY_DAMAGED,
        ErrorCode::HttpVariable => e::HTTP_VARIABLE,
        ErrorCode::HttpInvalidUrl => e::HTTP_INVALID_URL,
        ErrorCode::HttpUnresolved => e::HTTP_UNRESOLVED,
        ErrorCode::HttpRefused => e::HTTP_REFUSED,
        ErrorCode::HttpTls => e::HTTP_TLS,
        ErrorCode::HttpFileUnreadable => e::HTTP_FILE_UNREADABLE,
        ErrorCode::HttpFileTooLarge => e::HTTP_FILE_TOO_LARGE,
        ErrorCode::HttpCancelled => e::HTTP_CANCELLED,
        ErrorCode::HttpFell => e::HTTP_FELL,
        ErrorCode::HttpGraphqlVariables => e::HTTP_GRAPHQL_VARIABLES,
        ErrorCode::HttpWebsocketRefused => e::HTTP_WEBSOCKET_REFUSED,
        ErrorCode::HttpNetwork => e::HTTP_NETWORK,
        ErrorCode::HttpWebsocketScheme => e::HTTP_WEBSOCKET_SCHEME,
        ErrorCode::HttpScriptSkipped => e::HTTP_SCRIPT_SKIPPED,
        ErrorCode::HttpScriptMethod => e::HTTP_SCRIPT_METHOD,
        ErrorCode::HttpScriptProtected => e::HTTP_SCRIPT_PROTECTED,
        ErrorCode::HttpScriptFile => e::HTTP_SCRIPT_FILE,
        // A sentence per value of one parameter: whose delay ran out, which script failed how.
        ErrorCode::HttpTimeout => variant(error, "errors.httpTimeout", "source")?,
        ErrorCode::HttpTooManyRedirects => variant(error, "errors.httpTooManyRedirects", "source")?,
        ErrorCode::HttpHeaderName => variant(error, "errors.httpHeaderName", "source")?,
        ErrorCode::HttpHeaderValue => variant(error, "errors.httpHeaderValue", "source")?,
        ErrorCode::HttpScript => variant(error, "errors.httpScript", "failure")?,
        ErrorCode::HttpRunData => variant(error, "errors.httpRunData", "fault")?,
    })
}

/// `errors.httpTimeout.folder`: the sub-key the parameter names, `request` when it names none.
fn variant(error: &AppError, group: &str, parameter: &str) -> Option<Key> {
    let value = error
        .params
        .get(parameter)
        .map_or("request", String::as_str);
    Key::find(&format!("{group}.{value}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_error_the_core_named_is_its_sentence_with_its_values() {
        let mut errors = ErrorNotifier::default();
        let error = AppError::from(engine::error::StorageError::WrongPassphrase);

        errors.report(keys::errors::UNLOCK_FAILED, &error);

        assert_eq!(errors.notice().unwrap().key, keys::errors::WRONG_PASSPHRASE);
    }

    #[test]
    fn an_error_without_a_sentence_says_what_was_attempted() {
        let mut errors = ErrorNotifier::default();
        let error = AppError::from(engine::error::ValidationError::new("title", "too long"));

        errors.report(keys::errors::NOTE_SAVE_FAILED, &error);

        assert_eq!(errors.notice().unwrap().key, keys::errors::NOTE_SAVE_FAILED);
        errors.dismiss(1);
        assert!(errors.notice().is_none());
    }

    #[test]
    fn a_variant_is_chosen_by_its_parameter() {
        let mut error = AppError::from(engine::error::StorageError::WrongPassphrase);
        error.code = ErrorCode::HttpTimeout;
        error
            .params
            .insert("source".to_string(), "folder".to_string());
        error.params.insert("name".to_string(), "API".to_string());

        let message = message_of(&error).unwrap();

        assert_eq!(message.key.path(), "errors.httpTimeout.folder");
        assert!(message.text(i18n::Language::En).contains("API"));
        error.params.remove("source");
        assert_eq!(
            message_of(&error).unwrap().key.path(),
            "errors.httpTimeout.request"
        );
    }

    /// Every sub-key of a group is chosen by its value; a value the interface does not know leaves
    /// the action's own message.
    #[test]
    fn each_sentence_of_a_group_is_chosen_by_its_value() {
        let translations: serde_json::Value =
            serde_json::from_str(include_str!("../../../i18n/translations/en.json")).unwrap();
        for (code, group, parameter) in [
            (ErrorCode::HttpTimeout, "httpTimeout", "source"),
            (
                ErrorCode::HttpTooManyRedirects,
                "httpTooManyRedirects",
                "source",
            ),
            (ErrorCode::HttpHeaderName, "httpHeaderName", "source"),
            (ErrorCode::HttpHeaderValue, "httpHeaderValue", "source"),
            (ErrorCode::HttpScript, "httpScript", "failure"),
            (ErrorCode::HttpRunData, "httpRunData", "fault"),
        ] {
            let values = translations["errors"][group].as_object().unwrap();
            assert!(!values.is_empty(), "{group}");
            for value in values.keys() {
                let error = of(code, &[(parameter, value)]);
                let key = message_of(&error).unwrap().key;
                assert_eq!(key.path(), format!("errors.{group}.{value}"));
            }
            assert_eq!(
                message_of(&of(code, &[(parameter, "unknown")])),
                None,
                "{group}"
            );
        }
    }

    fn of(code: ErrorCode, params: &[(&str, &str)]) -> AppError {
        let mut error = AppError::from(engine::error::StorageError::WrongPassphrase);
        error.code = code;
        error.params = params
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        error
    }

    #[test]
    fn a_sentence_carries_the_values_of_its_error() {
        let error = of(
            ErrorCode::FileTooLarge,
            &[("name", "plan.pdf"), ("limitMb", "10")],
        );
        let message = message_of(&error).unwrap();

        assert_eq!(message.key, keys::errors::FILE_TOO_LARGE);
        assert_eq!(message.params.len(), 2);
        assert!(message.text(i18n::Language::En).contains("plan.pdf"));
    }

    #[test]
    fn a_fallback_that_carries_what_was_typed_gives_way_to_a_sentence_of_the_core() {
        let mut errors = ErrorNotifier::default();
        let typed = || Message::new(keys::errors::FOLDER_CREATE_FAILED).with("name", "Runbooks");

        errors.report_message(
            typed(),
            &AppError::from(engine::error::ValidationError::new("name", "too long")),
        );
        assert!(
            errors
                .notice()
                .unwrap()
                .text(i18n::Language::En)
                .contains("Runbooks")
        );
        errors.report_message(typed(), &of(ErrorCode::DuplicateFolderName, &[]));
        assert_eq!(
            errors.notice().unwrap().key,
            keys::errors::FOLDER_NAME_TAKEN
        );
    }

    #[test]
    fn the_same_failure_stands_once() {
        let mut errors = ErrorNotifier::default();
        for _ in 0..3 {
            errors.report(
                keys::errors::UNLOCK_FAILED,
                &of(ErrorCode::WrongPassphrase, &[]),
            );
        }

        assert_eq!(errors.shown().count(), 1);
    }

    /// Two codes are never said in the same words: the sentence is what tells them apart.
    #[test]
    fn each_code_has_its_own_sentence() {
        use engine::error::ErrorCode;

        let sentence = |code| {
            key_of(&AppError {
                code,
                params: std::collections::BTreeMap::default(),
                detail: String::new(),
            })
        };
        let said: Vec<Key> = [
            ErrorCode::SpaceNotFound,
            ErrorCode::FolderNotFound,
            ErrorCode::AttachmentNotFound,
            ErrorCode::HttpEnvironmentNotFound,
            ErrorCode::DuplicateEnvironmentName,
            ErrorCode::RevisionNotFound,
            ErrorCode::LibraryOpen,
            ErrorCode::LastLibrary,
            ErrorCode::NothingToSetAside,
            ErrorCode::BackupNotFound,
            ErrorCode::BackupUnopenable,
            ErrorCode::StorageUnavailable,
            ErrorCode::PassphraseRequired,
            ErrorCode::LibraryDamaged,
            ErrorCode::HttpVariable,
            ErrorCode::HttpInvalidUrl,
            ErrorCode::HttpTls,
            ErrorCode::HttpFileUnreadable,
            ErrorCode::HttpFileTooLarge,
            ErrorCode::HttpFell,
            ErrorCode::HttpGraphqlVariables,
            ErrorCode::HttpWebsocketRefused,
            ErrorCode::HttpScriptSkipped,
            ErrorCode::HttpScriptMethod,
            ErrorCode::HttpScriptProtected,
            ErrorCode::HttpScriptFile,
        ]
        .into_iter()
        .map(|code| sentence(code).unwrap_or_else(|| panic!("{code:?}")))
        .collect();
        let mut words: Vec<String> = said
            .iter()
            .map(|key| i18n::translate(i18n::Language::En, *key, &[]))
            .collect();
        let count = words.len();
        words.sort();
        words.dedup();

        assert_eq!(words.len(), count);
    }
}
