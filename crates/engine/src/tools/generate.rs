//! Documents shaped by a JSON Schema or by an example, and Lorem ipsum: drawn from a seed, so a
//! generation can be made again.

mod lorem;
mod schema;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use serde_json::{Number, Value};

use crate::count::saturating_u32;

pub use lorem::{LoremAnswer, LoremRequest, LoremUnit, lorem};

pub const MAX_DOCUMENTS: u32 = 100;

/// `SplitMix64`: small, fast and the same everywhere — which is all a seed asks of it. Never for
/// a secret: the passwords are drawn from the system (`random.rs`).
pub(crate) struct Draw(u64);

impl Draw {
    pub(crate) fn new(seed: u32) -> Self {
        Self(u64::from(seed))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `low..=high`; `low` when the range is empty.
    pub(crate) fn between(&mut self, low: i64, high: i64) -> i64 {
        if high <= low {
            return low;
        }
        let span = high.abs_diff(low).saturating_add(1);
        let offset = self.next() % span;
        low.saturating_add_unsigned(offset)
    }

    pub(crate) fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.between(0, i64::try_from(bound).unwrap_or(i64::MAX) - 1)).unwrap_or(0)
    }

    /// In `[0, 1)`, from the top 53 bits: every value a `f64` can hold there is as likely.
    fn unit(&mut self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let fraction = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        fraction
    }

    pub(crate) fn chance(&mut self, probability: f64) -> bool {
        self.unit() < probability
    }

    pub(crate) fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    fn real(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
}

/// FNV-1a over the text as it is written.
pub(crate) fn fnv1a(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |hash: u32, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// A seed as typed: a number is itself, any other text its hash — « recette » is a seed like `7`.
fn seed_of(text: &str) -> u32 {
    text.parse().unwrap_or_else(|_| fnv1a(text))
}

fn seed_or_draw(seed: Option<u32>) -> u32 {
    seed.unwrap_or_else(|| {
        let mut bytes = [0u8; 4];
        // Without the system's randomness, the seed is still a seed: 0 is as good as any.
        let _ = getrandom::fill(&mut bytes);
        u32::from_le_bytes(bytes)
    })
}

// --- The kinds of string both the schema and the example are made of.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextKind {
    Words,
    Email,
    Uuid,
    DateTime,
    Date,
    Uri,
    Ipv4,
    Hostname,
}

pub(crate) fn text(draw: &mut Draw, kind: TextKind, words: usize) -> String {
    match kind {
        TextKind::Words => lorem::words(draw, words.max(1), false),
        TextKind::Email => format!("{}.{}@example.com", lorem::word(draw), lorem::word(draw)),
        TextKind::Uuid => {
            let bytes: [u8; 16] = std::array::from_fn(|_| draw.next().to_le_bytes()[0]);
            uuid::Builder::from_random_bytes(bytes)
                .into_uuid()
                .hyphenated()
                .to_string()
        }
        TextKind::DateTime => instant(draw).to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        TextKind::Date => instant(draw).date_naive().to_string(),
        TextKind::Uri => format!(
            "https://example.com/{}/{}",
            lorem::word(draw),
            lorem::word(draw)
        ),
        // TEST-NET-1: an address documentation may use, reachable nowhere.
        TextKind::Ipv4 => format!("192.0.2.{}", draw.between(1, 254)),
        TextKind::Hostname => format!("{}.example.com", lorem::word(draw)),
    }
}

/// Somewhere between 2020 and 2030.
fn instant(draw: &mut Draw) -> DateTime<Utc> {
    let seconds = draw.between(1_577_836_800, 1_893_456_000);
    Utc.timestamp_opt(seconds, 0).single().unwrap_or_default()
}

fn kind_of(example: &str) -> TextKind {
    if uuid::Uuid::parse_str(example).is_ok() {
        TextKind::Uuid
    } else if DateTime::parse_from_rfc3339(example).is_ok() {
        TextKind::DateTime
    } else if NaiveDate::parse_from_str(example, "%Y-%m-%d").is_ok() {
        TextKind::Date
    } else if example.starts_with("http://") || example.starts_with("https://") {
        TextKind::Uri
    } else if example.contains('@')
        && example
            .rsplit('@')
            .next()
            .is_some_and(|domain| domain.contains('.'))
    {
        TextKind::Email
    } else if example.parse::<std::net::Ipv4Addr>().is_ok() {
        TextKind::Ipv4
    } else {
        TextKind::Words
    }
}

// --- From an example: the same shape, values of the same kind.

fn like(example: &Value, draw: &mut Draw) -> Value {
    match example {
        Value::Null => Value::Null,
        Value::Bool(_) => Value::Bool(draw.chance(0.5)),
        Value::Number(number) => like_number(number, draw),
        Value::String(text) => {
            let kind = kind_of(text);
            let mut drawn = self::text(draw, kind, text.split_whitespace().count());
            if kind == TextKind::Words && text.chars().next().is_some_and(char::is_uppercase) {
                drawn = lorem::capitalised(&drawn);
            }
            Value::String(drawn)
        }
        Value::Array(items) if items.is_empty() => Value::Array(Vec::new()),
        Value::Array(items) => {
            let low = i64::try_from(items.len())
                .unwrap_or(1)
                .saturating_sub(1)
                .max(1);
            let length = draw.between(low, low + 2);
            Value::Array(
                (0..length)
                    .map(|index| {
                        like(
                            &items[usize::try_from(index).unwrap_or(0) % items.len()],
                            draw,
                        )
                    })
                    .collect(),
            )
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), like(value, draw)))
                .collect(),
        ),
    }
}

/// Of the same sign and order of magnitude, with as many decimals.
fn like_number(number: &Number, draw: &mut Draw) -> Value {
    if let Some(integer) = number.as_i64() {
        let magnitude = integer.unsigned_abs().max(10).saturating_mul(2);
        let high = i64::try_from(magnitude).unwrap_or(i64::MAX);
        let drawn = draw.between(0, high);
        return Value::from(if integer < 0 { -drawn } else { drawn });
    }
    let value = number.as_f64().unwrap_or(0.0);
    let decimals = number
        .to_string()
        .split_once('.')
        .map_or(2, |(_, fraction)| fraction.len().min(6));
    let magnitude = value.abs().max(1.0) * 2.0;
    let scale = 10f64.powi(i32::try_from(decimals).unwrap_or(2));
    let drawn = (draw.real(0.0, magnitude) * scale).round() / scale;
    Number::from_f64(if value < 0.0 { -drawn } else { drawn }).map_or(Value::Null, Value::Number)
}

// --- The command's shape.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonSource {
    Schema,
    Example,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenerateRequest {
    pub source: JsonSource,
    pub text: String,
    pub count: u32,
    /// The same seed and the same source draw the same documents; none draws one, and says which.
    pub seed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub keyword: String,
    /// A `JSONPath` into the schema.
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenerateAnswer {
    Generated {
        text: String,
        seed: u32,
        unsupported: Vec<Unsupported>,
    },
    Unreadable {
        line: u32,
        column: u32,
    },
    /// A schema is an object, or `true`.
    NotASchema,
    /// An object, but none of what it holds is a schema's: a document to draw others like,
    /// read under the wrong switch. Nothing is generated from it.
    AnExample,
}

pub fn generate(request: &GenerateRequest) -> GenerateAnswer {
    let source: Value = match serde_json::from_str(&request.text) {
        Ok(value) => value,
        Err(error) => {
            return GenerateAnswer::Unreadable {
                line: saturating_u32(error.line()),
                column: saturating_u32(error.column()),
            };
        }
    };
    let seed = seed_or_draw(
        request
            .seed
            .as_deref()
            .map(str::trim)
            .filter(|seed| !seed.is_empty())
            .map(seed_of),
    );
    let mut draw = Draw::new(seed);
    let count = request.count.clamp(1, MAX_DOCUMENTS);

    let (documents, unsupported) = match request.source {
        JsonSource::Example => (
            (0..count)
                .map(|_| like(&source, &mut draw))
                .collect::<Vec<_>>(),
            Vec::new(),
        ),
        JsonSource::Schema => {
            match &source {
                Value::Object(map) if !schema::reads_as_a_schema(map) => {
                    return GenerateAnswer::AnExample;
                }
                Value::Object(_) | Value::Bool(true) => {}
                _ => return GenerateAnswer::NotASchema,
            }
            let mut generator = schema::Generator::new(&source);
            let documents = (0..count)
                .map(|_| generator.value(&source, "$", &mut draw, 0))
                .collect();
            (documents, generator.unsupported())
        }
    };

    let value = if count == 1 {
        documents.into_iter().next().unwrap_or(Value::Null)
    } else {
        Value::Array(documents)
    };
    GenerateAnswer::Generated {
        text: serde_json::to_string_pretty(&value).unwrap_or_default(),
        seed,
        unsupported,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;

    fn generated(
        source: JsonSource,
        text: &str,
        count: u32,
        seed: u32,
    ) -> (Value, Vec<Unsupported>) {
        match generate(&GenerateRequest {
            source,
            text: text.to_owned(),
            count,
            seed: Some(seed.to_string()),
        }) {
            GenerateAnswer::Generated {
                text, unsupported, ..
            } => (serde_json::from_str(&text).unwrap(), unsupported),
            other => panic!("{other:?}"),
        }
    }

    fn answered(source: JsonSource, text: &str) -> GenerateAnswer {
        generate(&GenerateRequest {
            source,
            text: text.to_owned(),
            count: 3,
            seed: Some("1".to_owned()),
        })
    }

    /// The sample document, with « Schéma » chosen above it, answered three strings of lorem
    /// ipsum and a warning about `createdAt`, `email`, `id`…
    #[test]
    fn an_example_read_as_a_schema_is_said_to_be_one_and_draws_nothing() {
        for example in [
            r#"{"id":"0b1c2d3e","email":"ada@example.com","name":"Ada","createdAt":"2026-01-15T09:30:00Z","tags":["admin"],"score":42}"#,
            // Fields a document may well be called, holding what no keyword holds.
            r#"{"type":"user","id":7}"#,
            r#"{"items":[{"id":1},{"id":2}],"total":2}"#,
            r#"{"required":true,"format":"A4","pages":3}"#,
            r#"{"properties":{"colour":"red"},"name":"box"}"#,
            r#"{"title":"A post","description":"Its line","author":"Ada"}"#,
        ] {
            assert_eq!(
                answered(JsonSource::Schema, example),
                GenerateAnswer::AnExample,
                "{example}"
            );
            // Under its own switch it is drawn from.
            assert!(matches!(
                answered(JsonSource::Example, example),
                GenerateAnswer::Generated { .. }
            ));
        }
    }

    #[test]
    fn a_schema_is_read_as_one_by_a_keyword_that_holds_what_it_should_or_by_nothing_else() {
        for schema in [
            "{}",
            "true",
            r#"{"type":"string"}"#,
            r#"{"type":["string","null"]}"#,
            r#"{"properties":{}}"#,
            r##"{"$ref":"#/$defs/a","$defs":{"a":{"type":"integer"}}}"##,
            r#"{"enum":["a","b"]}"#,
            r#"{"items":{"type":"number"}}"#,
            r#"{"oneOf":[{"type":"string"},{"type":"null"}]}"#,
            r#"{"required":["id"]}"#,
            // Only the vocabulary, drawn from or not.
            r#"{"minimum":1,"maximum":5}"#,
            r#"{"title":"A user","description":"As the API answers it"}"#,
            r#"{"pattern":"^[a-z]+$"}"#,
            // One keyword that says schema, among words that are none: listed, not refused.
            r#"{"type":"object","properties":{"id":{"type":"integer"}},"x-internal":true}"#,
        ] {
            assert!(
                matches!(
                    answered(JsonSource::Schema, schema),
                    GenerateAnswer::Generated { .. }
                ),
                "{schema}"
            );
        }
        assert_eq!(
            answered(JsonSource::Schema, "[1, 2]"),
            GenerateAnswer::NotASchema
        );
    }

    /// The warning is deserved here, and names the keyword with the place it stands at.
    #[test]
    fn a_real_schema_with_a_keyword_it_does_not_draw_from_still_generates_and_names_it() {
        let schema = r#"{
            "type": "object",
            "properties": {
                "meta": { "type": "object", "patternProperties": { "^x-": { "type": "string" } } }
            }
        }"#;

        let (_, unsupported) = generated(JsonSource::Schema, schema, 1, 3);

        assert_eq!(
            unsupported,
            [Unsupported {
                keyword: "patternProperties".to_owned(),
                path: "$.properties.meta".to_owned(),
            }]
        );
    }

    #[test]
    fn a_seed_draws_the_same_documents_again() {
        let example = r#"{"id":"9b2f6c1e-3d4a-4f8b-9e2c-7a1d5b6c8e90","n":3}"#;

        assert_eq!(
            generated(JsonSource::Example, example, 3, 7),
            generated(JsonSource::Example, example, 3, 7)
        );
        assert_ne!(
            generated(JsonSource::Example, example, 3, 7),
            generated(JsonSource::Example, example, 3, 8)
        );
    }

    #[test]
    fn a_word_is_a_seed_and_a_number_is_itself() {
        let example = r#"{"id":"9b2f6c1e-3d4a-4f8b-9e2c-7a1d5b6c8e90","n":3}"#;
        let drawn = |seed: &str| {
            generate(&GenerateRequest {
                source: JsonSource::Example,
                text: example.to_owned(),
                count: 3,
                seed: Some(seed.to_owned()),
            })
        };
        let GenerateAnswer::Generated { seed, text, .. } = drawn(" recette ") else {
            panic!()
        };

        assert_eq!(seed, fnv1a("recette"));
        assert_eq!(drawn("recette"), drawn(" recette "));
        assert_ne!(drawn("recette"), drawn("Recette"));
        assert_eq!(
            text,
            serde_json::to_string_pretty(&generated(JsonSource::Example, example, 3, seed).0)
                .unwrap()
        );
        assert_eq!(drawn("7"), drawn(&7.to_string()));
        assert!(matches!(
            drawn("7"),
            GenerateAnswer::Generated { seed: 7, .. }
        ));
    }

    #[test]
    fn no_seed_draws_one_and_says_which() {
        let answer = generate(&GenerateRequest {
            source: JsonSource::Example,
            text: "{\"a\":1}".to_owned(),
            count: 1,
            seed: None,
        });
        let GenerateAnswer::Generated { seed, text, .. } = answer else {
            panic!()
        };

        assert_eq!(
            generated(JsonSource::Example, "{\"a\":1}", 1, seed).0,
            serde_json::from_str::<Value>(&text).unwrap()
        );
    }

    /// GEN-03: the keys of the template, in its order, never sorted.
    #[test]
    fn a_document_keeps_the_key_order_of_its_template() {
        let template = r#"{ "id": "9b2f6c1e-3d4a-4f8b-9e2c-7a1d5b6c8e90", "email": "ana@exemple.fr", "montant": 49.9, "payee": true, "creeeLe": "2026-09-29T14:03:12Z" }"#;

        let (value, _) = generated(JsonSource::Example, template, 2, 7);

        for document in value.as_array().unwrap() {
            assert_eq!(
                document.as_object().unwrap().keys().collect::<Vec<_>>(),
                ["id", "email", "montant", "payee", "creeeLe"]
            );
        }
    }

    #[test]
    fn an_example_keeps_its_shape_and_the_kinds_of_its_values() {
        let example = r#"{
            "id": "9b2f6c1e-3d4a-4f8b-9e2c-7a1d5b6c8e90",
            "email": "ana@exemple.fr",
            "created": "2026-09-29T10:00:00Z",
            "day": "2026-09-29",
            "site": "https://exemple.fr",
            "name": "Ana Duval",
            "amount": 49.9,
            "count": 3,
            "paid": true,
            "note": null,
            "lines": [{ "sku": "A", "quantity": 1 }]
        }"#;

        let (value, _) = generated(JsonSource::Example, example, 1, 42);
        let object = value.as_object().unwrap();
        assert_eq!(
            object.keys().collect::<Vec<_>>(),
            serde_json::from_str::<Map<String, Value>>(example)
                .unwrap()
                .keys()
                .collect::<Vec<_>>()
        );
        assert!(uuid::Uuid::parse_str(object["id"].as_str().unwrap()).is_ok());
        assert!(object["email"].as_str().unwrap().contains('@'));
        assert!(DateTime::parse_from_rfc3339(object["created"].as_str().unwrap()).is_ok());
        assert!(NaiveDate::parse_from_str(object["day"].as_str().unwrap(), "%Y-%m-%d").is_ok());
        assert!(object["site"].as_str().unwrap().starts_with("https://"));
        assert!(
            object["name"]
                .as_str()
                .unwrap()
                .chars()
                .next()
                .unwrap()
                .is_uppercase()
        );
        assert!(
            object["amount"].is_f64() && object["count"].is_i64() && object["paid"].is_boolean()
        );
        assert!(object["note"].is_null());
        assert!(
            object["lines"]
                .as_array()
                .unwrap()
                .iter()
                .all(|line| line["quantity"].is_i64())
        );
    }

    #[test]
    fn several_documents_come_as_a_list() {
        let (value, _) = generated(JsonSource::Example, "{\"a\":1}", 4, 1);

        assert_eq!(value.as_array().unwrap().len(), 4);
    }

    #[test]
    fn what_does_not_parse_says_where_and_what_is_no_schema_says_so() {
        assert_eq!(
            generate(&GenerateRequest {
                source: JsonSource::Schema,
                text: "{\n  \"a\": ,\n}".to_owned(),
                count: 1,
                seed: Some("1".to_owned())
            }),
            GenerateAnswer::Unreadable { line: 2, column: 8 }
        );
        assert_eq!(
            generate(&GenerateRequest {
                source: JsonSource::Schema,
                text: "[1]".to_owned(),
                count: 1,
                seed: Some("1".to_owned())
            }),
            GenerateAnswer::NotASchema
        );
    }

    /// `SplitMix64`'s published sequence: what a seed drew yesterday, it draws tomorrow.
    #[test]
    fn a_seed_s_sequence_is_split_mix_64_s() {
        let mut draw = Draw::new(1_234_567);

        let drawn = [draw.next(), draw.next(), draw.next()];

        assert_eq!(
            drawn,
            [
                6_457_827_717_110_365_317,
                3_203_168_211_198_807_973,
                9_817_491_932_198_370_423
            ]
        );
    }

    #[test]
    fn a_draw_stays_within_its_range_and_reaches_both_ends() {
        let mut draw = Draw::new(1);
        let drawn: std::collections::BTreeSet<i64> =
            (0..200).map(|_| draw.between(-1, 1)).collect();

        assert_eq!(drawn, [-1, 0, 1].into());
        assert_eq!((draw.between(5, 5), draw.between(5, 1)), (5, 5));
        assert!(!draw.chance(0.0) && draw.chance(1.0));
    }

    /// FNV-1a's published value.
    #[test]
    fn a_word_s_seed_is_its_hash() {
        assert_eq!(
            (fnv1a(""), fnv1a("a"), seed_of("7"), seed_of("a")),
            (0x811c_9dc5, 0xe40c_292c, 7, 0xe40c_292c)
        );
    }

    #[test]
    fn a_text_is_of_the_kind_it_reads_as() {
        for (example, kind) in [
            ("01922b6e-4b30-7cc4-9a5c-6f2d8e1b3a77", TextKind::Uuid),
            ("2026-01-02T03:04:05Z", TextKind::DateTime),
            ("2026-01-02", TextKind::Date),
            ("http://a", TextKind::Uri),
            ("https://a", TextKind::Uri),
            ("ftp://a", TextKind::Words),
            ("ada@exemple.fr", TextKind::Email),
            ("ada@exemple", TextKind::Words),
            ("exemple.fr", TextKind::Words),
            ("10.0.0.1", TextKind::Ipv4),
            ("10.0.0.256", TextKind::Words),
            ("", TextKind::Words),
        ] {
            assert_eq!(kind_of(example), kind, "{example}");
        }
    }

    fn drawn_like(example: &Value) -> Vec<Value> {
        (0..40)
            .map(|seed| like(example, &mut Draw::new(seed)))
            .collect()
    }

    /// A list of about as many items, never none; an empty one stays so.
    #[test]
    fn a_list_drawn_is_about_as_long() {
        let lengths = |items: usize| -> std::collections::BTreeSet<usize> {
            let example = Value::from(vec![1; items]);
            drawn_like(&example)
                .iter()
                .map(|drawn| drawn.as_array().unwrap().len())
                .collect()
        };

        assert_eq!(lengths(0), [0].into());
        assert_eq!(lengths(1), [1, 2, 3].into());
        assert_eq!(lengths(4), [3, 4, 5].into());
    }

    /// Of the same sign, and no more than twice as large — ten at least.
    #[test]
    fn a_number_drawn_is_of_the_same_sign_and_size() {
        let range = |example: Value| {
            let drawn: Vec<f64> = drawn_like(&example)
                .iter()
                .map(|value| value.as_f64().unwrap())
                .collect();
            (
                drawn.iter().copied().fold(f64::MAX, f64::min),
                drawn.iter().copied().fold(f64::MIN, f64::max),
            )
        };
        for (example, low, high) in [
            (Value::from(100), 0.0, 200.0),
            (Value::from(-100), -200.0, 0.0),
            (Value::from(0), 0.0, 20.0),
            (Value::from(1.5), 0.0, 3.0),
            (Value::from(-1.5), -3.0, 0.0),
            (Value::from(0.0), 0.0, 2.0),
        ] {
            let (least, most) = range(example.clone());
            assert!(
                least >= low && most <= high && least < most,
                "{example}: {least}..{most}"
            );
        }
    }

    #[test]
    fn both_booleans_are_drawn_and_a_capital_is_kept() {
        let drawn = drawn_like(&Value::Bool(true));
        assert!(drawn.contains(&Value::Bool(true)) && drawn.contains(&Value::Bool(false)));

        let capitals = |text: &str| {
            drawn_like(&Value::from(text))
                .iter()
                .filter(|drawn| drawn.as_str().unwrap().starts_with(char::is_uppercase))
                .count()
        };
        assert_eq!(
            (
                capitals("Two words"),
                capitals("two words"),
                capitals("ADA@exemple.fr")
            ),
            (40, 0, 0)
        );
    }
}
