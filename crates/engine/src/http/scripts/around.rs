//! The scripts of one send: which run and in which order, the variables they read, and what
//! their writes do to the levels the request resolves from and to the tables that hold them.

use super::model::{
    LayerScope, Script, ScriptKind, ScriptLayer, ScriptLevel, TestResult, VariableWrite, WriteScope,
};
use crate::http::environments::{FilledBy, Variable, VariableKind, variable_faults};
use crate::http::model::{HttpItemKind, RequestScripts};
use crate::http::settings::Inherited;
use crate::http::variables::{self, VariableLayer, VariableScope};

/// What one send runs: before it leaves the collection's script, each folder's, then the
/// request's; once it is answered, the other way round. A blank script is not run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Around {
    pub before: Vec<Script>,
    pub after: Vec<Script>,
    /// Run after `after`, in its order.
    pub tests: Vec<Script>,
}

struct Holder<'a> {
    level: ScriptLevel,
    owner: Option<&'a str>,
    name: &'a str,
    scripts: &'a RequestScripts,
}

impl Holder<'_> {
    fn script(&self, kind: ScriptKind) -> Option<Script> {
        let source = match kind {
            ScriptKind::Before => &self.scripts.before,
            ScriptKind::After => &self.scripts.after,
            ScriptKind::Tests => &self.scripts.tests,
        };
        (!source.trim().is_empty()).then(|| Script {
            id: format!("{}:{}:{kind}", self.level, self.owner.unwrap_or("request")),
            level: self.level,
            kind,
            name: self.name.to_string(),
            owner: self.owner.map(str::to_string),
            source: source.clone(),
        })
    }
}

impl Around {
    #[must_use]
    pub fn of(own: &RequestScripts, request: &str, inherited: &Inherited) -> Self {
        let mut levels: Vec<Holder<'_>> = inherited
            .scripts
            .iter()
            .map(|above| Holder {
                level: match above.from.kind {
                    HttpItemKind::Collection => ScriptLevel::Collection,
                    HttpItemKind::Folder | HttpItemKind::Request => ScriptLevel::Folder,
                },
                owner: Some(above.from.id.as_str()),
                name: above.from.name.as_str(),
                scripts: &above.scripts,
            })
            .collect();
        levels.push(Holder {
            level: ScriptLevel::Request,
            owner: None,
            name: request,
            scripts: own,
        });
        Self {
            before: levels
                .iter()
                .filter_map(|level| level.script(ScriptKind::Before))
                .collect(),
            after: levels
                .iter()
                .rev()
                .filter_map(|level| level.script(ScriptKind::After))
                .collect(),
            tests: levels
                .iter()
                .rev()
                .filter_map(|level| level.script(ScriptKind::Tests))
                .collect(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_empty() && self.tests.is_empty()
    }

    /// What runs once the answer came: the scripts after it, then the tests.
    #[must_use]
    pub fn answered(&self) -> Vec<Script> {
        self.after.iter().chain(&self.tests).cloned().collect()
    }
}

/// The levels a script reads, as the send resolves them: a row switched off or one its table
/// marks is left out, the first of a name wins.
#[must_use]
pub fn layers_of(layers: &[VariableLayer]) -> Vec<ScriptLayer> {
    layers
        .iter()
        .filter_map(|layer| {
            let scope = match layer.scope {
                VariableScope::Request => LayerScope::Request,
                VariableScope::Folder => LayerScope::Folder,
                VariableScope::Collection => LayerScope::Collection,
                VariableScope::Environment => LayerScope::Environment,
                VariableScope::Globals => LayerScope::Globals,
                VariableScope::Dynamic => return None,
            };
            let mut values = std::collections::BTreeMap::new();
            for (variable, fault) in layer
                .variables
                .iter()
                .zip(variable_faults(&layer.variables))
            {
                let name = variable.name.trim();
                if variable.enabled && !name.is_empty() && fault.is_none() {
                    values
                        .entry(name.to_string())
                        .or_insert_with(|| variable.value.clone());
                }
            }
            Some(ScriptLayer {
                scope,
                from: layer.from.clone(),
                values,
            })
        })
        .collect()
}

/// A table after the writes made to it, in their order: a set changes the value of the row of
/// that name — a secret stays one, and `env.secret` makes one — or adds a row; an unset removes
/// the rows of that name. A row set says `by` wrote it.
#[must_use]
pub fn written<'a>(
    table: &[Variable],
    writes: impl IntoIterator<Item = &'a VariableWrite>,
    by: Option<&FilledBy>,
) -> Vec<Variable> {
    let mut table = table.to_vec();
    for write in writes {
        let name = write.name.trim();
        let Some(value) = &write.value else {
            table.retain(|variable| variable.name.trim() != name);
            continue;
        };
        match table
            .iter_mut()
            .find(|variable| variable.name.trim() == name)
        {
            Some(variable) => {
                variable.value.clone_from(value);
                if write.secret {
                    variable.kind = VariableKind::Secret;
                }
                if by.is_some() {
                    variable.filled_by = by.cloned();
                }
            }
            None => table.push(Variable {
                enabled: true,
                name: name.to_string(),
                value: value.clone(),
                kind: if write.secret {
                    VariableKind::Secret
                } else {
                    VariableKind::Text
                },
                filled_by: by.cloned(),
            }),
        }
    }
    table
}

/// The writes a phase made to one table.
pub fn writes_to(
    writes: &[VariableWrite],
    scope: WriteScope,
) -> impl Iterator<Item = &VariableWrite> {
    writes.iter().filter(move |write| write.scope == scope)
}

/// The levels in memory as the phase left them: the send that follows resolves from them.
pub fn apply(layers: &mut [VariableLayer], writes: &[VariableWrite]) {
    for (scope, level) in [
        (WriteScope::Environment, VariableScope::Environment),
        (WriteScope::Globals, VariableScope::Globals),
        (WriteScope::Collection, VariableScope::Collection),
    ] {
        if let Some(layer) = layers.iter_mut().find(|layer| layer.scope == level) {
            layer.variables = written(&layer.variables, writes_to(writes, scope), None);
        }
    }
}

/// `pm.variables` as the phase before left them: nearer than the request's own rows.
#[must_use]
pub fn locals_layer(locals: &std::collections::BTreeMap<String, String>) -> VariableLayer {
    VariableLayer {
        scope: VariableScope::Request,
        from: String::new(),
        variables: locals
            .iter()
            .map(|(name, value)| Variable {
                enabled: true,
                name: name.clone(),
                value: value.clone(),
                kind: VariableKind::Text,
                filled_by: None,
            })
            .collect(),
    }
}

/// The tests as shown: placed in their scripts, each secret in force written as its `{{name}}`.
#[must_use]
pub fn shown_tests(
    tests: Vec<TestResult>,
    scripts: &[Script],
    secrets: &[(String, String)],
) -> Vec<TestResult> {
    let hide = |text: Option<String>| text.map(|text| variables::hide(&text, secrets));
    tests
        .into_iter()
        .map(|test| {
            let test = test.placed(scripts);
            TestResult {
                name: variables::hide(&test.name, secrets),
                message: hide(test.message),
                expected: hide(test.expected),
                actual: hide(test.actual),
                code: hide(test.code),
                ..test
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::model::ContainerSettings;
    use crate::http::settings::{self, HttpOrigin};

    fn scripts(before: &str, after: &str, tests: &str) -> RequestScripts {
        RequestScripts {
            before: before.to_string(),
            after: after.to_string(),
            tests: tests.to_string(),
        }
    }

    fn above(
        kind: HttpItemKind,
        id: &str,
        name: &str,
        held: RequestScripts,
    ) -> (HttpOrigin, ContainerSettings) {
        let origin = HttpOrigin {
            kind,
            id: id.to_string(),
            name: name.to_string(),
        };
        (
            origin,
            ContainerSettings {
                scripts: held,
                ..ContainerSettings::default()
            },
        )
    }

    /// The collection `API` over the folder `Invoices`, each with its scripts, and the request's.
    fn around(collection: RequestScripts, folder: RequestScripts, own: &RequestScripts) -> Around {
        let inherited = settings::inherit(&[
            above(HttpItemKind::Collection, "c1", "API", collection),
            above(HttpItemKind::Folder, "f1", "Invoices", folder),
        ]);
        Around::of(own, "Pay", &inherited)
    }

    fn ids(list: &[Script]) -> Vec<&str> {
        list.iter().map(|script| script.id.as_str()).collect()
    }

    #[test]
    fn the_scripts_before_run_from_the_collection_down() {
        let all = || scripts("a()", "", "");

        let around = around(all(), all(), &all());

        assert_eq!(
            ids(&around.before),
            [
                "collection:c1:before",
                "folder:f1:before",
                "request:request:before"
            ]
        );
    }

    #[test]
    fn the_scripts_after_run_back_up_then_every_test_back_up() {
        let all = || scripts("", "a()", "t()");

        let around = around(all(), all(), &all());

        assert_eq!(
            ids(&around.answered()),
            [
                "request:request:after",
                "folder:f1:after",
                "collection:c1:after",
                "request:request:tests",
                "folder:f1:tests",
                "collection:c1:tests",
            ]
        );
    }

    #[test]
    fn a_blank_script_is_not_run() {
        let around = around(
            scripts(" \n", "", ""),
            scripts("a()", "\t", ""),
            &scripts("", "b()", "  "),
        );

        assert_eq!(ids(&around.before), ["folder:f1:before"]);
        assert_eq!(ids(&around.answered()), ["request:request:after"]);
        assert!(Around::of(&scripts(" ", "", ""), "Pay", &settings::inherit(&[])).is_empty());
    }

    #[test]
    fn a_request_with_a_script_of_any_kind_is_not_without_one() {
        for own in [
            scripts("a()", "", ""),
            scripts("", "a()", ""),
            scripts("", "", "a()"),
        ] {
            assert!(
                !Around::of(&own, "Pay", &settings::inherit(&[])).is_empty(),
                "{own:?}"
            );
        }
    }

    #[test]
    fn a_script_says_who_holds_it() {
        let around = around(
            scripts("c()", "", ""),
            scripts("f()", "", ""),
            &scripts("r()", "", ""),
        );

        let held: Vec<_> = around
            .before
            .iter()
            .map(|script| {
                (
                    script.level,
                    script.name.as_str(),
                    script.owner.as_deref(),
                    script.source.as_str(),
                )
            })
            .collect();
        assert_eq!(
            held,
            [
                (ScriptLevel::Collection, "API", Some("c1"), "c()"),
                (ScriptLevel::Folder, "Invoices", Some("f1"), "f()"),
                (ScriptLevel::Request, "Pay", None, "r()"),
            ]
        );
        assert!(
            around
                .before
                .iter()
                .all(|script| script.kind == ScriptKind::Before)
        );
    }

    fn variable(name: &str, value: &str) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            ..Variable::default()
        }
    }

    fn secret(name: &str, value: &str) -> Variable {
        Variable {
            kind: VariableKind::Secret,
            ..variable(name, value)
        }
    }

    fn level(scope: VariableScope, variables: Vec<Variable>) -> VariableLayer {
        VariableLayer {
            scope,
            from: "Staging".to_string(),
            variables,
        }
    }

    #[test]
    fn a_script_reads_every_level_but_the_dynamic_one() {
        let scopes = [
            VariableScope::Request,
            VariableScope::Folder,
            VariableScope::Collection,
            VariableScope::Environment,
            VariableScope::Dynamic,
            VariableScope::Globals,
        ];

        let read = layers_of(&scopes.map(|scope| level(scope, vec![variable("a", "1")])));

        let scopes: Vec<LayerScope> = read.iter().map(|layer| layer.scope).collect();
        assert_eq!(
            scopes,
            [
                LayerScope::Request,
                LayerScope::Folder,
                LayerScope::Collection,
                LayerScope::Environment,
                LayerScope::Globals
            ]
        );
        assert!(
            read.iter()
                .all(|layer| layer.from == "Staging" && layer.values["a"] == "1")
        );
    }

    /// As the send resolves them.
    #[test]
    fn a_row_switched_off_unnamed_or_at_fault_is_no_value_a_script_reads() {
        let off = Variable {
            enabled: false,
            ..variable("off", "x")
        };
        let number = Variable {
            kind: VariableKind::Number,
            ..variable("count", "many")
        };
        let rows = vec![
            variable(" token ", "first"),
            variable("token", "second"),
            off,
            variable("  ", "x"),
            variable("not a name", "x"),
            number,
        ];

        let read = layers_of(&[level(VariableScope::Environment, rows)]);

        assert_eq!(
            read[0].values,
            [("token".to_string(), "first".to_string())].into()
        );
    }

    fn set(scope: WriteScope, name: &str, value: &str) -> VariableWrite {
        VariableWrite {
            scope,
            name: name.to_string(),
            value: Some(value.to_string()),
            secret: false,
        }
    }

    fn unset(name: &str) -> VariableWrite {
        VariableWrite {
            scope: WriteScope::Environment,
            name: name.to_string(),
            ..VariableWrite::default()
        }
    }

    fn set_secret(name: &str, value: &str) -> VariableWrite {
        VariableWrite {
            secret: true,
            ..set(WriteScope::Environment, name, value)
        }
    }

    fn rows(table: &[Variable]) -> Vec<(&str, &str, VariableKind)> {
        table
            .iter()
            .map(|row| (row.name.as_str(), row.value.as_str(), row.kind))
            .collect()
    }

    #[test]
    fn a_value_set_changes_its_row_and_a_secret_stays_one() {
        let table = [secret(" token ", "old"), variable("page", "1")];
        let writes = [
            set(WriteScope::Environment, "token", "new"),
            set_secret("page", "2"),
        ];

        let after = written(&table, &writes, None);

        assert_eq!(
            rows(&after),
            [
                (" token ", "new", VariableKind::Secret),
                ("page", "2", VariableKind::Secret)
            ]
        );
    }

    #[test]
    fn a_value_set_under_a_new_name_is_a_row_at_the_end() {
        let writes = [
            set(WriteScope::Environment, " page ", "2"),
            set_secret("key", "k"),
        ];

        let after = written(&[variable("first", "1")], &writes, None);

        assert_eq!(
            rows(&after),
            [
                ("first", "1", VariableKind::Text),
                ("page", "2", VariableKind::Text),
                ("key", "k", VariableKind::Secret)
            ]
        );
        assert!(after.iter().all(|row| row.enabled));
    }

    #[test]
    fn a_value_unset_takes_every_row_of_its_name_and_the_writes_go_in_order() {
        let table = [
            variable("gone", "1"),
            variable("kept", "2"),
            variable(" gone ", "3"),
        ];

        let after = written(
            &table,
            &[unset("gone"), set(WriteScope::Environment, "gone", "4")],
            None,
        );

        assert_eq!(
            rows(&after),
            [
                ("kept", "2", VariableKind::Text),
                ("gone", "4", VariableKind::Text)
            ]
        );
    }

    #[test]
    fn a_row_set_says_which_request_filled_it_and_another_keeps_who_did() {
        let login = FilledBy {
            request_id: Some("r1".to_string()),
            name: "Login".to_string(),
        };
        let earlier = FilledBy {
            request_id: None,
            name: "Earlier".to_string(),
        };
        let held = |name: &str| Variable {
            filled_by: Some(earlier.clone()),
            ..variable(name, "1")
        };
        let writes = [
            set(WriteScope::Environment, "set", "2"),
            set(WriteScope::Environment, "new", "3"),
        ];

        let named = written(&[held("set"), held("left")], &writes, Some(&login));
        let unnamed = written(&[held("set")], &writes[..1], None);

        let by: Vec<_> = named
            .iter()
            .map(|row| row.filled_by.as_ref().unwrap().name.as_str())
            .collect();
        assert_eq!(by, ["Login", "Earlier", "Login"]);
        assert_eq!(unnamed[0].filled_by, Some(earlier));
    }

    #[test]
    fn what_a_phase_wrote_is_what_the_send_resolves_from() {
        let mut layers = [
            level(VariableScope::Collection, Vec::new()),
            level(VariableScope::Environment, Vec::new()),
            level(VariableScope::Globals, Vec::new()),
        ];

        apply(
            &mut layers,
            &[
                set_secret("token", "t0k3n"),
                set(WriteScope::Globals, "tenant", "acme"),
                set(WriteScope::Collection, "page", "2"),
            ],
        );

        let resolver = variables::Resolver::new(&layers);
        assert_eq!(
            resolver.fill("{{token}}/{{tenant}}/{{page}}"),
            "t0k3n/acme/2"
        );
        assert_eq!(
            resolver.secrets(),
            [("token".to_string(), "t0k3n".to_string())]
        );
    }

    /// With « Aucun », there is no environment to write to: the rest is still applied.
    #[test]
    fn a_write_to_a_level_the_send_has_not_changes_nothing_else() {
        let mut layers = [level(VariableScope::Globals, vec![variable("kept", "1")])];

        apply(
            &mut layers,
            &[
                set(WriteScope::Collection, "nowhere", "1"),
                set(WriteScope::Data, "row", "1"),
            ],
        );

        assert_eq!(
            rows(&layers[0].variables),
            [("kept", "1", VariableKind::Text)]
        );
    }

    #[test]
    fn local_variables_are_nearer_than_the_request_s_own() {
        let locals = locals_layer(&[("path".to_string(), "orders".to_string())].into());

        let resolver = variables::Resolver::new(&[
            locals,
            level(VariableScope::Request, vec![variable("path", "own")]),
        ]);

        assert_eq!(resolver.fill("/{{path}}"), "/orders");
    }

    #[test]
    fn a_test_is_shown_in_its_script_with_its_secrets_as_their_names() {
        let script = Script {
            id: "request:request:tests".to_string(),
            kind: ScriptKind::Tests,
            name: "Pay".to_string(),
            source: "const a = 1;\n  expect('t0k3n').toBe(a);".to_string(),
            ..Script::default()
        };
        let say = |text: &str| Some(format!("{text} t0k3n"));
        let test = TestResult {
            name: "holds t0k3n".to_string(),
            message: say("message"),
            expected: say("expected"),
            actual: say("actual"),
            script: Some(script.id.clone()),
            line: Some(2),
            ..TestResult::default()
        };

        let shown = shown_tests(
            vec![test],
            &[script],
            &[("token".to_string(), "t0k3n".to_string())],
        );

        let test = &shown[0];
        assert_eq!(test.name, "holds {{token}}");
        assert_eq!(test.message.as_deref(), Some("message {{token}}"));
        assert_eq!(test.expected.as_deref(), Some("expected {{token}}"));
        assert_eq!(test.actual.as_deref(), Some("actual {{token}}"));
        assert_eq!(test.code.as_deref(), Some("expect('{{token}}').toBe(a);"));
        assert_eq!(
            (test.kind, test.holder.as_deref()),
            (Some(ScriptKind::Tests), Some("Pay"))
        );
    }
}
