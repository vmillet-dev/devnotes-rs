//! The seam between a format and the visualiser: one reader per format, one tree out. A new
//! format is a reader that answers a `Node` whose spans are UTF-16 offsets into its own text.

use super::parse::{JsonError, Node, parse};
use super::{toml, xml, yaml};
use crate::notes::language::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructureFormat {
    Json,
    Yaml,
    Toml,
    Xml,
}

/// What the tree leaves out of the text, said rather than hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonNotice {
    /// A stream of several YAML documents: the first one is explored.
    FirstDocumentOnly,
}

#[derive(Debug)]
pub(crate) struct Read {
    pub(crate) root: Node,
    pub(crate) notices: Vec<JsonNotice>,
}

pub(crate) fn read(text: &str, format: StructureFormat) -> Result<Read, JsonError> {
    match format {
        StructureFormat::Json => parse(text).map(|root| Read {
            root,
            notices: Vec::new(),
        }),
        StructureFormat::Yaml => yaml::read(text),
        StructureFormat::Toml => toml::read(text),
        StructureFormat::Xml => xml::read(text),
    }
}

/// The snippets whose language has a reader; HTML is not XML, and gets none.
pub fn explorable_format(language: Language) -> Option<StructureFormat> {
    match language {
        Language::Json => Some(StructureFormat::Json),
        Language::Yml => Some(StructureFormat::Yaml),
        Language::Toml => Some(StructureFormat::Toml),
        Language::Xml => Some(StructureFormat::Xml),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::Value;
    use super::*;

    #[test]
    fn only_the_languages_with_a_reader_are_explored() {
        for (language, format) in [
            (Language::Json, Some(StructureFormat::Json)),
            (Language::Yml, Some(StructureFormat::Yaml)),
            (Language::Toml, Some(StructureFormat::Toml)),
            (Language::Xml, Some(StructureFormat::Xml)),
            (Language::Html, None),
            (Language::Jsonld, None),
            (Language::Tex, None),
        ] {
            assert_eq!(explorable_format(language), format, "{language:?}");
        }
    }

    /// Each reader's own text, refused by the three others.
    #[test]
    fn a_text_is_read_by_the_reader_of_its_format() {
        let texts = [
            (StructureFormat::Json, r#"{"a": "b"}"#),
            (StructureFormat::Yaml, "a: b"),
            (StructureFormat::Toml, "a = \"b\""),
            (StructureFormat::Xml, "<a>b</a>"),
        ];
        for (format, text) in texts {
            let read = read(text, format).unwrap();
            assert!(read.notices.is_empty());
            let Value::Object(members) = read.root.value else {
                panic!("{format:?}");
            };
            assert_eq!(
                (members[0].0.as_str(), &members[0].1.value),
                ("a", &Value::String("b".to_string()))
            );
        }
        for format in [
            StructureFormat::Json,
            StructureFormat::Toml,
            StructureFormat::Xml,
        ] {
            assert!(read("a: b", format).is_err(), "{format:?}");
        }
    }
}
