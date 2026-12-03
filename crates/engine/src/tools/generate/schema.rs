//! The part of JSON Schema a document is drawn from. A keyword outside it is listed with where it
//! stands, so a document that ignores it is never passed off as one that honours it.

use std::collections::BTreeSet;

use serde_json::{Map, Number, Value};

use super::{Draw, TextKind, Unsupported, text};

/// Read to draw a document, or changing nothing about what a valid one is.
const UNDERSTOOD: &[&str] = &[
    "$schema",
    "$id",
    "$comment",
    "$defs",
    "definitions",
    "$ref",
    "title",
    "description",
    "examples",
    "default",
    "deprecated",
    "readOnly",
    "writeOnly",
    "type",
    "enum",
    "const",
    "oneOf",
    "anyOf",
    "properties",
    "required",
    // Nothing is ever added beyond `properties`, which honours `false` as it honours `true`.
    "additionalProperties",
    "items",
    "minItems",
    "maxItems",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "minLength",
    "maxLength",
    "format",
];

/// The rest of the vocabulary: keywords of a schema this generator draws nothing from. Listed
/// when met — and what tells a schema that only uses them from a document that is none.
const NOT_DRAWN: &[&str] = &[
    "$anchor",
    "$dynamicAnchor",
    "$dynamicRef",
    "$vocabulary",
    "allOf",
    "not",
    "if",
    "then",
    "else",
    "pattern",
    "patternProperties",
    "propertyNames",
    "multipleOf",
    "uniqueItems",
    "minProperties",
    "maxProperties",
    "dependentRequired",
    "dependentSchemas",
    "prefixItems",
    "contains",
    "minContains",
    "maxContains",
    "unevaluatedItems",
    "unevaluatedProperties",
    "contentEncoding",
    "contentMediaType",
    "contentSchema",
];

const TYPES: &[&str] = &[
    "object", "array", "string", "number", "integer", "boolean", "null",
];

fn is_schema(value: &Value) -> bool {
    value.is_object() || value.is_boolean()
}

/// A key that is a keyword **and** holds what that keyword holds: `"type": "string"` says
/// schema, `"type": "user"` is a field of a document that happens to be called so.
fn says_schema(key: &str, value: &Value) -> bool {
    match key {
        "$schema" | "$ref" => value.is_string(),
        "type" => match value {
            Value::String(name) => TYPES.contains(&name.as_str()),
            Value::Array(names) => {
                !names.is_empty()
                    && names
                        .iter()
                        .all(|name| name.as_str().is_some_and(|name| TYPES.contains(&name)))
            }
            _ => false,
        },
        "properties" | "patternProperties" | "$defs" | "definitions" => value
            .as_object()
            .is_some_and(|schemas| schemas.values().all(is_schema)),
        // ⚠️ `items` as one schema alone: a list of objects under it is what an example holds too.
        "items" | "additionalProperties" | "not" | "contains" | "propertyNames" => is_schema(value),
        "enum" => value.is_array(),
        "oneOf" | "anyOf" | "allOf" | "prefixItems" => value
            .as_array()
            .is_some_and(|schemas| !schemas.is_empty() && schemas.iter().all(is_schema)),
        "required" => value
            .as_array()
            .is_some_and(|names| names.iter().all(Value::is_string)),
        _ => false,
    }
}

/// Whether an object reads as a schema at all. ⚠️ An example read as one gave nonsense: its
/// keys were taken for keywords nobody knows, and a schema with no known keyword allows
/// anything — three strings of lorem ipsum, and a warning about `email` and `createdAt`.
/// A schema says so by one keyword holding what it should, or by holding nothing else than
/// the vocabulary; `{}` is the schema that allows anything.
pub(super) fn reads_as_a_schema(map: &Map<String, Value>) -> bool {
    map.iter().any(|(key, value)| says_schema(key, value))
        || map
            .keys()
            .all(|key| UNDERSTOOD.contains(&key.as_str()) || NOT_DRAWN.contains(&key.as_str()))
}

const FORMATS: &[(&str, TextKind)] = &[
    ("email", TextKind::Email),
    ("uuid", TextKind::Uuid),
    ("date-time", TextKind::DateTime),
    ("date", TextKind::Date),
    ("uri", TextKind::Uri),
    ("url", TextKind::Uri),
    ("ipv4", TextKind::Ipv4),
    ("hostname", TextKind::Hostname),
];

/// Deep enough for any real document; a `$ref` that points back at itself stops here.
const MAX_DEPTH: usize = 16;

/// A member's path, as the explorer writes it: one rule for every tool.
fn child(path: &str, key: &str) -> String {
    crate::json::model::member_path(path, key)
}

pub(super) struct Generator<'a> {
    root: &'a Value,
    unsupported: BTreeSet<(String, String)>,
}

impl<'a> Generator<'a> {
    pub(super) fn new(root: &'a Value) -> Self {
        Self {
            root,
            unsupported: BTreeSet::new(),
        }
    }

    pub(super) fn unsupported(self) -> Vec<Unsupported> {
        self.unsupported
            .into_iter()
            .map(|(path, keyword)| Unsupported { keyword, path })
            .collect()
    }

    fn note(&mut self, keyword: impl Into<String>, path: &str) {
        self.unsupported.insert((path.to_owned(), keyword.into()));
    }

    /// `path` is where `schema` stands in the schema, which is what an unsupported keyword names.
    pub(super) fn value(
        &mut self,
        schema: &'a Value,
        path: &str,
        draw: &mut Draw,
        depth: usize,
    ) -> Value {
        let Value::Object(map) = schema else {
            return if *schema == Value::Bool(true) {
                Value::String(text(draw, TextKind::Words, 2))
            } else {
                Value::Null
            };
        };
        if depth > MAX_DEPTH {
            return Value::Null;
        }
        for key in map.keys().filter(|key| !UNDERSTOOD.contains(&key.as_str())) {
            self.note(key.clone(), path);
        }

        if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
            let target = reference
                .strip_prefix('#')
                .and_then(|pointer| self.root.pointer(pointer));
            if let Some(target) = target {
                return self.value(target, reference, draw, depth + 1);
            }
            self.note(format!("$ref: {reference}"), path);
            return Value::Null;
        }
        if let Some(constant) = map.get("const") {
            return constant.clone();
        }
        if let Some(Value::Array(choices)) = map
            .get("enum")
            .filter(|choices| choices.as_array().is_some_and(|c| !c.is_empty()))
        {
            return draw.pick(choices).clone();
        }
        for keyword in ["oneOf", "anyOf"] {
            if let Some(Value::Array(branches)) = map
                .get(keyword)
                .filter(|b| b.as_array().is_some_and(|b| !b.is_empty()))
            {
                let index = draw.below(branches.len());
                return self.value(
                    &branches[index],
                    &format!("{path}.{keyword}[{index}]"),
                    draw,
                    depth + 1,
                );
            }
        }

        match Self::kind(map, draw) {
            "object" => self.object(map, path, draw, depth),
            "array" => self.array(map, path, draw, depth),
            "integer" => integer(map, draw),
            "number" => number(map, draw),
            "boolean" => Value::Bool(draw.chance(0.5)),
            "null" => Value::Null,
            _ => self.string(map, path, draw),
        }
    }

    /// The type asked for, one of several when a list is; otherwise what the keywords imply.
    fn kind(map: &'a Map<String, Value>, draw: &mut Draw) -> &'a str {
        match map.get("type") {
            Some(Value::String(kind)) => kind,
            Some(Value::Array(kinds)) if !kinds.is_empty() => {
                draw.pick(kinds).as_str().unwrap_or("string")
            }
            _ if map.contains_key("properties") => "object",
            _ if map.contains_key("items") => "array",
            _ if map.contains_key("minimum") || map.contains_key("maximum") => "number",
            _ => "string",
        }
    }

    /// Every required property, and each of the others one time in two.
    fn object(
        &mut self,
        map: &'a Map<String, Value>,
        path: &str,
        draw: &mut Draw,
        depth: usize,
    ) -> Value {
        let required: Vec<&str> = map
            .get("required")
            .and_then(Value::as_array)
            .map(|names| names.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let mut object = Map::new();
        if let Some(Value::Object(properties)) = map.get("properties") {
            for (name, property) in properties {
                if required.contains(&name.as_str()) || draw.chance(0.5) {
                    let at = child(&format!("{path}.properties"), name);
                    object.insert(name.clone(), self.value(property, &at, draw, depth + 1));
                }
            }
        }
        Value::Object(object)
    }

    fn array(
        &mut self,
        map: &'a Map<String, Value>,
        path: &str,
        draw: &mut Draw,
        depth: usize,
    ) -> Value {
        let cap = i64::try_from(MAX_ITEMS).unwrap_or(i64::MAX);
        let asked = bound(map, "minItems").unwrap_or(1);
        if asked > cap {
            self.note(format!("minItems: {MAX_ITEMS}"), path);
        }
        let low = asked.min(cap);
        let high = bound(map, "maxItems")
            .unwrap_or(low + 2)
            .min(low + 10)
            .min(cap);
        let items = map.get("items");
        let length = draw.between(low, high.max(low));
        Value::Array(
            (0..length)
                .map(|_| match items {
                    Some(items) => self.value(items, &format!("{path}.items"), draw, depth + 1),
                    None => Value::String(text(draw, TextKind::Words, 1)),
                })
                .collect(),
        )
    }

    fn string(&mut self, map: &'a Map<String, Value>, path: &str, draw: &mut Draw) -> Value {
        let kind = match map.get("format").and_then(Value::as_str) {
            Some(format) => FORMATS
                .iter()
                .find(|(name, _)| *name == format)
                .map_or_else(
                    || {
                        self.note(format!("format: {format}"), path);
                        TextKind::Words
                    },
                    |(_, kind)| *kind,
                ),
            None => TextKind::Words,
        };
        let mut drawn = text(draw, kind, 2);
        if kind == TextKind::Words {
            let asked = usize::try_from(bound(map, "minLength").unwrap_or(0)).unwrap_or(0);
            if asked > MAX_LENGTH {
                self.note(format!("minLength: {MAX_LENGTH}"), path);
            }
            let low = asked.min(MAX_LENGTH);
            let mut length = drawn.chars().count();
            while length < low {
                let word = text(draw, TextKind::Words, 1);
                length += 1 + word.chars().count();
                drawn.push(' ');
                drawn.push_str(&word);
            }
            if let Some(high) = bound(map, "maxLength").and_then(|high| usize::try_from(high).ok())
            {
                if let Some((at, _)) = drawn.char_indices().nth(high) {
                    drawn.truncate(at);
                }
                drawn.truncate(drawn.trim_end().len());
            }
        }
        Value::String(drawn)
    }
}

/// The most items an array is drawn with, whatever its `minItems`.
const MAX_ITEMS: usize = 100;
/// The most characters a text is drawn with, whatever its `minLength`.
const MAX_LENGTH: usize = 10_000;

fn bound(map: &Map<String, Value>, keyword: &str) -> Option<i64> {
    map.get(keyword).and_then(Value::as_f64).map(|value| {
        #[allow(clippy::cast_possible_truncation)]
        let whole = value.ceil().clamp(-1e15, 1e15) as i64;
        whole
    })
}

/// `minimum` and `maximum`, or the exclusive ones one step inside.
fn range(map: &Map<String, Value>, step: f64, default: (f64, f64)) -> (f64, f64) {
    let read = |keyword: &str| map.get(keyword).and_then(Value::as_f64);
    let low = read("minimum")
        .or_else(|| read("exclusiveMinimum").map(|value| value + step))
        .unwrap_or(default.0);
    let high = read("maximum")
        .or_else(|| read("exclusiveMaximum").map(|value| value - step))
        .unwrap_or(default.1.max(low));
    (low, high.max(low))
}

fn integer(map: &Map<String, Value>, draw: &mut Draw) -> Value {
    let (low, high) = range(map, 1.0, (0.0, 1000.0));
    #[allow(clippy::cast_possible_truncation)]
    let (low, high) = (
        low.ceil().clamp(-1e15, 1e15) as i64,
        high.floor().clamp(-1e15, 1e15) as i64,
    );
    Value::from(draw.between(low, high.max(low)))
}

fn number(map: &Map<String, Value>, draw: &mut Draw) -> Value {
    let (low, high) = range(map, 0.01, (0.0, 1000.0));
    let drawn = (draw.real(low, high) * 100.0).round() / 100.0;
    Number::from_f64(drawn.clamp(low, high)).map_or(Value::Null, Value::Number)
}

#[cfg(test)]
mod tests {
    use super::super::{GenerateAnswer, GenerateRequest, JsonSource, generate};
    use super::*;

    const SCHEMA: &str = r##"{
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "required": ["id", "email", "status", "amount", "lines", "customer"],
        "properties": {
            "id": { "type": "string", "format": "uuid" },
            "email": { "type": "string", "format": "email" },
            "created": { "type": "string", "format": "date-time" },
            "status": { "enum": ["draft", "paid", "void"] },
            "amount": { "type": "integer", "minimum": 100, "maximum": 200 },
            "rate": { "type": "number", "exclusiveMinimum": 0, "maximum": 1 },
            "code": { "type": "string", "pattern": "^[A-Z]{3}$", "maxLength": 3 },
            "lines": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "$ref": "#/$defs/line" } },
            "customer": { "type": "object", "required": ["name"], "properties": { "name": { "type": "string", "minLength": 12 } } }
        },
        "$defs": { "line": { "type": "object", "required": ["sku"], "properties": { "sku": { "const": "PRO-M" } } } }
    }"##;

    fn documents(count: u32, seed: u32) -> (Vec<Value>, Vec<Unsupported>) {
        let answer = generate(&GenerateRequest {
            source: JsonSource::Schema,
            text: SCHEMA.to_owned(),
            count,
            seed: Some(seed.to_string()),
        });
        let GenerateAnswer::Generated {
            text, unsupported, ..
        } = answer
        else {
            panic!("{answer:?}")
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        (
            value.as_array().cloned().unwrap_or_else(|| vec![value]),
            unsupported,
        )
    }

    /// A schema's bounds are its author's word, not this machine's: an array or a text past
    /// the generator's caps is drawn at them, and the cap is said (#1477, N49).
    #[test]
    fn huge_bounds_are_drawn_at_the_caps_and_said() {
        let schema = r#"{"type": "object", "required": ["many", "long"], "properties": {
            "many": {"type": "array", "minItems": 100000, "items": {"type": "integer"}},
            "long": {"type": "string", "minLength": 1000000}
        }}"#;
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let answer = generate(&GenerateRequest {
                source: JsonSource::Schema,
                text: schema.to_owned(),
                count: 1,
                seed: Some("1".to_owned()),
            });
            done.send(answer).unwrap();
        });

        let answer = finished
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the generation ended");
        let GenerateAnswer::Generated {
            text, unsupported, ..
        } = answer
        else {
            panic!("{answer:?}")
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["many"].as_array().unwrap().len(), MAX_ITEMS);
        assert!(value["long"].as_str().unwrap().chars().count() <= MAX_LENGTH + 20);
        assert_eq!(unsupported.len(), 2, "{unsupported:?}");
    }

    #[test]
    fn every_document_honours_the_types_bounds_enums_and_formats() {
        for document in documents(20, 3).0 {
            assert!(uuid::Uuid::parse_str(document["id"].as_str().unwrap()).is_ok());
            assert!(document["email"].as_str().unwrap().contains('@'));
            assert!(["draft", "paid", "void"].contains(&document["status"].as_str().unwrap()));
            assert!((100..=200).contains(&document["amount"].as_i64().unwrap()));
            if let Some(rate) = document.get("rate") {
                let rate = rate.as_f64().unwrap();
                assert!(rate > 0.0 && rate <= 1.0, "{rate}");
            }
            if let Some(code) = document.get("code") {
                assert!(code.as_str().unwrap().chars().count() <= 3);
            }
            assert_eq!(
                document["lines"],
                serde_json::json!([{ "sku": "PRO-M" }, { "sku": "PRO-M" }])
            );
            assert!(
                document["customer"]["name"]
                    .as_str()
                    .unwrap()
                    .chars()
                    .count()
                    >= 12
            );
        }
    }

    #[test]
    fn a_keyword_it_does_not_draw_from_is_listed_where_it_stands() {
        assert_eq!(
            documents(1, 1).1,
            [Unsupported {
                keyword: "pattern".to_owned(),
                path: "$.properties.code".to_owned()
            }]
        );
    }

    #[test]
    fn an_unknown_format_and_a_distant_ref_are_listed_too() {
        let schema: Value = serde_json::json!({
            "properties": { "phone": { "type": "string", "format": "phone" }, "x": { "$ref": "other.json#/a" } },
            "required": ["phone", "x"]
        });
        let mut generator = Generator::new(&schema);
        let mut draw = Draw::new(1);
        generator.value(&schema, "$", &mut draw, 0);

        let keywords: Vec<String> = generator
            .unsupported()
            .into_iter()
            .map(|each| each.keyword)
            .collect();
        assert_eq!(keywords, ["format: phone", "$ref: other.json#/a"]);
    }

    #[test]
    fn a_ref_to_itself_stops_rather_than_loops() {
        let schema: Value = serde_json::json!({
            "type": "object", "required": ["next"], "properties": { "next": { "$ref": "#" } }
        });
        let mut generator = Generator::new(&schema);

        assert!(
            generator
                .value(&schema, "$", &mut Draw::new(1), 0)
                .is_object()
        );
    }

    /// A key that is a keyword **and** holds what that keyword holds.
    #[test]
    fn a_keyword_says_schema_by_what_it_holds() {
        use serde_json::json;
        for (key, value, says) in [
            ("$ref", json!("#/a"), true),
            ("$ref", json!(1), false),
            ("type", json!("string"), true),
            ("type", json!("user"), false),
            ("type", json!(["string", "null"]), true),
            ("type", json!(["string", "user"]), false),
            ("type", json!([]), false),
            ("type", json!([1]), false),
            ("type", json!(1), false),
            ("properties", json!({ "a": {} }), true),
            ("properties", json!({ "a": true }), true),
            ("properties", json!({ "a": 1 }), false),
            ("properties", json!([]), false),
            ("items", json!({}), true),
            ("items", json!(false), true),
            ("items", json!([{}]), false),
            ("enum", json!([1]), true),
            ("enum", json!(1), false),
            ("oneOf", json!([{}, true]), true),
            ("oneOf", json!([{}, 1]), false),
            ("oneOf", json!([]), false),
            ("required", json!(["a"]), true),
            ("required", json!([1]), false),
            ("required", json!(true), false),
            ("name", json!("string"), false),
        ] {
            assert_eq!(says_schema(key, &value), says, "{key}: {value}");
        }
    }

    fn drawn(schema: &serde_json::Value) -> Vec<Value> {
        let answer = generate(&GenerateRequest {
            source: JsonSource::Schema,
            text: schema.to_string(),
            count: 40,
            seed: Some("1".to_owned()),
        });
        match answer {
            GenerateAnswer::Generated { text, .. } => serde_json::from_str(&text).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// The type asked for, one of several when a list is; otherwise what the keywords imply.
    #[test]
    fn a_value_is_of_the_type_its_schema_says_or_implies() {
        use serde_json::json;
        let kinds = |schema: serde_json::Value| -> std::collections::BTreeSet<&'static str> {
            let of = |value: &Value| match value {
                Value::Null => "null",
                Value::Bool(_) => "boolean",
                Value::Number(_) => "number",
                Value::String(_) => "string",
                Value::Array(_) => "array",
                Value::Object(_) => "object",
            };
            drawn(&schema).iter().map(of).collect()
        };
        for (schema, expected) in [
            (json!({ "type": "boolean" }), vec!["boolean"]),
            (
                json!({ "type": ["null", "integer"] }),
                vec!["null", "number"],
            ),
            (json!({ "type": [], "minLength": 1 }), vec!["string"]),
            (json!({ "properties": { "a": true } }), vec!["object"]),
            (json!({ "items": { "type": "null" } }), vec!["array"]),
            (json!({ "minimum": 1 }), vec!["number"]),
            (json!({ "maximum": 1 }), vec!["number"]),
            (json!({ "minLength": 1 }), vec!["string"]),
            (json!({ "enum": [1, "a"] }), vec!["number", "string"]),
            (json!({ "const": null }), vec!["null"]),
            (
                json!({ "anyOf": [{ "type": "null" }, { "type": "boolean" }] }),
                vec!["boolean", "null"],
            ),
        ] {
            assert_eq!(
                kinds(schema.clone()),
                expected.into_iter().collect(),
                "{schema}"
            );
        }
    }

    /// `true` takes anything, `false` nothing.
    #[test]
    fn a_schema_that_is_a_boolean_draws_a_text_or_nothing() {
        let schema = serde_json::json!({
            "type": "object",
            "required": ["any", "none"],
            "properties": { "any": true, "none": false },
        });

        assert!(
            drawn(&schema)
                .iter()
                .all(|document| document["any"].is_string() && document["none"].is_null())
        );
    }

    #[test]
    fn a_list_is_as_long_as_its_bounds_say() {
        let lengths = |bounds: serde_json::Value| -> std::collections::BTreeSet<usize> {
            let mut schema = serde_json::json!({ "type": "array", "items": { "type": "null" } });
            schema
                .as_object_mut()
                .unwrap()
                .extend(bounds.as_object().unwrap().clone());
            drawn(&schema)
                .iter()
                .map(|list| list.as_array().unwrap().len())
                .collect()
        };

        assert_eq!(lengths(serde_json::json!({})), [1, 2, 3].into());
        assert_eq!(
            lengths(serde_json::json!({ "minItems": 2, "maxItems": 3 })),
            [2, 3].into()
        );
        assert_eq!(
            lengths(serde_json::json!({ "minItems": 4 })),
            [4, 5, 6].into()
        );
        assert_eq!(
            lengths(serde_json::json!({ "minItems": 0, "maxItems": 0 })),
            [0].into()
        );
        assert!(
            lengths(serde_json::json!({ "minItems": 1, "maxItems": 90 }))
                .iter()
                .all(|length| *length <= 11)
        );
    }

    /// No space left at its end where it was cut.
    #[test]
    fn a_text_is_as_long_as_its_bounds_say() {
        for (low, high) in [(0, 5), (30, 31), (12, 12)] {
            let schema =
                serde_json::json!({ "type": "string", "minLength": low, "maxLength": high });
            for document in drawn(&schema) {
                let text = document.as_str().unwrap();
                assert!(text.chars().count() <= high, "{text:?}");
                assert_eq!(text, text.trim_end());
            }
        }
        let long = serde_json::json!({ "type": "string", "minLength": 30 });
        assert!(
            drawn(&long)
                .iter()
                .all(|document| document.as_str().unwrap().chars().count() >= 30)
        );
    }

    #[test]
    fn a_bound_at_its_cap_is_honoured_and_not_said() {
        let unsupported = |schema: serde_json::Value| {
            let answer = generate(&GenerateRequest {
                source: JsonSource::Schema,
                text: schema.to_string(),
                count: 1,
                seed: Some("1".to_owned()),
            });
            match answer {
                GenerateAnswer::Generated { unsupported, .. } => unsupported.len(),
                other => panic!("{other:?}"),
            }
        };
        let list = |items: usize| serde_json::json!({ "type": "array", "items": { "type": "null" }, "minItems": items });
        let word = |length: usize| serde_json::json!({ "type": "string", "minLength": length });

        assert_eq!(
            (
                unsupported(list(MAX_ITEMS)),
                unsupported(list(MAX_ITEMS + 1))
            ),
            (0, 1)
        );
        assert_eq!(
            (
                unsupported(word(MAX_LENGTH)),
                unsupported(word(MAX_LENGTH + 1))
            ),
            (0, 1)
        );
    }

    /// A value past the depth is drawn as nothing rather than refused.
    #[test]
    fn a_schema_is_drawn_down_to_its_depth() {
        let nested = |levels: usize| {
            (0..levels).fold(serde_json::json!({ "const": 1 }), |inner, _| serde_json::json!({ "type": "array", "minItems": 1, "maxItems": 1, "items": inner }))
        };
        let deepest = |levels: usize| {
            let mut value = drawn(&nested(levels)).remove(0);
            while let Value::Array(mut items) = value {
                value = items.remove(0);
            }
            value
        };

        assert_eq!(deepest(MAX_DEPTH), serde_json::json!(1));
        assert_eq!(deepest(MAX_DEPTH + 1), Value::Null);
    }
}
