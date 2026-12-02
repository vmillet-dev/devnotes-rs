//! The sets of variables a request resolves its `{{variables}}` from: the globals, shared by
//! every collection, and the environments — Local, Staging, Production — one of which is
//! active. The library's, beside the collections, each set sealed whole.

pub mod store;

use serde::{Deserialize, Serialize};

use crate::closed_enum::closed_enum;
use crate::error::ValidationError;
use crate::folders::model::FolderColour;
use crate::http::model::{HttpMethod, RequestKind};

closed_enum! {
    /// A number is checked to be one; a secret is masked wherever it shows.
    pub enum VariableKind {
        #[default]
        Text = "text",
        Number = "number",
        Secret = "secret",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Variable {
    pub enabled: bool,
    pub name: String,
    pub value: String,
    pub kind: VariableKind,
    /// The request whose last send wrote it — by an extraction or a script —: « remplie par Login ».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filled_by: Option<FilledBy>,
}

/// A request that writes a variable at each send; no id for a draft never saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FilledBy {
    pub request_id: Option<String>,
    pub name: String,
}

impl Default for Variable {
    fn default() -> Self {
        Self {
            enabled: true,
            name: String::new(),
            value: String::new(),
            kind: VariableKind::Text,
            filled_by: None,
        }
    }
}

/// What a set's table marks on a row: it is kept as typed, and left out when resolving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariableFault {
    /// Not a name a `{{…}}` can hold.
    Name,
    /// A number that does not read as one.
    Number,
    /// A name already set above it in the same table: the first one is the one used.
    Duplicate,
}

/// The sealed half of an environment: everything but its id and its rank.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EnvironmentDocument {
    pub name: String,
    pub colour: FolderColour,
    pub protected: bool,
    pub variables: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub id: String,
    pub name: String,
    /// One of the folders' five: a mark to tell Production from Staging at a glance.
    pub colour: FolderColour,
    /// Asks before sending anything that could change something.
    pub protected: bool,
    pub variables: Vec<Variable>,
    pub position: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HttpEnvironments {
    pub globals: Vec<Variable>,
    pub environments: Vec<Environment>,
}

/// How many variables a set names, and how many of them are secrets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VariableCounts {
    pub count: u32,
    pub secrets: u32,
}

#[must_use]
pub fn variable_counts(variables: &[Variable]) -> VariableCounts {
    let mut counts = VariableCounts::default();
    for variable in variables.iter().filter(|it| !it.name.trim().is_empty()) {
        counts.count += 1;
        counts.secrets += u32::from(variable.kind == VariableKind::Secret);
    }
    counts
}

/// A protected environment lets through, unasked, what reads without changing anything; a socket
/// asks before it opens, whatever it then says.
#[must_use]
pub fn asks_before_sending(kind: RequestKind, method: HttpMethod) -> bool {
    kind == RequestKind::Websocket || !method.changes_nothing()
}

/// A field left out is untouched.
#[derive(Debug, Clone, Default)]
pub struct EnvironmentPatch {
    pub name: Option<String>,
    pub colour: Option<FolderColour>,
    pub protected: Option<bool>,
    pub variables: Option<Vec<Variable>>,
}

impl EnvironmentDocument {
    #[must_use]
    pub fn patched(mut self, patch: &EnvironmentPatch, name: Option<&str>) -> Self {
        if let Some(name) = name {
            self.name = name.to_string();
        }
        if let Some(colour) = patch.colour {
            self.colour = colour;
        }
        if let Some(protected) = patch.protected {
            self.protected = protected;
        }
        if let Some(variables) = &patch.variables {
            self.variables.clone_from(variables);
        }
        self
    }
}

pub fn validated_name(raw: &str) -> Result<String, ValidationError> {
    crate::name::readable(raw, "environment")
}

/// The letters a `{{name}}` holds, the same as a snippet's field: what the URL lights up.
#[must_use]
pub fn is_variable_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn reads_as_number(value: &str) -> bool {
    let value = value.trim();
    value.is_empty() || value.parse::<f64>().is_ok_and(f64::is_finite)
}

/// Each row's fault, by its rank. A row switched off, or still without a name, is not judged.
#[must_use]
pub fn variable_faults(variables: &[Variable]) -> Vec<Option<VariableFault>> {
    let mut seen: Vec<&str> = Vec::new();
    variables
        .iter()
        .map(|variable| {
            let name = variable.name.trim();
            if !variable.enabled || name.is_empty() {
                return None;
            }
            if !is_variable_name(name) {
                return Some(VariableFault::Name);
            }
            if seen.contains(&name) {
                return Some(VariableFault::Duplicate);
            }
            seen.push(name);
            (variable.kind == VariableKind::Number && !reads_as_number(&variable.value))
                .then_some(VariableFault::Number)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(name: &str, value: &str) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            ..Variable::default()
        }
    }

    fn number(name: &str, value: &str) -> Variable {
        Variable {
            kind: VariableKind::Number,
            ..variable(name, value)
        }
    }

    fn secret(name: &str) -> Variable {
        Variable {
            kind: VariableKind::Secret,
            ..variable(name, "s")
        }
    }

    /// What a `{{…}}` can hold: letters, digits, `_` and `-`, as a snippet's field.
    #[test]
    fn a_variable_name_holds_letters_digits_underscores_and_dashes() {
        for (name, valid) in [
            ("base_url", true),
            ("api-v2", true),
            ("ID9", true),
            ("", false),
            ("a.b", false),
            ("a b", false),
            ("clé", false),
            ("$guid", false),
        ] {
            assert_eq!(is_variable_name(name), valid, "{name:?}");
        }
    }

    /// Kept as typed and marked: a name no `{{…}}` can hold, a number that does not read as
    /// one, a name already set above it — the first one being used. A row switched off or
    /// still without a name is not judged.
    #[test]
    fn a_row_is_marked_by_what_keeps_it_from_resolving() {
        let rows = [
            variable("host", "x"),
            variable("bad name", "x"),
            number("count", "12.5"),
            number("empty", ""),
            number("many", "many"),
            number("endless", "inf"),
            variable(" host ", "again"),
            Variable {
                enabled: false,
                ..variable("bad name", "x")
            },
            variable("  ", "unnamed"),
        ];

        let faults = variable_faults(&rows);

        assert_eq!(
            faults,
            [
                None,
                Some(VariableFault::Name),
                None,
                None,
                Some(VariableFault::Number),
                Some(VariableFault::Number),
                Some(VariableFault::Duplicate),
                None,
                None,
            ]
        );
    }

    #[test]
    fn a_set_counts_its_named_variables_and_its_secrets() {
        let counts = variable_counts(&[
            variable("a", "1"),
            secret("b"),
            secret(" "),
            variable("", "x"),
        ]);

        assert_eq!(
            counts,
            VariableCounts {
                count: 2,
                secrets: 1
            }
        );
    }

    /// What reads without changing anything goes unasked; a socket asks before it opens,
    /// whatever it then says.
    #[test]
    fn a_protected_environment_asks_before_anything_that_could_change_something() {
        for method in HttpMethod::ALL {
            assert_eq!(
                asks_before_sending(RequestKind::Http, method),
                !method.changes_nothing(),
                "{method:?}"
            );
            assert_eq!(
                asks_before_sending(RequestKind::Graphql, method),
                !method.changes_nothing(),
                "{method:?}"
            );
            assert!(
                asks_before_sending(RequestKind::Websocket, method),
                "{method:?}"
            );
        }
    }

    /// A field left out is untouched; the name comes validated, apart from the patch.
    #[test]
    fn a_patch_changes_only_the_fields_it_sets() {
        let document = EnvironmentDocument {
            name: "Staging".to_string(),
            colour: FolderColour::Amber,
            protected: false,
            variables: vec![variable("host", "staging")],
        };
        let patch = EnvironmentPatch {
            protected: Some(true),
            ..EnvironmentPatch::default()
        };
        let full = EnvironmentPatch {
            name: Some("ignored".to_string()),
            colour: Some(FolderColour::Red),
            protected: Some(true),
            variables: Some(vec![variable("host", "prod")]),
        };

        let protected = document.clone().patched(&patch, None);
        let renamed = document.clone().patched(&full, Some("Production"));

        assert_eq!(
            protected,
            EnvironmentDocument {
                protected: true,
                ..document
            }
        );
        assert_eq!(
            renamed,
            EnvironmentDocument {
                name: "Production".to_string(),
                colour: FolderColour::Red,
                protected: true,
                variables: vec![variable("host", "prod")],
            }
        );
    }

    #[test]
    fn an_environment_is_named_readably() {
        assert_eq!(validated_name(" Prod ").unwrap(), "Prod");
        assert!(validated_name("").is_err());
    }

    /// Every field defaults: a set written by an older version still opens, and a row without
    /// its switch is on.
    #[test]
    fn a_document_written_before_a_field_existed_still_opens() {
        let document: EnvironmentDocument = serde_json::from_str(r#"{"name":"Local"}"#).unwrap();
        assert_eq!(document.name, "Local");
        assert!(!document.protected);
        assert_eq!(document.colour, FolderColour::default());
        let row: Variable = serde_json::from_str(r#"{"name":"a"}"#).unwrap();
        assert!(row.enabled);
        assert_eq!(row.kind, VariableKind::Text);
    }

    /// Stored as written: a kind reads back from its spelling.
    #[test]
    fn every_variable_kind_reads_back_from_its_spelling() {
        for kind in VariableKind::ALL {
            assert_eq!(kind.as_str().parse::<VariableKind>(), Ok(kind));
        }
    }
}
