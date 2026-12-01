//! What counts as a `{{field}}`, and how one is filled.

use std::collections::BTreeMap;

const OPEN: &str = "{{";
const CLOSE: &str = "}}";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placeholder {
    pub name: String,
    pub default_value: String,
    /// A value gone orphan — its token renamed in the text — stays out of sight without
    /// being erased.
    pub value: String,
}

/// Restricted to `[A-Za-z0-9_-]` on purpose: without it a note holding Angular template
/// code (`{{ user.name }}`) would demand a form on every copy.
fn is_field_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn parse_token(inner: &str) -> Option<Placeholder> {
    let (name, default_value) = match inner.split_once('=') {
        Some((name, value)) => (name.trim(), value.trim()),
        None => (inner.trim(), ""),
    };

    if !is_field_name(name) {
        return None;
    }

    Some(Placeholder {
        name: name.to_string(),
        default_value: default_value.to_string(),
        value: String::new(),
    })
}

enum Fragment<'a> {
    Literal(&'a str),
    Token {
        /// Where its `{{` stands in the content, in bytes.
        start: usize,
        inner: &'a str,
        /// `None` when it is not a field: part of the text, not of the form.
        placeholder: Option<Placeholder>,
    },
}

/// One walk, so [`parse`] and [`fill`] share one idea of where a token starts and ends. An
/// unterminated `{{` ends it, and the rest comes back as one literal.
fn scan(content: &str, mut on_fragment: impl FnMut(Fragment<'_>)) {
    let mut rest = content;

    while let Some(start) = rest.find(OPEN) {
        let after_open = &rest[start + OPEN.len()..];
        let Some(end) = after_open.find(CLOSE) else {
            break;
        };

        on_fragment(Fragment::Literal(&rest[..start]));

        let inner = &after_open[..end];
        on_fragment(Fragment::Token {
            start: content.len() - rest.len() + start,
            inner,
            placeholder: parse_token(inner),
        });

        rest = &after_open[end + CLOSE.len()..];
    }

    on_fragment(Fragment::Literal(rest));
}

/// The text says which fields exist, never the value map: a value whose token left the text
/// waits for it to come back.
pub fn parse(content: &str, values: &BTreeMap<String, String>) -> Vec<Placeholder> {
    let mut found: Vec<Placeholder> = Vec::new();

    scan(content, |fragment| {
        let Fragment::Token {
            placeholder: Some(mut placeholder),
            ..
        } = fragment
        else {
            return;
        };

        if found.iter().any(|seen| seen.name == placeholder.name) {
            return;
        }

        placeholder.value = values.get(&placeholder.name).cloned().unwrap_or_default();
        found.push(placeholder);
    });

    found
}

/// An empty value is dropped rather than stored: it means "keep what the snippet offers", and
/// a row would freeze that answer the day the default changes.
pub fn normalize_values(values: BTreeMap<String, String>) -> BTreeMap<String, String> {
    values
        .into_iter()
        .filter(|(name, value)| is_field_name(name) && !value.is_empty())
        .collect()
}

/// Note value, then global variable, then the default written in the text.
pub fn resolve(
    globals: &BTreeMap<String, String>,
    values: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut resolved = globals.clone();

    for (name, value) in values {
        if !value.is_empty() {
            resolved.insert(name.clone(), value.clone());
        }
    }

    resolved
}

/// A token that is not a field is left as it is.
pub fn fill(content: &str, values: &BTreeMap<String, String>) -> String {
    let mut filled = String::with_capacity(content.len());

    scan(content, |fragment| match fragment {
        Fragment::Literal(text) => filled.push_str(text),
        Fragment::Token {
            placeholder: Some(placeholder),
            ..
        } => filled.push_str(
            values
                .get(&placeholder.name)
                .filter(|value| !value.is_empty())
                .unwrap_or(&placeholder.default_value),
        ),
        Fragment::Token {
            inner,
            placeholder: None,
            ..
        } => {
            filled.push_str(OPEN);
            filled.push_str(inner);
            filled.push_str(CLOSE);
        }
    });

    filled
}

/// Where a field lies in a text, in UTF-16 code units — the editor's offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpan {
    /// The whole token, braces included.
    pub from: u32,
    pub to: u32,
    /// What follows its `=`, trimmed; `None` without a default.
    pub default: Option<(u32, u32)>,
}

/// Every field token, in the order of the text: a token that is not a field is text.
pub fn spans(content: &str) -> Vec<FieldSpan> {
    let mut found = Vec::new();
    let mut units = Utf16Cursor::new(content);

    scan(content, |fragment| {
        let Fragment::Token {
            start,
            inner,
            placeholder: Some(placeholder),
        } = fragment
        else {
            return;
        };

        let inner_start = start + OPEN.len();
        let end = inner_start + inner.len() + CLOSE.len();
        let default = (!placeholder.default_value.is_empty()).then(|| {
            let equals = inner.find('=').unwrap_or(inner.len());
            let after = &inner[equals + 1..];
            let at = inner_start + equals + 1 + (after.len() - after.trim_start().len());
            (at, at + placeholder.default_value.len())
        });

        let from = units.at(start);
        let default = default.map(|(at, until)| (units.at(at), units.at(until)));
        found.push(FieldSpan {
            from,
            to: units.at(end),
            default,
        });
    });

    found
}

/// Byte offsets turned into UTF-16 ones in one pass: asked in increasing order, each answer
/// counts only the text since the last.
struct Utf16Cursor<'a> {
    content: &'a str,
    byte: usize,
    unit: u32,
}

impl<'a> Utf16Cursor<'a> {
    fn new(content: &'a str) -> Self {
        Self {
            content,
            byte: 0,
            unit: 0,
        }
    }

    fn at(&mut self, byte: usize) -> u32 {
        let counted = self.content[self.byte..byte].encode_utf16().count();
        self.unit = self
            .unit
            .saturating_add(u32::try_from(counted).unwrap_or(u32::MAX));
        self.byte = byte;
        self.unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect()
    }

    fn names(content: &str) -> Vec<String> {
        parse(content, &BTreeMap::new())
            .into_iter()
            .map(|field| field.name)
            .collect()
    }

    #[test]
    fn a_name_of_ascii_letters_digits_underscores_and_hyphens_is_a_field() {
        for (content, name) in [
            ("{{host}}", "host"),
            ("{{API_KEY}}", "API_KEY"),
            ("{{api-key}}", "api-key"),
            ("{{9}}", "9"),
            ("{{  host  }}", "host"),
        ] {
            assert_eq!(names(content), [name], "{content}");
        }
    }

    #[test]
    fn a_name_with_any_other_character_is_text_and_not_a_field() {
        for content in [
            "{{ user.name }}",
            "{{my host}}",
            "{{hôte}}",
            "{{２}}",
            "{{items[0]}}",
            "{{a$b}}",
            "{{}}",
            "{{   }}",
            "{{=5432}}",
            "{{{host}}}",
        ] {
            assert!(names(content).is_empty(), "{content}");
        }
    }

    #[test]
    fn the_default_is_what_follows_the_first_equals_sign_trimmed() {
        for (content, default) in [
            ("{{port=5432}}", "5432"),
            ("{{ port = 5432 }}", "5432"),
            ("{{url=a=b}}", "a=b"),
            ("{{port=}}", ""),
            ("{{port}}", ""),
        ] {
            let fields = parse(content, &BTreeMap::new());

            assert_eq!(fields[0].default_value, default, "{content}");
        }
    }

    #[test]
    fn fields_come_once_each_in_the_order_of_their_first_token() {
        let fields = parse("{{b}} {{a=1}} {{b=2}} {{a=3}}", &BTreeMap::new());

        let found: Vec<_> = fields
            .iter()
            .map(|field| (field.name.as_str(), field.default_value.as_str()))
            .collect();
        assert_eq!(found, [("b", ""), ("a", "1")]);
    }

    #[test]
    fn a_stored_value_reaches_the_field_of_the_same_name() {
        let fields = parse("{{host=localhost}}", &map(&[("host", "db.internal")]));

        assert_eq!(fields[0].value, "db.internal");
        assert_eq!(fields[0].default_value, "localhost");
    }

    #[test]
    fn field_names_are_case_sensitive() {
        let fields = parse("{{Host}} {{host}}", &map(&[("host", "db")]));

        let found: Vec<_> = fields
            .iter()
            .map(|field| (field.name.as_str(), field.value.as_str()))
            .collect();
        assert_eq!(found, [("Host", ""), ("host", "db")]);
    }

    #[test]
    fn a_value_whose_token_left_the_text_is_not_a_field() {
        let fields = parse("{{renamed}}", &map(&[("former", "kept")]));

        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].name, "renamed");
        assert_eq!(fields[0].value, "");
    }

    #[test]
    fn an_opening_without_its_closing_ends_the_fields() {
        assert_eq!(names("{{a}} {{b"), ["a"]);
        assert_eq!(names("{{a {{b}}"), Vec::<String>::new());
        assert_eq!(names("}} {{a}}"), ["a"]);
    }

    #[test]
    fn a_text_without_tokens_has_no_fields() {
        for content in ["", "psql -h localhost", "{ {host} }"] {
            assert!(names(content).is_empty(), "{content}");
        }
    }

    #[test]
    fn normalize_values_keeps_only_non_empty_values_of_field_names() {
        let values = map(&[
            ("host", "db"),
            ("port", ""),
            ("user.name", "ada"),
            ("", "orphan"),
        ]);

        assert_eq!(normalize_values(values), map(&[("host", "db")]));
    }

    #[test]
    fn a_note_value_comes_before_the_global_variable() {
        let cases = [
            (&[("host", "global")][..], &[("host", "note")][..], "note"),
            (&[("host", "global")], &[("host", "")], "global"),
            (&[("host", "global")], &[], "global"),
            (&[], &[("host", "note")], "note"),
        ];

        for (globals, values, expected) in cases {
            let resolved = resolve(&map(globals), &map(values));

            assert_eq!(resolved["host"], expected, "{globals:?} {values:?}");
        }
    }

    #[test]
    fn a_global_variable_comes_before_the_default_written_in_the_text() {
        let resolved = resolve(&map(&[("port", "6543")]), &BTreeMap::new());

        assert_eq!(fill("{{port=5432}}", &resolved), "6543");
    }

    #[test]
    fn an_empty_note_value_over_no_global_resolves_to_nothing() {
        let resolved = resolve(&BTreeMap::new(), &map(&[("host", "")]));

        assert!(resolved.is_empty());
    }

    #[test]
    fn fill_puts_each_value_in_place_of_every_token_of_its_field() {
        let filled = fill(
            "psql -h {{host}} -p {{ port = 5432 }} # {{host}}",
            &map(&[("host", "db"), ("port", "6543")]),
        );

        assert_eq!(filled, "psql -h db -p 6543 # db");
    }

    #[test]
    fn fill_falls_back_to_the_default_when_the_value_is_missing_or_empty() {
        for values in [map(&[]), map(&[("port", "")])] {
            assert_eq!(fill("-p {{port=5432}}", &values), "-p 5432");
        }
    }

    #[test]
    fn fill_empties_a_field_with_neither_value_nor_default() {
        assert_eq!(fill("[{{host}}]", &BTreeMap::new()), "[]");
    }

    #[test]
    fn fill_leaves_what_is_not_a_field_as_written() {
        for content in [
            "{{ user.name }}",
            "{{}}",
            "{{{host}}}",
            "echo {{host",
            "}} closing first",
            "no token",
            "",
        ] {
            assert_eq!(fill(content, &map(&[("host", "db")])), content);
        }
    }

    #[test]
    fn fill_does_not_read_a_filled_value_as_a_token() {
        let filled = fill("{{a}}", &map(&[("a", "{{b}}"), ("b", "x")]));

        assert_eq!(filled, "{{b}}");
    }

    #[test]
    fn a_span_covers_each_field_token_braces_included() {
        assert_eq!(
            spans("ssh {{user}}@{{host}}"),
            [
                FieldSpan {
                    from: 4,
                    to: 12,
                    default: None,
                },
                FieldSpan {
                    from: 13,
                    to: 21,
                    default: None,
                },
            ]
        );
    }

    #[test]
    fn a_span_marks_its_default_trimmed() {
        assert_eq!(
            spans("{{port = 5432 }}"),
            [FieldSpan {
                from: 0,
                to: 16,
                default: Some((9, 13)),
            }]
        );
    }

    #[test]
    fn an_empty_default_marks_no_default() {
        assert_eq!(spans("{{port=}}")[0].default, None);
        assert_eq!(spans("{{port= }}")[0].default, None);
    }

    #[test]
    fn spans_are_counted_in_utf_16_units() {
        // é is one unit for two bytes, 😀 two units for four, ü one for two.
        assert_eq!(
            spans("é😀 {{a=ü}} {{b}}"),
            [
                FieldSpan {
                    from: 4,
                    to: 11,
                    default: Some((8, 9)),
                },
                FieldSpan {
                    from: 12,
                    to: 17,
                    default: None,
                },
            ]
        );
    }

    #[test]
    fn a_token_that_is_not_a_field_has_no_span() {
        let found = spans("{{ user.name }} {{a}} {{b");

        assert_eq!(
            found,
            [FieldSpan {
                from: 16,
                to: 21,
                default: None,
            }]
        );
    }
}
