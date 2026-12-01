//! A line cut into tokens, each with where it stands in UTF-16 units: the front's editor
//! counts that way, and draws the colours at those offsets.

use chrono::NaiveDate;
use rust_decimal::Decimal;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tok {
    Number(Decimal),
    Date(NaiveDate),
    /// A name, a keyword or a unit: which one is decided by where it stands.
    Word(String),
    Symbol(char),
    /// Between double quotes, quotes included: text left out of the computation.
    Quoted,
    /// A character the grammar has no use for (`?`, `,`, `:`…): only a label, a remark or a
    /// sentence holds one.
    Other(char),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Token {
    pub(super) tok: Tok,
    pub(super) start: u32,
    pub(super) end: u32,
    /// After a space: `€/h` is one unit, `€ / h` a division.
    pub(super) spaced: bool,
}

const SYMBOLS: &[char] = &[
    '+', '-', '−', '×', '*', '/', '÷', '^', '(', ')', '=', '%', '€', '$', '&', '|', '<', '>', '@',
];

fn is_word_start(character: char) -> bool {
    character.is_alphabetic() || character == '_' || character == '°'
}

fn is_word_part(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// `16/10/2026` or `2026-10-16`, read before a number would take its digits.
fn date_at(characters: &[char], at: usize) -> Option<(NaiveDate, usize)> {
    let text: String = characters[at..].iter().take(10).collect();
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    let ends = |length: usize| {
        characters
            .get(at + length)
            .is_none_or(|c| !c.is_ascii_digit() && *c != '/' && *c != '-')
    };

    // `get`, not a slice: the text runs on past the date, and a byte index can fall in `é`.
    if let [year, month, day] = text.split('-').collect::<Vec<_>>().as_slice()
        && year.len() == 4
        && month.len() == 2
        && let Some(day) = day.get(..2)
        && digits(year)
        && digits(month)
        && digits(day)
    {
        let length = 10;
        if ends(length) {
            let date = NaiveDate::from_ymd_opt(
                year.parse().ok()?,
                month.parse().ok()?,
                day.parse().ok()?,
            )?;
            return Some((date, length));
        }
    }

    let parts: Vec<&str> = text.splitn(3, '/').collect();
    if let [day, month, rest] = parts.as_slice()
        && (1..=2).contains(&day.len())
        && (1..=2).contains(&month.len())
        && let Some(year) = rest.get(..4)
        && digits(day)
        && digits(month)
        && digits(year)
    {
        let length = day.len() + month.len() + 2 + 4;
        if ends(length) {
            let date = NaiveDate::from_ymd_opt(
                year.parse().ok()?,
                month.parse().ok()?,
                day.parse().ok()?,
            )?;
            return Some((date, length));
        }
    }
    None
}

/// Three digits after a space, the next not a digit: `5 300`, and `1 578,13 €` as the front
/// writes it, its space a no-break one.
fn group_at(characters: &[char], at: usize) -> bool {
    characters
        .get(at)
        .is_some_and(|c| matches!(c, ' ' | '\u{a0}' | '\u{202f}'))
        && (1..=3).all(|offset| {
            characters
                .get(at + offset)
                .is_some_and(char::is_ascii_digit)
        })
        && !characters.get(at + 4).is_some_and(char::is_ascii_digit)
}

/// `0xFF`, `0b1010`, `0o377`: a whole number in another base.
fn based_at(characters: &[char], at: usize) -> Option<(Decimal, usize)> {
    if characters.get(at) != Some(&'0') {
        return None;
    }
    let radix = match characters.get(at + 1)? {
        'x' | 'X' => 16,
        'b' | 'B' => 2,
        'o' | 'O' => 8,
        _ => return None,
    };
    let digits: String = characters[at + 2..]
        .iter()
        .take_while(|c| c.is_digit(radix))
        .collect();
    if digits.is_empty()
        || characters
            .get(at + 2 + digits.len())
            .is_some_and(|c| c.is_alphanumeric())
    {
        return None;
    }
    let value = i128::from_str_radix(&digits, radix).ok()?;
    let value = Decimal::try_from_i128_with_scale(value, 0).ok()?;
    Some((value, digits.len() + 2))
}

/// `5,3e+3`, `1e-9`: written by `en sci`, and read back.
fn exponent_at(characters: &[char], at: usize) -> Option<(i64, usize)> {
    if !matches!(characters.get(at), Some('e' | 'E')) {
        return None;
    }
    let mut end = at + 1;
    let negative = match characters.get(end) {
        Some('+') => {
            end += 1;
            false
        }
        Some('-' | '−') => {
            end += 1;
            true
        }
        _ => false,
    };
    let start = end;
    while characters.get(end).is_some_and(char::is_ascii_digit) {
        end += 1;
    }
    if end == start || characters.get(end).is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    let digits: String = characters[start..end].iter().collect();
    let exponent: i64 = digits.parse().ok()?;
    Some((if negative { -exponent } else { exponent }, end - at))
}

/// After the first group, how far commas group thousands: `1,000,000`, `1,578.13`, and after
/// `$` `1,000` — never a lone `1,000` elsewhere, which is a French one.
fn comma_groups(characters: &[char], end: usize, after_currency: bool) -> Option<usize> {
    let mut probe = end;
    let mut groups = 0;
    while characters.get(probe) == Some(&',')
        && (1..=3).all(|offset| {
            characters
                .get(probe + offset)
                .is_some_and(char::is_ascii_digit)
        })
        && !characters.get(probe + 4).is_some_and(char::is_ascii_digit)
    {
        probe += 4;
        groups += 1;
    }
    let point = characters.get(probe) == Some(&'.')
        && characters.get(probe + 1).is_some_and(char::is_ascii_digit);
    (groups > 0 && (after_currency || groups > 1 || point)).then_some(probe)
}

/// Digits, grouped by thousands or not, then a point or a comma and more digits: `0,045` and
/// `1.5` are both read.
fn number_at(characters: &[char], at: usize, after_currency: bool) -> Option<(Decimal, usize)> {
    if let Some(based) = based_at(characters, at) {
        return Some(based);
    }
    let mut end = at;
    while characters.get(end).is_some_and(char::is_ascii_digit) {
        end += 1;
    }
    if end == at {
        return None;
    }
    let english = if end - at <= 3 {
        comma_groups(characters, end, after_currency)
    } else {
        None
    };
    if let Some(grouped) = english {
        end = grouped;
    } else if end - at <= 3 {
        while group_at(characters, end) {
            end += 4;
        }
    }
    let marks: &[char] = if english.is_some() {
        &['.']
    } else {
        &['.', ',']
    };
    if characters.get(end).is_some_and(|mark| marks.contains(mark))
        && characters.get(end + 1).is_some_and(char::is_ascii_digit)
    {
        end += 1;
        while characters.get(end).is_some_and(char::is_ascii_digit) {
            end += 1;
        }
    }
    let text: String = characters[at..end]
        .iter()
        .filter(|c| !c.is_whitespace() && (english.is_none() || **c != ','))
        .map(|c| if *c == ',' { '.' } else { *c })
        .collect();
    if let Some((exponent, length)) = exponent_at(characters, end)
        && let Ok(value) = Decimal::from_scientific(&format!("{text}e{exponent}"))
    {
        return Some((value, end + length - at));
    }
    text.parse().ok().map(|value| (value, end - at))
}

/// A word with an apostrophe inside it is one word: `aujourd'hui`.
fn word_at(characters: &[char], at: usize) -> usize {
    let mut end = at + 1;
    while let Some(&character) = characters.get(end) {
        let inner_apostrophe = matches!(character, '\'' | '’')
            && characters
                .get(end + 1)
                .is_some_and(|next| next.is_alphabetic());
        if is_word_part(character) || inner_apostrophe {
            end += 1;
        } else {
            break;
        }
    }
    end - at
}

/// The line without what follows `//`, which a copied sheet carries its results in.
pub(super) fn without_comment(line: &str) -> &str {
    line.find("//").map_or(line, |at| &line[..at])
}

/// `"…"`, `“…”` or `«…»`, closed on the line: how far it runs, quotes included.
fn quoted_at(characters: &[char], at: usize) -> Option<usize> {
    let close = match characters[at] {
        '"' => '"',
        '“' => '”',
        '«' => '»',
        _ => return None,
    };
    let inside = characters[at + 1..].iter().position(|c| *c == close)?;
    Some(inside + 2)
}

pub(super) fn tokens(line: &str) -> Vec<Token> {
    let characters: Vec<char> = without_comment(line).chars().collect();
    let mut offsets = Vec::with_capacity(characters.len() + 1);
    let mut offset = 0u32;
    for character in &characters {
        offsets.push(offset);
        offset += u32::try_from(character.len_utf16()).unwrap_or(1);
    }
    offsets.push(offset);

    let mut tokens = Vec::new();
    let mut at = 0;
    let mut spaced = false;
    while let Some(&character) = characters.get(at) {
        if character.is_whitespace() {
            spaced = true;
            at += 1;
            continue;
        }
        let (tok, length) = if let Some((date, length)) = date_at(&characters, at) {
            (Tok::Date(date), length)
        } else if let Some((number, length)) = number_at(
            &characters,
            at,
            !spaced
                && tokens
                    .last()
                    .is_some_and(|token: &Token| matches!(token.tok, Tok::Symbol('$' | '€'))),
        ) {
            (Tok::Number(number), length)
        } else if is_word_start(character) {
            let length = word_at(&characters, at);
            (
                Tok::Word(characters[at..at + length].iter().collect()),
                length,
            )
        } else if SYMBOLS.contains(&character) {
            (Tok::Symbol(character), 1)
        } else if let Some(length) = quoted_at(&characters, at) {
            (Tok::Quoted, length)
        } else {
            (Tok::Other(character), 1)
        };
        tokens.push(Token {
            tok,
            start: offsets[at],
            end: offsets[at + length],
            spaced,
        });
        spaced = false;
        at += length;
    }
    tokens
}
