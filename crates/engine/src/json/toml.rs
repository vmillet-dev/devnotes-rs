//! A TOML reader for the visualiser, on the `toml` crate's spanned values: tables, arrays of
//! tables, dotted keys and inline tables each land where they were written, in the order they
//! were written — the crate's map is sorted, so members are put back in the text's order.

use ::toml::Spanned;
use ::toml::de::{DeTable, DeValue};

use super::parse::{JsonError, JsonErrorReason, MAX_DEPTH, Node, Value};
use super::position::Positions;
use super::read::Read;

pub(crate) fn read(text: &str) -> Result<Read, JsonError> {
    let positions = Positions::new(text);
    let root = DeTable::parse(text).map_err(|error| {
        let at = error.span().map_or(0, |span| span.start);
        positions.error(JsonErrorReason::Malformed, at)
    })?;
    // The document's own span is empty: the root is the whole text.
    let root = table(root.get_ref(), &positions, 0, text.len(), 0)?;
    Ok(Read {
        root,
        notices: Vec::new(),
    })
}

fn value(
    spanned: &Spanned<DeValue<'_>>,
    positions: &Positions<'_>,
    depth: usize,
) -> Result<Node, JsonError> {
    let span = spanned.span();
    if depth > MAX_DEPTH {
        return Err(positions.error(JsonErrorReason::TooDeep, span.start));
    }
    let written = || positions.text()[span.clone()].to_string();
    let value = match spanned.get_ref() {
        DeValue::String(text) => Value::String(text.to_string()),
        DeValue::Integer(_) | DeValue::Float(_) => Value::Number(written()),
        DeValue::Boolean(value) => Value::Bool(*value),
        DeValue::Datetime(_) => Value::Datetime(written()),
        DeValue::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| value(item, positions, depth + 1))
                .collect::<Result<_, _>>()?,
        ),
        DeValue::Table(members) => return table(members, positions, span.start, span.end, depth),
    };
    Ok(Node {
        value,
        span: positions.span(span.start, span.end),
    })
}

/// A table written as `[name]` is placed on its header, an implicit one on its key.
fn table(
    members: &DeTable<'_>,
    positions: &Positions<'_>,
    start: usize,
    end: usize,
    depth: usize,
) -> Result<Node, JsonError> {
    if depth > MAX_DEPTH {
        return Err(positions.error(JsonErrorReason::TooDeep, start));
    }
    let mut written: Vec<_> = members.iter().collect();
    written.sort_by_key(|(key, _)| key.span().start);
    let members = written
        .into_iter()
        .map(|(key, child)| {
            Ok((
                key.get_ref().to_string(),
                value(child, positions, depth + 1)?,
            ))
        })
        .collect::<Result<_, JsonError>>()?;
    Ok(Node {
        value: Value::Object(members),
        span: positions.span(start, end),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::testing::{array, keys, members, slice};

    const CONFIG: &str = "title = \"Réglages\"\nwhen = 1979-05-27T07:32:00Z\nsite.name = \"api\"\n[server]\nport = 8_080 # comment\n[a.b]\nc = 0x1F\n[[products]]\nname = \"hammer\"\n[[products]]\ninline = { x = 1.5, y = [true, false] }\nname = \"nail\"\n";

    fn root(text: &str) -> Node {
        read(text).expect("a readable document").root
    }

    fn value(text: &str) -> Value {
        members(&root(text))[0].1.value.clone()
    }

    /// The crate's map is sorted: the text's order is put back.
    #[test]
    fn the_tables_and_keys_keep_the_order_they_were_written_in() {
        let root = root(CONFIG);

        assert_eq!(
            keys(&root),
            ["title", "when", "site", "server", "a", "products"]
        );
        let products = array(&members(&root)[5].1);
        assert_eq!(keys(&products[1]), ["inline", "name"]);
    }

    /// A `[table]` on its header, an implicit one on its key.
    #[test]
    fn every_value_is_where_it_was_written() {
        let root = root(CONFIG);
        let top = members(&root);
        let products = array(&top[5].1);

        assert_eq!(slice(CONFIG, &root), CONFIG);
        assert_eq!(slice(CONFIG, &top[0].1), "\"Réglages\"");
        assert_eq!(slice(CONFIG, &top[2].1), "site");
        assert_eq!(slice(CONFIG, &members(&top[2].1)[0].1), "\"api\"");
        assert_eq!(slice(CONFIG, &top[3].1), "[server]");
        assert_eq!(slice(CONFIG, &members(&top[4].1)[0].1), "[a.b]");
        assert_eq!(slice(CONFIG, &products[1]), "[[products]]");
        let inline = &members(&products[1])[0].1;
        assert_eq!(slice(CONFIG, inline), "{ x = 1.5, y = [true, false] }");
        assert_eq!(slice(CONFIG, &members(inline)[1].1), "[true, false]");
    }

    #[test]
    fn a_value_is_read_by_its_kind_numbers_and_dates_as_written() {
        for (text, read) in [
            ("a = 8_080", Value::Number("8_080".to_string())),
            ("a = 0x1F", Value::Number("0x1F".to_string())),
            ("a = -1.5e3", Value::Number("-1.5e3".to_string())),
            ("a = inf", Value::Number("inf".to_string())),
            ("a = true", Value::Bool(true)),
            ("a = 'l\\'", Value::String("l\\".to_string())),
            ("a = \"\"\"\nb\"\"\"", Value::String("b".to_string())),
            ("a = 07:32:00", Value::Datetime("07:32:00".to_string())),
            ("a = 1979-05-27", Value::Datetime("1979-05-27".to_string())),
            ("a = []", Value::Array(Vec::new())),
            ("a = {}", Value::Object(Vec::new())),
        ] {
            assert_eq!(value(text), read, "{text}");
        }
    }

    #[test]
    fn offsets_count_in_utf16_over_wide_characters() {
        let text = "\"🦀\" = \"crabe\"\nnext = 1\n";
        let root = root(text);
        let top = members(&root);

        assert_eq!(top[0].0, "🦀");
        assert_eq!((top[0].1.span.start, top[0].1.span.end), (7, 14));
        assert_eq!(slice(text, &top[1].1), "1");
    }

    #[test]
    fn an_empty_document_is_an_empty_table() {
        assert_eq!(root("").value, Value::Object(Vec::new()));
        assert_eq!(root("# a comment\n").value, Value::Object(Vec::new()));
    }

    #[test]
    fn an_unreadable_document_says_where_it_breaks() {
        for (text, line) in [("a = 1\nb = \n", 2), ("a = 1\na = 2", 2), ("\n\n[a", 3)] {
            let error = read(text).expect_err(text);
            assert_eq!(
                (error.reason, error.line),
                (JsonErrorReason::Malformed, line),
                "{text}"
            );
        }
    }

    /// The crate bounds each of a key, a header and a bracket: together they go past it.
    #[test]
    fn a_nesting_deeper_than_can_be_walked_is_refused() {
        let path = |name: &str| vec![name; 79].join(".");
        let nested = |brackets: usize, inner: &str| {
            let (open, close) = ("[".repeat(brackets), "]".repeat(brackets));
            format!("[{}]\n{} = {open}{inner}{close}", path("a"), path("b"))
        };

        assert!(read(&nested(79, "1")).is_ok());
        let too_deep = nested(39, &format!("{{ {} = 1 }}", path("c")));
        assert_eq!(
            read(&too_deep).expect_err("too deep").reason,
            JsonErrorReason::TooDeep
        );
        let brackets = format!("a = {}1{}", "[".repeat(300), "]".repeat(300));
        assert_eq!(
            read(&brackets).expect_err("too deep").reason,
            JsonErrorReason::Malformed
        );
    }
}
