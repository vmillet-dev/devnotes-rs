//! The JSON visualiser's model: a text in, what to draw out. It takes a text and not a note,
//! so an HTTP response is explored the same way. YAML, TOML and XML are read into the same
//! model, each through a reader of its own (`read`).

pub(crate) mod layout;
pub mod model;
pub mod parse;
mod position;
pub mod read;
mod toml;
pub(crate) mod xml;
pub(crate) mod yaml;

#[cfg(test)]
pub(crate) mod testing {
    //! What the readers' tests read of a tree.

    use super::parse::{Node, Value};

    pub(crate) fn members(node: &Node) -> &[(String, Node)] {
        match &node.value {
            Value::Object(members) => members,
            other => panic!("an object, not {other:?}"),
        }
    }

    pub(crate) fn keys(node: &Node) -> Vec<&str> {
        members(node).iter().map(|(key, _)| key.as_str()).collect()
    }

    pub(crate) fn array(node: &Node) -> &[Node] {
        match &node.value {
            Value::Array(items) => items,
            other => panic!("a list, not {other:?}"),
        }
    }

    /// The text a value was read from.
    pub(crate) fn slice(text: &str, node: &Node) -> String {
        let units: Vec<u16> = text.encode_utf16().collect();
        String::from_utf16(&units[node.span.start as usize..node.span.end as usize]).unwrap()
    }
}
