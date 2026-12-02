//! No "All spaces" entry on the data side: it is a display mode, and creating one
//! would have notes filed into it.

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::name;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub id: String,
    /// Uniqueness is case-insensitive, decided by persistence.
    pub name: String,
    /// Hoisted to the head of the list, the way a pinned note is on the canvas.
    #[serde(default)]
    pub pinned: bool,
}

/// What deleting a space takes or moves: its notes, the trashed ones included, go to the refuge
/// and leave their folder; its folders go with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceContents {
    /// The live notes, which the confirmation names; the trashed ones move along silently.
    pub notes: u32,
    pub folders: u32,
}

#[derive(Debug, Clone)]
pub struct SpaceDraft {
    pub name: String,
}

impl SpaceDraft {
    pub fn validated_name(&self) -> Result<String, ValidationError> {
        name::readable(&self.name, "space")
    }
}

/// A space cannot be its own refuge: the `ON DELETE CASCADE` would sweep away the
/// notes right after the transfer, and persistence cannot tell — the space exists.
pub fn validate_move_target(id: &str, target_id: &str) -> Result<(), ValidationError> {
    if id == target_id {
        return Err(ValidationError::new(
            "targetSpaceId",
            "notes must be moved to another space",
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_space_s_name_is_read_trimmed_and_never_blank() {
        let named = |name: &str| SpaceDraft { name: name.into() }.validated_name();

        assert_eq!(named(" Work "), Ok("Work".to_string()));
        assert_eq!(named("  ").unwrap_err().field, "name");
    }

    #[test]
    fn a_space_cannot_be_its_own_refuge() {
        assert_eq!(
            validate_move_target("a", "a").unwrap_err().field,
            "targetSpaceId"
        );
        assert_eq!(validate_move_target("a", "b"), Ok(()));
    }

    /// An export written before spaces could be pinned stays readable.
    #[test]
    fn a_space_from_an_export_without_a_pin_reads_back_unpinned() {
        let space: Space = serde_json::from_str(r#"{"id":"s-1","name":"Work"}"#).unwrap();

        assert!(!space.pinned);
    }
}
