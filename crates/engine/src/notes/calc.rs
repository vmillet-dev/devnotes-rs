//! A Calcul note: a sheet of lines, each computed as it is typed — variables, units, dates,
//! percentages, totals. The results are never stored: they are computed when the sheet is
//! read, here, and the front writes them in the language on screen.

mod eval;
mod lexer;
mod maths;
mod summary;
pub mod units;
pub mod words;

use std::collections::HashMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

pub use summary::{CalcSummary, summary};

use eval::{Context, Notation, Parser, Quantity, Shown, Value};
use lexer::{Tok, Token};
use units::{Css, Dim, Dimension, UnitId};
use words::CalcWord;

/// One unit, or one over another: `€/h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalcUnit {
    pub unit: UnitId,
    pub per: Option<UnitId>,
}

/// Exact decimals as text: a float would round them before the front decides how to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CalcValue {
    Number {
        value: String,
        unit: Option<CalcUnit>,
    },
    /// `value` in percent: `25` for 25 %. `signed` for a change, written `+25 %`.
    Percent {
        value: String,
        signed: bool,
    },
    Date {
        date: NaiveDate,
    },
    /// A duration in a unit and the next one down: `6 sem 3 j`.
    Span {
        parts: Vec<SpanPart>,
    },
    /// `255 en hex`: the digits `FF` in base 16, the front writing `0x` before them.
    Base {
        digits: String,
        radix: u32,
        negative: bool,
    },
    /// `5300 en sci`: `5.3` times ten to the 3.
    Scientific {
        mantissa: String,
        exponent: i32,
    },
    /// `2/10 en fraction`: `1/5`, reduced.
    Fraction {
        numerator: String,
        denominator: String,
        negative: bool,
    },
    /// `20/5 en multiple`: `×4`.
    Multiplier {
        value: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpanPart {
    pub value: String,
    pub unit: UnitId,
}

/// Why a line has no result. It stays on its line: the others go on computing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CalcError {
    /// In UTF-16 units from the start of the line.
    Unreadable {
        at: u32,
    },
    UnknownName {
        name: String,
    },
    /// `en = 5`: a word of the grammar is no name.
    Reserved {
        word: String,
    },
    /// `distance + 3 Go`: a data size is no length.
    Mismatch {
        expected: Dimension,
        found: Dimension,
        unit: Option<CalcUnit>,
    },
    /// ⚠️ No rate is fetched: the sheet works offline, and euros stay euros.
    Currency,
    NotConvertible {
        from: Dimension,
        to: Option<CalcUnit>,
    },
    DivisionByZero,
    /// `total` with nothing to add up above it in the block.
    NothingAbove,
    /// `préc` with no line above that gave a result.
    NoPrevious,
    /// A date moved by something other than whole days, months or years.
    DateShift,
    /// An even root of a negative number.
    NegativeRoot,
    /// A logarithm of zero or less, or in a base of one or less.
    LogDomain,
    /// A base or a bitwise operation on a fraction.
    NotWhole,
    /// `ppi = 0`: a setting is above zero.
    NotPositive,
    /// `à 7`: a yearly rate is a percentage.
    RateExpected,
    Overflow,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalcLine {
    /// Ends a block, as a heading does.
    Blank,
    Heading {
        title: String,
    },
    Comment,
    /// Words with no number in them: a sentence, not a mistake.
    Text,
    Value {
        value: CalcValue,
        /// The variable the line names, `prix` in `prix = 120 €`.
        name: Option<String>,
        /// `total` or `moyenne`: drawn with a rule above, a ledger's own convention.
        aggregate: bool,
        dimension: Dimension,
        /// The decimal places the line asked for (`à 5 chiffres`), over the sheet's setting.
        places: Option<u8>,
    },
    Error {
        error: CalcError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Number,
    Unit,
    Operator,
    Keyword,
    Name,
    Date,
    Comment,
    Heading,
    Error,
}

/// What the editor colours, in UTF-16 units from the start of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalcSpan {
    pub start: u32,
    pub end: u32,
    pub kind: TokenKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalcRow {
    pub line: CalcLine,
    pub spans: Vec<CalcSpan>,
    /// What `en` or `à` was asked to convert: the editor proposes the units of that kind.
    pub converting: Option<Dimension>,
}

/// A name, the line it was given on, its value there and the lines that read it before it
/// was given another. Zero-based lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalcVariable {
    pub name: String,
    pub line: u32,
    pub value: CalcValue,
    pub uses: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalcSheet {
    pub rows: Vec<CalcRow>,
    pub variables: Vec<CalcVariable>,
}

/// One of the last lines a card shows: what was written, and what it gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalcCardLine {
    pub expression: String,
    pub value: CalcValue,
    pub aggregate: bool,
    pub places: Option<u8>,
}

/// How many a card shows: often the conclusion of the sheet.
pub const CARD_LINES: usize = 4;

/// The last figures of a quotient carried through more operations are noise: `12 pt en px` is
/// 16, not 15,999…. Twenty-five figures stay, past what any display shows.
fn tidy(decimal: Decimal) -> Decimal {
    let whole = decimal.trunc().abs();
    let figures = if whole.is_zero() {
        0
    } else {
        u32::try_from(whole.to_string().len()).unwrap_or(28)
    };
    let places = 25_u32.saturating_sub(figures);
    if decimal.scale() > places {
        decimal.round_dp(places)
    } else {
        decimal
    }
}

fn text(decimal: Decimal) -> String {
    tidy(decimal).normalize().to_string()
}

fn utf16(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}

struct Units {
    table: Vec<units::UnitDef>,
    symbols: HashMap<&'static str, usize>,
    factors: HashMap<UnitId, (Decimal, Dim)>,
}

impl Units {
    fn new() -> Self {
        let table = units::table();
        let symbols = table
            .iter()
            .enumerate()
            .flat_map(|(index, unit)| unit.symbols.iter().map(move |symbol| (*symbol, index)))
            .collect();
        let factors = table
            .iter()
            .map(|unit| (unit.id, (unit.factor, unit.dim)))
            .collect();
        Self {
            table,
            symbols,
            factors,
        }
    }

    /// Base units in one, as above over below: a pixel's and an `em`'s size follow the sheet's
    /// settings.
    fn unit(&self, unit: UnitId, css: &Css) -> Option<(Decimal, Decimal, Dim)> {
        let &(factor, dim) = self.factors.get(&unit)?;
        let (above, below) = css.factor(unit).unwrap_or((factor, Decimal::ONE));
        Some((above, below, dim))
    }

    /// Base units in one, as above over below, and what it measures.
    fn factor(&self, shown: Shown, css: &Css) -> Option<(Decimal, Decimal, Dim)> {
        match shown {
            Shown::One(unit) => self.unit(unit, css),
            Shown::Per(above, below) => {
                let (top, top_below, top_dim) = self.unit(above, css)?;
                let (bottom, bottom_below, bottom_dim) = self.unit(below, css)?;
                Some((
                    top.checked_mul(bottom_below)?,
                    top_below.checked_mul(bottom)?,
                    top_dim.over(bottom_dim),
                ))
            }
        }
    }

    /// A duration nobody named is shown in the largest unit it fills.
    fn natural(&self, quantity: &Quantity) -> Option<Shown> {
        if quantity.dim != Dim::TIME {
            return None;
        }
        let amount = quantity.amount.abs();
        let unit = [UnitId::Day, UnitId::Hour, UnitId::Minute, UnitId::Second]
            .into_iter()
            .find(|unit| {
                self.factors
                    .get(unit)
                    .is_some_and(|(factor, _)| amount >= *factor)
            })
            .unwrap_or(UnitId::Millisecond);
        Some(Shown::One(unit))
    }

    fn show(&self, value: &Value, css: &Css) -> Result<CalcValue, CalcError> {
        let quantity = match value {
            Value::Percent { ratio, signed } => {
                return Ok(CalcValue::Percent {
                    value: text(ratio * Decimal::ONE_HUNDRED),
                    signed: *signed,
                });
            }
            Value::Date(date) => return Ok(CalcValue::Date { date: *date }),
            Value::Quantity(quantity) => quantity,
        };
        if quantity.dim.is_none() {
            return Ok(CalcValue::Number {
                value: text(quantity.amount),
                unit: None,
            });
        }
        let fits = |shown: &Shown| {
            self.factor(*shown, css)
                .is_some_and(|(_, _, dim)| dim == quantity.dim)
        };
        let shown = quantity
            .unit
            .filter(fits)
            .or_else(|| self.natural(quantity))
            .ok_or(CalcError::Unsupported)?;
        if quantity.dim.has_temperature() {
            return Ok(CalcValue::Number {
                value: text(quantity.amount),
                unit: Some(shown.calc_unit()),
            });
        }
        let (above, below, _) = self.factor(shown, css).ok_or(CalcError::Unsupported)?;
        let value = quantity
            .amount
            .checked_mul(below)
            .and_then(|product| product.checked_div(above))
            .ok_or(CalcError::Overflow)?;
        let factor = above;
        if quantity.spans
            && let Shown::One(unit) = shown
            && let Some(span) = self.span(quantity.amount, value, factor, unit)
        {
            return Ok(span);
        }
        Ok(CalcValue::Number {
            value: text(value),
            unit: Some(shown.calc_unit()),
        })
    }

    /// `45 jours en sem` is `6 sem 3 j`: the whole weeks, and what is left in whole days.
    fn span(
        &self,
        amount: Decimal,
        value: Decimal,
        factor: Decimal,
        unit: UnitId,
    ) -> Option<CalcValue> {
        let smaller = match unit {
            UnitId::Week => UnitId::Day,
            UnitId::Day => UnitId::Hour,
            UnitId::Hour => UnitId::Minute,
            UnitId::Minute => UnitId::Second,
            _ => return None,
        };
        if value.fract().is_zero() || value.is_sign_negative() {
            return None;
        }
        let whole = value.trunc();
        let (small, _) = self.factors.get(&smaller)?;
        let rest = (amount - whole * factor).checked_div(*small)?;
        rest.fract().is_zero().then(|| CalcValue::Span {
            parts: vec![
                SpanPart {
                    value: text(whole),
                    unit,
                },
                SpanPart {
                    value: text(rest),
                    unit: smaller,
                },
            ],
        })
    }
}

fn spans_of(tokens: &[Token], kinds: &[Option<TokenKind>]) -> Vec<CalcSpan> {
    tokens
        .iter()
        .zip(kinds)
        .filter_map(|(token, kind)| {
            kind.map(|kind| CalcSpan {
                start: token.start,
                end: token.end,
                kind,
            })
        })
        .collect()
}

/// The span of a comment written after an expression, from its `//` to the end.
fn trailing_comment(line: &str) -> Option<CalcSpan> {
    let at = line.find("//")?;
    Some(CalcSpan {
        start: utf16(&line[..at]),
        end: utf16(line),
        kind: TokenKind::Comment,
    })
}

fn row(line: CalcLine, spans: Vec<CalcSpan>) -> CalcRow {
    CalcRow {
        line,
        spans,
        converting: None,
    }
}

/// What the sheet knows so far, line after line.
struct Walk {
    today: NaiveDate,
    units: Units,
    variables: HashMap<String, Value>,
    definitions: Vec<CalcVariable>,
    /// The definition of each name in effect: the one its uses are counted on.
    current: HashMap<String, usize>,
    block: Vec<Quantity>,
    previous: Option<Value>,
    css: Css,
}

/// `255 en hex`, `5300 en sci`: a plain number written as the line asked.
fn notated(
    value: &Value,
    shown: CalcValue,
    notation: Option<Notation>,
) -> Result<CalcValue, CalcError> {
    let (Some(notation), Value::Quantity(quantity)) = (notation, value) else {
        return Ok(shown);
    };
    if !quantity.dim.is_none() {
        return Ok(shown);
    }
    Ok(match notation {
        Notation::Base(radix) => {
            let (negative, digits) = maths::digits(quantity.amount, radix)?;
            CalcValue::Base {
                digits,
                radix,
                negative,
            }
        }
        Notation::Scientific => {
            let (mantissa, exponent) = maths::scientific(tidy(quantity.amount));
            CalcValue::Scientific { mantissa, exponent }
        }
        Notation::Fraction => {
            let (negative, numerator, denominator) = maths::fraction(tidy(quantity.amount));
            CalcValue::Fraction {
                numerator: numerator.to_string(),
                denominator: denominator.to_string(),
                negative,
            }
        }
        Notation::Multiplier => CalcValue::Multiplier {
            value: text(quantity.amount),
        },
        Notation::Decimal => shown,
    })
}

/// `Prix : 11 € + 34,45 €`: the words before a colon name the line, and are read past.
fn label_end(tokens: &[Token]) -> Option<usize> {
    if !matches!(tokens.first()?.tok, Tok::Word(_)) {
        return None;
    }
    let colon = tokens
        .iter()
        .position(|token| token.tok == Tok::Other(':'))?;
    tokens[..colon]
        .iter()
        .all(|token| token.tok != Tok::Symbol('='))
        .then_some(colon + 1)
}

/// The line after its label, the name it gives and the expression.
struct Head<'t> {
    tokens: &'t [Token],
    name: Option<String>,
    body: &'t [Token],
}

/// What a line opens on: a label read past, then a name and its `=`; a reserved word as the
/// name is the line's error.
fn head<'t>(tokens: &'t [Token], spans: &mut Vec<CalcSpan>) -> Result<Head<'t>, CalcRow> {
    let tokens = match label_end(tokens) {
        Some(end) => {
            spans.push(CalcSpan {
                start: tokens[0].start,
                end: tokens[end - 1].end,
                kind: TokenKind::Comment,
            });
            &tokens[end..]
        }
        None => tokens,
    };
    match tokens {
        [
            Token {
                tok: Tok::Word(word),
                start,
                end,
                ..
            },
            Token {
                tok: Tok::Symbol('='),
                ..
            },
            ..,
        ] => {
            if words::reserved(word) {
                spans.push(CalcSpan {
                    start: *start,
                    end: *end,
                    kind: TokenKind::Error,
                });
                let error = CalcError::Reserved { word: word.clone() };
                return Err(row(CalcLine::Error { error }, std::mem::take(spans)));
            }
            Ok(Head {
                tokens,
                name: Some(word.clone()),
                body: &tokens[2..],
            })
        }
        _ => Ok(Head {
            tokens,
            name: None,
            body: tokens,
        }),
    }
}

impl Walk {
    fn line(&mut self, index: u32, line: &str) -> CalcRow {
        let trimmed = line.trim();
        let whole = |kind| {
            vec![CalcSpan {
                start: 0,
                end: utf16(line),
                kind,
            }]
        };
        if trimmed.is_empty() {
            self.block.clear();
            return row(CalcLine::Blank, Vec::new());
        }
        if let Some(title) = trimmed.strip_prefix('#') {
            self.block.clear();
            let title = title.trim().to_string();
            return row(CalcLine::Heading { title }, whole(TokenKind::Heading));
        }
        if trimmed.starts_with("//") {
            return row(CalcLine::Comment, whole(TokenKind::Comment));
        }
        self.expression(index, line, &lexer::tokens(line))
    }

    fn expression(&mut self, index: u32, line: &str, tokens: &[Token]) -> CalcRow {
        let mut spans = Vec::new();
        let Head { tokens, name, body } = match head(tokens, &mut spans) {
            Ok(head) => head,
            Err(row) => return row,
        };

        let context = Context {
            today: self.today,
            units: &self.units.table,
            symbols: &self.units.symbols,
            variables: &self.variables,
            block: &self.block,
            previous: self.previous.as_ref(),
            css: self.css,
        };
        let end = utf16(lexer::without_comment(line).trim_end());
        let mut parser = Parser::new(&context, body, end);
        let mut result = parser.whole();
        let setting = name.as_deref().and_then(words::setting);
        if name.is_some() {
            spans.push(CalcSpan {
                start: tokens[0].start,
                end: tokens[0].end,
                kind: if setting.is_some() {
                    TokenKind::Keyword
                } else {
                    TokenKind::Name
                },
            });
            spans.push(CalcSpan {
                start: tokens[1].start,
                end: tokens[1].end,
                kind: TokenKind::Operator,
            });
        }
        spans.extend(spans_of(body, &parser.kinds));
        spans.extend(trailing_comment(line));
        let (used, converting, aggregate, notation, places) = (
            parser.used,
            parser.converting,
            parser.aggregate,
            parser.notation,
            parser.places.and_then(|places| u8::try_from(places).ok()),
        );
        if let (Some(setting), Ok(value)) = (setting, &result) {
            result = self.set(setting, value);
        }

        for used_name in &used {
            if let Some(&definition) = self.current.get(used_name)
                && self.definitions[definition].uses.last() != Some(&index)
            {
                self.definitions[definition].uses.push(index);
            }
        }

        let css = self.css;
        let line = match result.and_then(|value| {
            let shown = self.units.show(&value, &css)?;
            notated(&value, shown, notation).map(|shown| (value, shown))
        }) {
            Ok((value, shown)) => self.value(index, name, value, shown, (aggregate, places)),
            Err(error) => {
                let sentence = name.is_none()
                    && used.is_empty()
                    && !tokens
                        .iter()
                        .any(|token| matches!(token.tok, Tok::Number(_) | Tok::Date(_)))
                    && matches!(
                        error,
                        CalcError::Unreadable { .. } | CalcError::UnknownName { .. }
                    );
                if sentence {
                    spans.retain(|span| span.kind == TokenKind::Comment);
                    CalcLine::Text
                } else {
                    CalcLine::Error { error }
                }
            }
        };
        CalcRow {
            line,
            spans,
            converting,
        }
    }

    /// `ppi = 326`, `em = 20 px`: the sheet's setting from this line down. A size in pixels
    /// may be written bare.
    fn set(&mut self, setting: CalcWord, value: &Value) -> Result<Value, CalcError> {
        let (inch, ppi) = self.css.factor(UnitId::Pixel).ok_or(CalcError::Overflow)?;
        let pixels = match value {
            Value::Quantity(quantity) if quantity.dim.is_none() => quantity.amount,
            Value::Quantity(quantity)
                if quantity.dim == Dim::LENGTH && setting != CalcWord::Ppi =>
            {
                quantity
                    .amount
                    .checked_mul(ppi)
                    .and_then(|product| product.checked_div(inch))
                    .ok_or(CalcError::Overflow)?
            }
            other => {
                return Err(CalcError::Mismatch {
                    expected: Dimension::Number,
                    found: other.dimension(),
                    unit: None,
                });
            }
        };
        if pixels <= Decimal::ZERO {
            return Err(CalcError::NotPositive);
        }
        let pixels = tidy(pixels);
        match setting {
            CalcWord::Ppi => {
                self.css.ppi = pixels;
                return Ok(Value::Quantity(Quantity {
                    amount: pixels,
                    dim: Dim::NONE,
                    unit: None,
                    spans: false,
                }));
            }
            CalcWord::Em => self.css.em = pixels,
            _ => self.css.rem = pixels,
        }
        Ok(Value::Quantity(Quantity {
            amount: pixels
                .checked_mul(inch)
                .and_then(|product| product.checked_div(ppi))
                .ok_or(CalcError::Overflow)?,
            dim: Dim::LENGTH,
            unit: Some(Shown::One(UnitId::Pixel)),
            spans: false,
        }))
    }

    fn value(
        &mut self,
        index: u32,
        name: Option<String>,
        value: Value,
        shown: CalcValue,
        (aggregate, places): (bool, Option<u8>),
    ) -> CalcLine {
        let dimension = value.dimension();
        // `ppi = 326` sets the sheet: no name, nothing for `total` or `préc` to read.
        if name
            .as_deref()
            .is_some_and(|name| words::setting(name).is_some())
        {
            return CalcLine::Value {
                value: shown,
                name,
                aggregate,
                dimension,
                places,
            };
        }
        if let Some(name) = &name {
            self.current.insert(name.clone(), self.definitions.len());
            self.definitions.push(CalcVariable {
                name: name.clone(),
                line: index,
                value: shown.clone(),
                uses: Vec::new(),
            });
            self.variables.insert(name.clone(), value.clone());
        }
        self.previous = Some(value.clone());
        if !aggregate && let Value::Quantity(quantity) = value {
            self.block.push(quantity);
        }
        CalcLine::Value {
            value: shown,
            name,
            aggregate,
            dimension,
            places,
        }
    }
}

/// The whole sheet, top to bottom: a variable takes the value it was last given above,
/// and `total` reads the block it is in. `today` is the local day, as the notes' sections use.
pub fn evaluate(sheet: &str, today: NaiveDate) -> CalcSheet {
    let mut walk = Walk {
        today,
        units: Units::new(),
        variables: HashMap::new(),
        definitions: Vec::new(),
        current: HashMap::new(),
        block: Vec::new(),
        previous: None,
        css: Css::default(),
    };
    let rows = sheet
        .split('\n')
        .enumerate()
        .map(|(index, raw)| {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            walk.line(u32::try_from(index).unwrap_or(u32::MAX), line)
        })
        .collect();

    CalcSheet {
        rows,
        variables: walk.definitions,
    }
}

/// The last lines that gave something, the way a card shows the end of a sheet.
pub fn card_lines(sheet: &str, today: NaiveDate) -> Vec<CalcCardLine> {
    let lines: Vec<&str> = sheet.split('\n').collect();
    let mut found: Vec<CalcCardLine> = evaluate(sheet, today)
        .rows
        .into_iter()
        .zip(&lines)
        .filter_map(|(row, line)| match row.line {
            CalcLine::Value {
                value,
                aggregate,
                places,
                ..
            } => Some(CalcCardLine {
                expression: lexer::without_comment(line).trim().to_string(),
                value,
                aggregate,
                places,
            }),
            _ => None,
        })
        .collect();
    let skip = found.len().saturating_sub(CARD_LINES);
    found.drain(..skip);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 7, 25).expect("a day")
    }

    /// A row as one short text: `12.5 Euro`, `25 %`, `error: DivisionByZero`.
    fn written(line: &CalcLine) -> String {
        match line {
            CalcLine::Blank => "blank".into(),
            CalcLine::Heading { title } => format!("# {title}"),
            CalcLine::Comment => "comment".into(),
            CalcLine::Text => "text".into(),
            CalcLine::Error { error } => format!("error: {error:?}"),
            CalcLine::Value { value, .. } => value_text(value),
        }
    }

    fn unit_text(unit: CalcUnit) -> String {
        match unit.per {
            Some(per) => format!("{:?}/{per:?}", unit.unit),
            None => format!("{:?}", unit.unit),
        }
    }

    fn value_text(value: &CalcValue) -> String {
        match value {
            CalcValue::Number { value, unit: None } => value.clone(),
            CalcValue::Number {
                value,
                unit: Some(unit),
            } => format!("{value} {}", unit_text(*unit)),
            CalcValue::Percent { value, signed } => {
                format!("{}{value} %", if *signed { "change " } else { "" })
            }
            CalcValue::Date { date } => date.to_string(),
            CalcValue::Span { parts } => parts
                .iter()
                .map(|part| format!("{} {:?}", part.value, part.unit))
                .collect::<Vec<_>>()
                .join(" "),
            CalcValue::Base {
                digits,
                radix,
                negative,
            } => format!("{}{digits} base {radix}", if *negative { "-" } else { "" }),
            CalcValue::Scientific { mantissa, exponent } => format!("{mantissa}e{exponent}"),
            CalcValue::Fraction {
                numerator,
                denominator,
                negative,
            } => format!(
                "{}{numerator}/{denominator}",
                if *negative { "-" } else { "" }
            ),
            CalcValue::Multiplier { value } => format!("×{value}"),
        }
    }

    fn lines(sheet: &str) -> Vec<String> {
        evaluate(sheet, today())
            .rows
            .iter()
            .map(|row| written(&row.line))
            .collect()
    }

    fn last(sheet: &str) -> String {
        lines(sheet).pop().expect("a line")
    }

    /// Each line alone on a sheet, against what it gives.
    fn check(cases: &[(&str, &str)]) {
        for (line, expected) in cases {
            assert_eq!(last(line), *expected, "{line:?}");
        }
    }

    // --- Numbers.

    #[test]
    fn a_number_takes_a_comma_or_a_point_and_spaces_between_thousands() {
        check(&[
            ("42", "42"),
            ("1,5", "1.5"),
            ("1.5", "1.5"),
            ("-3", "-3"),
            ("1 578,13", "1578.13"),
            ("1\u{a0}578,13", "1578.13"),
            ("1\u{202f}578,13", "1578.13"),
            ("12 345 678", "12345678"),
        ]);
    }

    #[test]
    fn arithmetic_is_exact_in_decimals() {
        check(&[
            ("0,1 + 0,2", "0.3"),
            ("1 / 3 * 3", "1"),
            ("10 / 4", "2.5"),
            ("2 ^ 10", "1024"),
            ("2 + 3 * 4", "14"),
            ("(2 + 3) * 4", "20"),
            ("(2 ^ 3) ^ 2", "64"),
            ("2 ^ (3 ^ 2)", "512"),
        ]);
    }

    #[test]
    fn a_chain_of_powers_is_read_from_the_right() {
        check(&[
            ("2 ^ 3 ^ 2", "512"),
            ("2 ^ 2 ^ 2 ^ 2", "65536"),
            ("2 ^ -1 ^ 2", "2"),
        ]);
        assert_eq!(evaluate(&"2 ^ ".repeat(50_000), today()).rows.len(), 1);
    }

    #[test]
    fn a_scale_after_a_number_multiplies_it_m_staying_a_metre() {
        check(&[
            ("5 k", "5000"),
            ("2 M", "2000000"),
            ("1 Md", "1000000000"),
            ("1 bn", "1000000000"),
            ("1 T", "1000000000000"),
            ("3 mille", "3000"),
            ("3 thousand", "3000"),
            ("2 MILLION", "2000000"),
            ("1 milliard", "1000000000"),
            ("1 billion", "1000000000"),
            ("1 trillion", "1000000000000"),
            ("5 m", "5 Metre"),
        ]);
    }

    #[test]
    fn a_base_or_an_exponent_writes_a_number_too() {
        check(&[
            ("0xFF", "255"),
            ("0b1010", "10"),
            ("0o377", "255"),
            ("5,3e+3", "5300"),
            ("2e-2", "0.02"),
        ]);
    }

    // --- Operators.

    #[test]
    fn operators_are_symbols_or_words_in_either_language() {
        check(&[
            ("2 plus 3", "5"),
            ("2 et 3", "5"),
            ("2 and 3", "5"),
            ("2 avec 3", "5"),
            ("2 with 3", "5"),
            ("5 moins 3", "2"),
            ("5 minus 3", "2"),
            ("5 sans 3", "2"),
            ("5 without 3", "2"),
            ("2 fois 3", "6"),
            ("2 times 3", "6"),
            ("2 multiplié par 3", "6"),
            ("2 multiplied by 3", "6"),
            ("2 mul 3", "6"),
            ("6 divisé par 3", "2"),
            ("6 divided by 3", "2"),
            ("6 × 3", "18"),
            ("6 ÷ 3", "2"),
        ]);
    }

    #[test]
    fn a_remainder_takes_the_divisor_s_sign() {
        check(&[("7 mod 3", "1"), ("-7 mod 3", "2"), ("7 mod -3", "-2")]);
    }

    #[test]
    fn a_parenthesis_right_after_a_value_multiplies_it() {
        check(&[("6 (3)", "18"), ("2 (1 + 1)", "4")]);
    }

    #[test]
    fn bit_operations_take_whole_numbers_below_the_sums() {
        check(&[
            ("6 & 3", "2"),
            ("6 | 3", "7"),
            ("6 xor 3", "5"),
            ("1 << 4", "16"),
            ("256 >> 4", "16"),
            ("1 + 1 << 2", "8"),
            ("1,5 & 1", "error: NotWhole"),
        ]);
    }

    #[test]
    fn a_division_by_zero_is_an_error_of_its_own() {
        check(&[
            ("1 / 0", "error: DivisionByZero"),
            ("5 mod 0", "error: DivisionByZero"),
        ]);
    }

    // --- Words around the figures.

    #[test]
    fn a_label_before_a_colon_is_read_past() {
        check(&[("Prix : 11 € + 34,45 €", "45.45 Euro")]);
    }

    #[test]
    fn words_leading_up_to_a_result_and_quoted_text_are_read_past() {
        check(&[
            ("275 € pour le \"Modèle 227\"", "275 Euro"),
            ("999 € (pour l'iPhone)", "999 Euro"),
        ]);
    }

    #[test]
    fn words_alone_after_a_result_are_an_error_not_prose() {
        assert!(last("5 jours ouvrés").starts_with("error:"));
    }

    #[test]
    fn a_line_with_no_figure_and_no_name_is_a_sentence() {
        check(&[("Les courses de la semaine", "text")]);
    }

    #[test]
    fn a_comment_line_and_a_heading_compute_nothing() {
        assert_eq!(
            lines("// note\n# Budget\n"),
            ["comment", "# Budget", "blank"]
        );
    }

    #[test]
    fn a_comment_after_an_expression_is_read_past() {
        check(&[("2 + 2 // 4", "4")]);
    }

    // --- Names and the lines above.

    #[test]
    fn a_name_holds_its_result_from_its_line_down() {
        assert_eq!(
            lines("prix = 120 €\nprix * 2\nprix = 10 €\nprix * 2"),
            ["120 Euro", "240 Euro", "10 Euro", "20 Euro"]
        );
    }

    #[test]
    fn a_name_used_before_it_is_given_is_unknown() {
        assert_eq!(
            lines("taux * 2\ntaux = 3"),
            ["error: UnknownName { name: \"taux\" }", "3"]
        );
    }

    #[test]
    fn a_word_of_the_grammar_cannot_be_a_name() {
        check(&[("en = 5", "error: Reserved { word: \"en\" }")]);
    }

    #[test]
    fn a_name_defined_above_hides_a_value_word_from_its_line_down() {
        assert_eq!(
            lines("1\n2\ntotal\ntotal = 7\ntotal + 1"),
            ["1", "2", "3", "7", "8"]
        );
    }

    #[test]
    fn previous_is_the_last_result_above() {
        assert_eq!(
            lines("10\nphrase sans chiffre\npréc * 2\nprev + 1"),
            ["10", "text", "20", "21"]
        );
        check(&[("préc", "error: NoPrevious")]);
    }

    #[test]
    fn the_variables_say_where_each_name_was_given_and_which_lines_read_it() {
        let sheet = evaluate("a = 2\nb = a * a\na = 5\na + b", today());

        let found: Vec<_> = sheet
            .variables
            .iter()
            .map(|variable| (variable.name.as_str(), variable.line, variable.uses.clone()))
            .collect();
        assert_eq!(
            found,
            [("a", 0, vec![1]), ("b", 1, vec![3]), ("a", 2, vec![3])]
        );
        assert_eq!(value_text(&sheet.variables[1].value), "4");
    }

    // --- Blocks.

    #[test]
    fn total_and_mean_read_the_quantities_above_in_their_block() {
        assert_eq!(
            lines("10 €\n20 €\ntotal\nmoyenne\n\n5 €\ntotal"),
            [
                "10 Euro", "20 Euro", "30 Euro", "15 Euro", "blank", "5 Euro", "5 Euro"
            ]
        );
    }

    #[test]
    fn a_heading_starts_a_block_as_a_blank_line_does() {
        assert_eq!(lines("10\n# Next\n3\ntotal"), ["10", "# Next", "3", "3"]);
        assert_eq!(lines("10\n# Next\n3\nsum")[3], "3");
    }

    #[test]
    fn a_total_with_nothing_above_in_its_block_is_an_error() {
        assert_eq!(lines("5\n\ntotal"), ["5", "blank", "error: NothingAbove"]);
    }

    #[test]
    fn a_total_is_marked_as_an_aggregate_and_not_added_again() {
        let sheet = evaluate("1\n2\ntotal\ntotal", today());

        let aggregates: Vec<_> = sheet
            .rows
            .iter()
            .map(|row| {
                matches!(
                    row.line,
                    CalcLine::Value {
                        aggregate: true,
                        ..
                    }
                )
            })
            .collect();
        assert_eq!(aggregates, [false, false, true, true]);
        assert_eq!(written(&sheet.rows[3].line), "3");
    }

    // --- Units.

    #[test]
    fn quantities_of_one_kind_add_up_in_the_unit_written_first() {
        check(&[
            ("1 km + 500 m", "1.5 Kilometre"),
            ("500 g + 1 kg", "1500 Gram"),
            ("1 Go + 512 Mo", "1.512 Gigabyte"),
            ("2 € + 3 €", "5 Euro"),
        ]);
    }

    #[test]
    fn quantities_written_side_by_side_add_up() {
        check(&[
            ("3 h 20 min en min", "200 Minute"),
            ("1 m 20 cm", "1.2 Metre"),
        ]);
    }

    #[test]
    fn en_or_a_conversion_word_writes_a_quantity_in_another_unit() {
        check(&[
            ("1 km en m", "1000 Metre"),
            ("1 mile in km", "1.609344 Kilometre"),
            ("2 h to min", "120 Minute"),
            ("1 kg as g", "1000 Gram"),
            ("1 Gio en Mio", "1024 Mebibyte"),
            ("12 pt en px", "16 Pixel"),
        ]);
    }

    #[test]
    fn a_temperature_is_converted_by_formula() {
        check(&[
            ("100 °C en °F", "212 Fahrenheit"),
            ("32 °F en °C", "0 Celsius"),
            ("0 °C en K", "273.15 Kelvin"),
            ("38 °C en °F", "100.4 Fahrenheit"),
            ("0 K en °C", "-273.15 Celsius"),
        ]);
    }

    #[test]
    fn quantities_of_different_kinds_do_not_mix() {
        assert!(last("1 km + 3 Go").starts_with("error: Mismatch"));
        assert!(last("1 € + 1 $").starts_with("error: Mismatch"));
        assert!(last("1 kg en m").starts_with("error: NotConvertible"));
    }

    #[test]
    fn euros_and_dollars_are_never_converted_into_each_other() {
        check(&[
            ("100 € en $", "error: Currency"),
            ("100 $ en €", "error: Currency"),
        ]);
    }

    #[test]
    fn a_quantity_carries_its_dimensions_through_a_product_or_a_quotient() {
        check(&[
            ("20 €/h * 3 h", "60 Euro"),
            ("100 km / 2 h", "50 Kilometre/Hour"),
            ("1 / 2 s", "0.5 Hertz"),
            ("60 Hz * 2 s", "120"),
            ("1 Go / 1 Mo/s en s", "1000 Second"),
        ]);
    }

    #[test]
    fn a_rate_kept_as_a_fraction_reads_back_exactly() {
        check(&[("0,045 €/h * 1 h", "0.045 Euro")]);
    }

    #[test]
    fn a_duration_of_no_unit_written_is_shown_in_the_largest_unit_it_fills() {
        check(&[
            ("100 km / 50 km/h", "2 Hour"),
            ("86400 m / 1 m/s", "1 Day"),
            ("1 m / 4 m/s", "250 Millisecond"),
        ]);
    }

    #[test]
    fn a_duration_converted_keeps_the_whole_units_and_what_is_left() {
        check(&[
            ("45 jours en sem", "6 Week 3 Day"),
            ("90 min en h", "1 Hour 30 Minute"),
            ("14 jours en sem", "2 Week"),
        ]);
    }

    // --- Screen units.

    #[test]
    fn a_pixel_an_em_and_a_rem_follow_the_sheet_s_settings_from_their_line_down() {
        assert_eq!(
            lines(
                "3 in en px\nppi = 326\n1 in en px\n2 em en px\nem = 20 px\n2 em en px\nrem = 18\n1 rem en px"
            ),
            [
                "288 Pixel",
                "326",
                "326 Pixel",
                "32 Pixel",
                "20 Pixel",
                "40 Pixel",
                "18 Pixel",
                "18 Pixel"
            ]
        );
    }

    #[test]
    fn an_inch_is_exactly_its_pixels_both_ways() {
        let sheet = "1 in en px\n96 px en in\n2,54 cm en px\n20 px en px\nppi = 326\n1 in en px\n326 px en in\nem = 20 px\n1 em en px";

        assert_eq!(
            lines(sheet),
            [
                "96 Pixel",
                "1 Inch",
                "96 Pixel",
                "20 Pixel",
                "326",
                "326 Pixel",
                "1 Inch",
                "20 Pixel",
                "20 Pixel"
            ]
        );
    }

    #[test]
    fn a_setting_is_above_zero_and_no_name_for_total() {
        assert_eq!(lines("ppi = 0"), ["error: NotPositive"]);
        assert_eq!(lines("ppi = 200\ntotal"), ["200", "error: NothingAbove"]);
        assert!(last("ppi = 3 kg").starts_with("error: Mismatch"));
    }

    #[test]
    fn in_is_an_inch_after_a_number_and_a_conversion_before_a_notation() {
        check(&[
            ("2 in en cm", "5.08 Centimetre"),
            ("255 in hex", "FF base 16"),
        ]);
    }

    // --- Functions and constants.

    #[test]
    fn functions_take_their_argument_with_or_without_parentheses() {
        check(&[
            ("sqrt 16", "4"),
            ("racine(16)", "4"),
            ("racine 3 (8)", "2"),
            ("cbrt 27", "3"),
            ("log 2 (8)", "3"),
            ("log 1000", "3"),
            ("abs -3", "3"),
            ("arrondi(2,5)", "3"),
            ("round 2,4", "2"),
            ("plafond 2,1", "3"),
            ("ceil 2,1", "3"),
            ("plancher 2,9", "2"),
            ("floor -2,1", "-3"),
        ]);
    }

    #[test]
    fn a_root_or_a_logarithm_outside_its_domain_is_an_error_of_its_own() {
        check(&[
            ("sqrt -4", "error: NegativeRoot"),
            ("log 0", "error: LogDomain"),
            ("ln -1", "error: LogDomain"),
            ("log 1 (8)", "error: LogDomain"),
        ]);
    }

    #[test]
    fn constants_are_named_and_a_name_hides_them() {
        assert!(last("pi").starts_with("3.14159265358979"));
        assert!(last("τ").starts_with("6.28318530717958"));
        assert!(last("e").starts_with("2.71828182845904"));
        assert!(last("phi").starts_with("1.61803398874989"));
        assert_eq!(lines("pi = 3\npi * 2"), ["3", "6"]);
    }

    #[test]
    fn the_largest_or_smallest_of_numbers_of_one_kind() {
        check(&[
            ("le plus grand de 100 et 200", "200"),
            ("larger of 3 and 9 and 4", "9"),
            ("le plus petit de 3 et 1", "1"),
            ("le plus grand de 2 m et 150 cm", "2 Metre"),
        ]);
    }

    // --- Rounding.

    #[test]
    fn a_line_rounds_its_own_value_and_says_its_places() {
        let sheet = evaluate("1 / 3 à 2 décimales\npréc * 3", today());

        assert_eq!(written(&sheet.rows[0].line), "0.33");
        assert!(matches!(
            sheet.rows[0].line,
            CalcLine::Value {
                places: Some(2),
                ..
            }
        ));
        assert_eq!(written(&sheet.rows[1].line), "0.99");
    }

    #[test]
    fn rounding_words_round_half_away_up_down_or_to_a_step() {
        check(&[
            ("2 / 3 to 3 dp", "0.667"),
            ("1 / 7 à 5 chiffres", "0.14286"),
            ("2,5 arrondi", "3"),
            ("-2,5 rounded", "-3"),
            ("2,1 arrondi supérieur", "3"),
            ("2,9 arrondi inférieur", "2"),
            ("1234 au 10 près", "1230"),
            ("1235 to nearest 10", "1240"),
            ("1234 au millier près", "1000"),
            ("1251 à la centaine près", "1300"),
            ("11 arrondi supérieur au 5 près", "15"),
        ]);
    }

    #[test]
    fn a_quantity_rounds_in_the_unit_it_is_shown_in() {
        check(&[("1 km / 3 en m à 1 décimale", "333.3 Metre")]);
    }

    // --- Notations.

    #[test]
    fn a_plain_number_is_written_in_the_notation_the_line_asks() {
        check(&[
            ("255 en hex", "FF base 16"),
            ("10 en base 2", "1010 base 2"),
            ("8 en oct", "10 base 8"),
            ("hex(255)", "FF base 16"),
            ("bin(5)", "101 base 2"),
            ("-255 en hex", "-FF base 16"),
            ("int(0xFF)", "255"),
            ("5300 en sci", "5.3e3"),
            ("2 / 10 en fraction", "1/5"),
            ("-1 / 3 en fraction", "-1/3"),
            ("20 / 5 en multiple", "×4"),
            ("20 % en décimal", "0.2"),
        ]);
    }

    #[test]
    fn a_fraction_in_a_base_is_an_error() {
        check(&[("1,5 en hex", "error: NotWhole")]);
    }

    // --- Percentages.

    #[test]
    fn the_five_questions_of_the_percentages_tool_are_lines() {
        check(&[
            ("20 % de 340", "68"),
            ("30 sur 120 en %", "25 %"),
            ("de 80 à 100", "change 25 %"),
            ("250 + 20 %", "300"),
            ("300 hors 20 %", "250"),
        ]);
    }

    #[test]
    fn a_share_is_taken_against_what_the_words_say() {
        check(&[
            ("5 % de plus sur 200", "210"),
            ("5 % de moins sur 200", "190"),
            ("5% on 200", "210"),
            ("5% off 200", "190"),
            ("5 % de combien font 6", "120"),
            ("5% of what is 6", "120"),
            ("50 en % de 100", "50 %"),
            ("70 as a % on 20", "250 %"),
            ("180 c'est combien de % de moins que 200", "10 %"),
            ("50 à 75 c'est combien de %", "change 50 %"),
            ("40 to 90 as %", "change 125 %"),
        ]);
    }

    #[test]
    fn a_percentage_added_to_a_quantity_is_a_share_of_it() {
        check(&[("100 € + 20 %", "120 Euro"), ("2 h - 50 %", "1 Hour")]);
    }

    #[test]
    fn a_proportion_solves_for_its_unknown() {
        check(&[
            ("6 est à 60 ce que 8 est à combien", "80"),
            ("6 is to 60 as 8 is to what", "80"),
        ]);
    }

    // --- Finance.

    #[test]
    fn money_grows_compounded_yearly_unless_the_line_says_otherwise() {
        check(&[
            ("1 000 € après 3 ans à 7 %", "1225.043 Euro"),
            ("$1,000 after 2 years @ 10%", "1210 Dollar"),
            ("intérêts sur 1 000 € après 2 ans à 10 %", "210 Euro"),
        ]);
        assert!(last("1 000 € après 1 an à 12 % composés mensuellement").starts_with("1126.82"));
    }

    #[test]
    fn a_return_a_present_value_and_a_loan_are_lines() {
        check(&[
            ("500 € investis 1 500 € récupérés", "×3"),
            ("valeur actuelle de 1 210 € dans 2 ans à 10 %", "1000 Euro"),
        ]);
        assert!(last("mensualité de 10 000 € sur 1 an à 12 %").starts_with("888.48"));
        assert!(
            last("rendement annuel sur 100 € investis 200 € récupérés en 1 an").starts_with("100")
        );
    }

    #[test]
    fn a_yearly_rate_is_a_percentage() {
        check(&[("1 000 € après 3 ans à 7", "error: RateExpected")]);
    }

    // --- Dates.

    #[test]
    fn today_tomorrow_and_yesterday_are_the_day_given() {
        check(&[
            ("aujourd'hui", "2026-07-25"),
            ("aujourd’hui", "2026-07-25"),
            ("today", "2026-07-25"),
            ("demain", "2026-07-26"),
            ("yesterday", "2026-07-24"),
        ]);
    }

    #[test]
    fn a_date_moves_by_days_and_by_calendar_months_and_years() {
        check(&[
            ("aujourd'hui + 10 jours", "2026-08-04"),
            ("aujourd'hui + 2 sem", "2026-08-08"),
            ("aujourd'hui + 1 mois", "2026-08-25"),
            ("aujourd'hui - 12 mois", "2025-07-25"),
            ("aujourd'hui + 3 h", "error: DateShift"),
        ]);
    }

    #[test]
    fn a_date_moved_by_years_moves_by_calendar_years() {
        check(&[
            ("aujourd'hui - 1 an", "2025-07-25"),
            ("aujourd'hui + 2 ans", "2028-07-25"),
            ("today - 1 year", "2025-07-25"),
            ("29/02/2028 + 1 an", "2029-02-28"),
            ("aujourd'hui + 0,5 an", "2027-01-25"),
        ]);
    }

    #[test]
    fn two_dates_subtract_into_days() {
        check(&[("demain - hier", "2 Day")]);
    }

    // --- Errors.

    #[test]
    fn an_error_stays_on_its_line_and_the_others_go_on() {
        assert_eq!(lines("1 / 0\n2 + 2"), ["error: DivisionByZero", "4"]);
    }

    #[test]
    fn an_unreadable_line_says_where_in_utf_16_units() {
        check(&[("2 € + * 3", "error: Unreadable { at: 6 }")]);
    }

    #[test]
    fn a_result_past_what_a_decimal_holds_overflows() {
        check(&[("10 ^ 40", "error: Overflow")]);
    }

    // --- The sheet.

    #[test]
    fn a_sheet_is_one_row_a_line_windows_endings_included() {
        assert_eq!(lines("1\r\n2\r\n"), ["1", "2", "blank"]);
        assert_eq!(lines(""), ["blank"]);
    }

    #[test]
    fn a_result_is_tidied_to_25_figures() {
        check(&[("2 / 3", "0.6666666666666666666666667")]);
    }

    #[test]
    fn the_spans_colour_each_token_in_utf_16_units() {
        let sheet = evaluate("a = 1 km\né = 2 km + a // x", today());

        let spans: Vec<_> = sheet.rows[1]
            .spans
            .iter()
            .map(|span| (span.start, span.end, span.kind))
            .collect();
        assert_eq!(
            spans,
            [
                (0, 1, TokenKind::Name),
                (2, 3, TokenKind::Operator),
                (4, 5, TokenKind::Number),
                (6, 8, TokenKind::Unit),
                (9, 10, TokenKind::Operator),
                (11, 12, TokenKind::Name),
                (13, 17, TokenKind::Comment),
            ]
        );
    }

    #[test]
    fn a_label_and_a_setting_are_coloured_apart_from_names() {
        let kinds = |line: &str| -> Vec<TokenKind> {
            evaluate(line, today()).rows[0]
                .spans
                .iter()
                .map(|span| span.kind)
                .collect()
        };

        assert_eq!(
            kinds("Prix : 3")[..2],
            [TokenKind::Comment, TokenKind::Number]
        );
        assert_eq!(kinds("ppi = 300")[0], TokenKind::Keyword);
        assert_eq!(kinds("Une phrase"), []);
        assert_eq!(kinds("en = 5")[0], TokenKind::Error);
    }

    #[test]
    fn after_en_or_a_the_row_says_what_kind_is_being_converted() {
        let converting = |line: &str| evaluate(line, today()).rows[0].converting;

        assert_eq!(converting("5 km en"), Some(Dimension::Length));
        assert_eq!(converting("3 h en min"), Some(Dimension::Time));
        assert_eq!(converting("5 km"), None);
    }

    #[test]
    fn a_line_says_the_dimension_of_its_result() {
        let dimension = |line: &str| match evaluate(line, today()).rows[0].line {
            CalcLine::Value { dimension, .. } => dimension,
            _ => panic!("a value"),
        };

        assert_eq!(dimension("3 km"), Dimension::Length);
        assert_eq!(dimension("3"), Dimension::Number);
        assert_eq!(dimension("aujourd'hui"), Dimension::Date);
        assert_eq!(dimension("20 €/h"), Dimension::Rate);
    }

    // --- A card.

    #[test]
    fn a_card_shows_the_last_four_lines_that_gave_something() {
        let sheet = "1\n2\nnot read\n3\n# h\n4 // four\n5\n1 / 0";

        let shown: Vec<_> = card_lines(sheet, today())
            .iter()
            .map(|line| (line.expression.clone(), value_text(&line.value)))
            .collect();

        assert_eq!(
            shown,
            [
                ("2".to_string(), "2".to_string()),
                ("3".to_string(), "3".to_string()),
                ("4".to_string(), "4".to_string()),
                ("5".to_string(), "5".to_string()),
            ]
        );
    }

    #[test]
    fn a_card_line_carries_its_aggregate_and_its_places() {
        let shown = card_lines("1\n2\ntotal\n1 / 3 à 2 décimales", today());

        let found: Vec<_> = shown
            .iter()
            .map(|line| (line.aggregate, line.places))
            .collect();
        assert_eq!(
            found,
            [(false, None), (false, None), (true, None), (false, Some(2))]
        );
    }

    #[test]
    fn a_sheet_with_no_result_gives_a_card_nothing() {
        assert!(card_lines("", today()).is_empty());
        assert!(card_lines("des mots", today()).is_empty());
    }

    // --- Kept from the tests before.

    /// On a stack overflow the process stops, the whole test binary with it.
    #[test]
    fn a_line_nested_past_reason_is_an_error_not_a_crash() {
        for line in ["(".repeat(5_000) + "1", "-".repeat(50_000) + "1"] {
            assert_eq!(evaluate(&line, today()).rows.len(), 1);
        }
        let nested = format!("{}2{}", "(".repeat(100), ")".repeat(100));
        assert_eq!(last(&nested), "2");
    }

    #[test]
    fn a_root_of_any_degree_is_computed_within_a_moment() {
        let started = std::time::Instant::now();

        assert!(last("racine 4000000000 (2)").starts_with("1.000000000173286795"));
        assert!(last("racine 10000000000 (2)").starts_with("1.000000000069314"));
        check(&[
            ("racine 4000000000 (1)", "1"),
            ("racine 64 (18446744073709551616)", "2"),
            ("racine 10000000000 (-2)", "error: NegativeRoot"),
            ("racine 10000000001 (-1)", "-1"),
            ("racine 10000000000 (0)", "0"),
            ("racine 2,5 (8)", "error: Unsupported"),
        ]);
        assert!(last("log 1,0000001 (2)").starts_with("6931472.15"));
        assert!(
            last("rendement annuel sur 1 € investis 2 € récupérés en 4000000000 ans")
                .starts_with("0.0000000173286795")
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn a_sheet_copied_with_its_results_as_comments_computes_the_same() {
        check(&[("prix = 120 € // 120,00 €", "120 Euro")]);
    }

    #[test]
    fn each_concept_reads_alike_in_french_and_in_english() {
        for (french, english) in [
            ("5 km en m", "5 km in m"),
            ("5 km vers m", "5 km as m"),
            ("1,44 To à 100 Mo/s", "1,44 To at 100 Mo/s"),
            ("20 % de 340", "20 % of 340"),
            ("de 80 à 100", "from 80 to 100"),
            ("30 sur 120 en %", "30 over 120 as %"),
            ("300 hors 20 %", "300 excluding 20 %"),
            ("300 ex 20 %", "300 excl 20 %"),
            ("a = 1\nb = 3\nsomme", "a = 1\nb = 3\nsum"),
            ("a = 1\nb = 3\nmoyenne", "a = 1\nb = 3\navg"),
            ("demain", "tomorrow"),
        ] {
            assert_eq!(last(french), last(english), "{french} / {english}");
        }
    }

    #[test]
    fn a_sheet_written_before_the_word_table_reads_the_same() {
        let sheet = "# Budget\nhébergement = 100,521 €\ndomaines = 4,99 €\nmensuel = total\nmensuel × 12\n3 h 20 min en min\n20 % of 340\n100 € en $";

        assert_eq!(
            lines(sheet),
            [
                "# Budget",
                "100.521 Euro",
                "4.99 Euro",
                "105.511 Euro",
                "1266.132 Euro",
                "200 Minute",
                "68",
                "error: Currency"
            ]
        );
    }

    #[test]
    fn a_form_of_several_words_wins_over_a_name_of_one() {
        assert!(
            last("mensualité = 100 €\nmensualité de 10 000 € sur 6 ans à 6 %")
                .starts_with("165.72887893")
        );
        assert_eq!(last("mensualité = 100 €\nmensualité + 1 €"), "101 Euro");
        assert!(
            last("total = $2\ntotal cost of $10,000 over 6 years at 6%")
                .starts_with("11932.479283")
        );
        assert_eq!(last("racine = 5\nracine carrée(16) + racine"), "9");
    }

    #[test]
    fn a_length_named_above_is_read_after_apres_as_a_number_is() {
        let named = "capital = 1 000 €\ndurée = 3 ans\ntaux = 7 %\n";

        assert!(last(&format!("{named}capital après durée à taux")).starts_with("1225.04"));
        assert!(last(&format!("{named}capital pendant durée à taux")).starts_with("1225.04"));
        assert!(
            last("principal = $1,000\nterm = 3 years\nprincipal after term @ 7%")
                .starts_with("1225.04")
        );
        assert_eq!(last("prix = 275 €\nprix for the \"Model 227\""), "275 Euro");
    }

    #[test]
    fn commas_group_thousands_only_where_no_french_decimal_could_be_meant() {
        check(&[
            ("$1,000", "1000 Dollar"),
            ("$1,000.50", "1000.5 Dollar"),
            ("1,000,000", "1000000"),
            ("1,578.13", "1578.13"),
            ("1,000", "1"),
            ("0,045", "0.045"),
            ("1,5 $", "1.5 Dollar"),
        ]);
    }

    #[test]
    fn a_date_is_read_before_its_digits_are_taken_for_a_division() {
        check(&[
            ("16/10/2026", "2026-10-16"),
            ("2026-10-16", "2026-10-16"),
            ("16/10", "1.6"),
            ("16/10/2026 + 1 j", "2026-10-17"),
        ]);
    }

    #[test]
    fn a_short_date_before_a_wide_character_is_cut_on_characters() {
        for line in [
            "2026-10-5é",
            "RDV le 5/11/24 à 10h",
            "12/01/25 équipe",
            "3/4/26 – note",
            "10/10/26 → livraison",
            "1/2/24€",
        ] {
            assert_eq!(evaluate(line, today()).rows.len(), 1, "{line}");
        }
    }

    #[test]
    fn quoted_text_in_any_quotes_is_read_past() {
        check(&[("275 € « Modèle 227 » \"x\" “y”", "275 Euro")]);
    }

    #[test]
    fn frequencies_and_the_prefixes_a_developer_reads() {
        check(&[
            ("2 MHz en Hz", "2000000 Hertz"),
            ("1 GHz en MHz", "1000 Megahertz"),
            ("1 µs en ns", "1000 Nanosecond"),
            ("1 us en ns", "1000 Nanosecond"),
            ("5 nm en µm", "0.005 Micrometre"),
            ("1 EB en PB", "1000 Petabyte"),
            ("1 YiB en ZiB", "1024 Zebibyte"),
            ("1 Pbit en Tbit", "1000 Terabit"),
        ]);
        assert!(last("2 MHz + 3 s").starts_with("error: Mismatch"));
    }

    #[test]
    fn a_size_at_a_rate_is_a_duration() {
        check(&[("1,44 To à 100 Mo/s en h", "4 Hour")]);
    }

    #[test]
    fn a_scale_is_read_in_its_case_and_a_scale_word_in_any() {
        check(&[
            ("1 Mille milliards", "1000000000000"),
            ("5 K", "5 Kelvin"),
            ("5 k", "5000"),
        ]);
    }

    #[test]
    fn a_syntax_word_is_reserved_in_any_case_and_a_value_word_is_not() {
        check(&[
            ("De = 5", "error: Reserved { word: \"De\" }"),
            ("total = 5", "5"),
            ("aujourd'hui = 5", "5"),
        ]);
    }

    // --- Branches the list above did not reach.

    #[test]
    fn a_function_or_a_bit_operation_refuses_a_quantity() {
        for line in ["3 km & 1", "hex(3 km)", "7 km mod 2"] {
            assert!(last(line).starts_with("error: Mismatch"), "{line}");
        }
    }

    #[test]
    fn a_remark_in_parentheses_may_hold_punctuation_or_a_quote() {
        check(&[
            ("999 € (pour l'iPhone !)", "999 Euro"),
            ("999 € (\"iPhone\")", "999 Euro"),
        ]);
    }

    #[test]
    fn a_percentage_rounds_as_a_percentage_and_a_date_does_not_round() {
        check(&[
            ("33,333 % à 1 décimale", "33.3 %"),
            ("aujourd'hui arrondi", "error: Unsupported"),
        ]);
    }

    #[test]
    fn a_change_asked_as_a_multiplier_and_a_proportion_s_third_term() {
        check(&[
            ("40 to 90 is what x", "×2.25"),
            ("5 is to 10 as what is to 80", "40"),
            (
                "6 est à 60 ce que combien est à combien",
                "error: Unreadable { at: 39 }",
            ),
            ("6 est à 60 8 est à combien", "error: Unreadable { at: 11 }"),
            ("6 est à 60 ce que 8", "error: Unreadable { at: 19 }"),
        ]);
    }

    #[test]
    fn a_number_written_as_a_multiple_of_another_a_base_ten_or_a_percentage() {
        check(&[
            ("20 en multiple de 5", "×4"),
            ("255 en base 10", "255"),
            ("255 en base 3", "error: Unsupported"),
            ("0,25 en %", "25 %"),
            ("20 % en %", "20 %"),
            (
                "3 km en %",
                "error: NotConvertible { from: Length, to: None }",
            ),
        ]);
    }

    #[test]
    fn a_line_ending_on_an_operator_is_unreadable_at_its_end() {
        check(&[("2 +", "error: Unreadable { at: 3 }")]);
    }

    #[test]
    fn a_number_times_a_quantity_keeps_its_unit() {
        check(&[("2 * 3 km", "6 Kilometre")]);
    }

    #[test]
    fn the_largest_or_smallest_of_a_list_by_commas_of_dates_percentages_or_temperatures() {
        check(&[
            ("le plus grand de 3, 9, 4", "9"),
            ("le plus grand de aujourd'hui et demain", "2026-07-26"),
            ("le plus petit de 20 % et 10 %", "10 %"),
            ("le plus grand de 0 °C et 30 °F", "0 Celsius"),
        ]);
        assert!(last("le plus grand de 2 m et 3 kg").starts_with("error: Mismatch"));
    }

    #[test]
    fn a_finance_line_says_what_it_could_not_read() {
        check(&[
            (
                "1 000 € après 3 ans à 7 % composés bizarrement",
                "error: Unreadable { at: 35 }",
            ),
            (
                "valeur actuelle de 1 000 € 20 ans à 10 %",
                "error: Unreadable { at: 27 }",
            ),
            (
                "rendement annuel sur 100 € investis 200 € récupérés en 0 an",
                "error: DivisionByZero",
            ),
        ]);
        assert!(last("1 000 € après 3 kg à 7 %").starts_with("error: Mismatch { expected: Time"));
    }

    #[test]
    fn a_loan_s_interest_and_a_loan_at_no_rate() {
        assert!(last("intérêts totaux de 10 000 € sur 1 an à 12 %").starts_with("661.85464140"));
        check(&[("mensualité de 1 200 € sur 1 an à 0 %", "100 Euro")]);
    }

    #[test]
    fn a_natural_logarithm_is_whole_where_it_is() {
        check(&[("ln e", "1"), ("ln 1", "0")]);
    }

    #[test]
    fn zero_and_a_whole_mantissa_in_scientific_notation() {
        check(&[("0 en sci", "0e0"), ("5000 en sci", "5e3")]);
    }

    #[test]
    fn an_exponent_or_a_base_prefix_followed_by_a_letter_is_not_a_number() {
        check(&[
            ("1e3", "1000"),
            ("1e3x", "error: Unreadable { at: 1 }"),
            ("2e", "error: Unreadable { at: 1 }"),
            ("0xFG", "error: Unreadable { at: 1 }"),
        ]);
    }
}
