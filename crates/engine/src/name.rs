//! What a space and a folder share about their names.

use crate::error::ValidationError;

/// Trimmed and never blank: [`is_taken`] folds case but not spaces, so "Perf" and " Perf "
/// would otherwise coexist, identical on screen.
pub(crate) fn readable(raw: &str, what: &str) -> Result<String, ValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ValidationError::new(
            "name",
            format!("a {what} must have a readable name"),
        ));
    }

    Ok(trimmed.to_string())
}

/// Whether `name` is already held, case aside, by anything but `except_id`, so a rename can
/// correct its own case. Decided here, not by a unique index: the names are sealed.
pub(crate) fn is_taken<'a>(
    held: impl IntoIterator<Item = (&'a str, &'a str)>,
    name: &str,
    except_id: Option<&str>,
) -> bool {
    let wanted = name.to_lowercase();

    held.into_iter()
        .any(|(id, existing)| Some(id) != except_id && existing.to_lowercase() == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_kept_trimmed() {
        assert_eq!(readable("  Perf \t", "space"), Ok("Perf".to_string()));
    }

    #[test]
    fn a_name_with_nothing_readable_is_refused_as_the_name_field() {
        for raw in ["", "   ", "\n\t"] {
            let refused = readable(raw, "folder").unwrap_err();

            assert_eq!(refused.field, "name", "{raw:?}");
        }
    }

    #[test]
    fn a_name_is_taken_by_another_whatever_its_case() {
        let held = [("a", "Work"), ("b", "Ãrchive")];

        assert!(is_taken(held, "WORK", None));
        assert!(is_taken(held, "ãrchive", None));
        assert!(!is_taken(held, "Home", None));
        assert!(!is_taken([], "Work", None));
    }

    /// So a rename can correct its own case.
    #[test]
    fn a_name_held_by_the_one_being_renamed_is_not_taken() {
        let held = [("a", "work"), ("b", "Home")];

        assert!(!is_taken(held, "Work", Some("a")));
        assert!(is_taken(held, "home", Some("a")));
    }
}
