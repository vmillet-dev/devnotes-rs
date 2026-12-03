//! Typed text written back as Markdown, escaped only where a character would read as syntax (the
//! reference's `escapeMarkdownText`). ⚠️ Not the escaping of a Markdown library, which escapes
//! every `_ * ~ [ ] \` and turns `& < >` into entities: `{{db_host}}` stopped being a field, and
//! « a -> b » was stored as `a -&gt; b`. A `{{field}}` is left exactly as typed.

/// A tab starting a line is written `&#9;`, and the first of four spaces `&#32;`: Markdown reads
/// them as an indented code block, or drops them on a line that continues a paragraph.
pub fn escape(text: &str, starts_line: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut field_before = None;
    while let Some((before, field, after)) = next_field(rest) {
        escape_run(before, (field_before, Some('{')), &mut out);
        out.push_str(field);
        field_before = Some('}');
        rest = after;
    }
    escape_run(rest, (field_before, None), &mut out);
    if !starts_line {
        return out;
    }
    let text = out.trim_start_matches([' ', '\t']);
    let lead = out[..out.len() - text.len()].replace('\t', "&#9;");
    if lead.starts_with("    ") {
        return format!("&#32;{}{text}", &lead[1..]);
    }
    format!("{lead}{text}")
}

/// `{{` then anything but braces and line ends, then `}}`.
fn next_field(text: &str) -> Option<(&str, &str, &str)> {
    let mut from = 0;
    while let Some(open) = text[from..].find("{{").map(|at| at + from) {
        let inner = &text[open + 2..];
        let end = inner.find(['{', '}', '\n']).unwrap_or(inner.len());
        if inner[end..].starts_with("}}") {
            let close = open + 2 + end + 2;
            return Some((&text[..open], &text[open..close], &text[close..]));
        }
        from = open + 1;
    }
    None
}

/// `around`, the braces of the fields the run stands between.
fn escape_run(run: &str, around: (Option<char>, Option<char>), out: &mut String) {
    let glyphs: Vec<char> = run.chars().collect();
    for (at, glyph) in glyphs.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| glyphs[at]).or(around.0);
        let after = glyphs.get(at + 1).copied().or(around.1);
        if needs_escape(*glyph, before, after, &glyphs[at..]) {
            out.push('\\');
        }
        out.push(*glyph);
    }
}

fn needs_escape(glyph: char, before: Option<char>, after: Option<char>, rest: &[char]) -> bool {
    let space_before = before.is_none_or(char::is_whitespace);
    let space_after = after.is_none_or(char::is_whitespace);
    match glyph {
        '\\' => after.is_some_and(|after| after.is_ascii_punctuation()),
        '`' | '[' => true,
        // Emphasis needs a flank: `2 * 3` and `snake_case` are left as they are.
        '*' => !(space_before && space_after),
        '_' => !(space_before && space_after || is_word(before) && is_word(after)),
        // `~/.ssh` is a path; `~~` and `~word` could strike through.
        '~' => !space_after && after != Some('/'),
        '<' => after.is_some_and(|after| after.is_ascii_alphabetic() || "/!?".contains(after)),
        '&' => is_entity(rest),
        _ => false,
    }
}

fn is_word(glyph: Option<char>) -> bool {
    glyph.is_some_and(char::is_alphanumeric)
}

/// `&#9;`, `&#x9;`, `&amp;`: what Markdown would read as one character.
fn is_entity(rest: &[char]) -> bool {
    let Some(end) = rest.iter().position(|glyph| *glyph == ';') else {
        return false;
    };
    let name: String = rest[1..end].iter().collect();
    let lower = name.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("#x") {
        return !hex.is_empty() && hex.chars().all(|glyph| glyph.is_ascii_hexdigit());
    }
    if let Some(decimal) = lower.strip_prefix('#') {
        return !decimal.is_empty() && decimal.chars().all(|glyph| glyph.is_ascii_digit());
    }
    lower.starts_with(|glyph: char| glyph.is_ascii_alphabetic())
        && lower.chars().all(|glyph| glyph.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escaped(text: &str) -> String {
        escape(text, false)
    }

    #[test]
    fn a_star_is_escaped_where_it_could_open_or_close() {
        for (text, expected) in [
            ("2 * 3", "2 * 3"),
            ("a*b", r"a\*b"),
            ("*a", r"\*a"),
            ("a* b", r"a\* b"),
            ("a *b", r"a \*b"),
            ("* a", "* a"),
        ] {
            assert_eq!(escaped(text), expected, "{text}");
        }
    }

    #[test]
    fn an_underscore_inside_a_word_is_left() {
        for (text, expected) in [
            ("a_b", "a_b"),
            ("é_1", "é_1"),
            ("a _ b", "a _ b"),
            ("_a", r"\_a"),
            ("a_", r"a\_"),
            ("a_-", r"a\_-"),
            ("-_a", r"-\_a"),
        ] {
            assert_eq!(escaped(text), expected, "{text}");
        }
    }

    #[test]
    fn a_tilde_is_escaped_where_it_could_strike() {
        for (text, expected) in [
            ("~/.ssh", "~/.ssh"),
            ("~ a", "~ a"),
            ("a~", "a~"),
            ("~a", r"\~a"),
            ("~~", r"\~~"),
        ] {
            assert_eq!(escaped(text), expected, "{text}");
        }
    }

    #[test]
    fn a_tag_and_a_backslash_are_escaped_where_they_would_be_read() {
        for (text, expected) in [
            ("a < b", "a < b"),
            ("a<b", r"a\<b"),
            ("</a", r"\</a"),
            ("<!a", r"\<!a"),
            ("<?a", r"\<?a"),
            ("<1", "<1"),
            ("a -> b", "a -> b"),
            (r"\*", r"\\\*"),
            (r"\a", r"\a"),
            (r"a\", r"a\"),
            ("`", r"\`"),
            ("[a]", r"\[a]"),
        ] {
            assert_eq!(escaped(text), expected, "{text}");
        }
    }

    #[test]
    fn an_ampersand_is_escaped_where_it_starts_an_entity() {
        for text in ["&amp;", "&copy;", "&#9;", "&#x1F;", "&#X1f;", "&frac12;"] {
            assert_eq!(escaped(text), format!(r"\{text}"));
        }
        for text in [
            "a & b", "&amp", "&;", "&#;", "&#x;", "&#xg;", "&#1a;", "&12;", "&a b;", "&a-b;",
        ] {
            assert_eq!(escaped(text), text);
        }
    }

    /// Braces that enclose no name on one line are text like another.
    #[test]
    fn a_field_is_left_as_typed_and_the_text_around_it_escaped() {
        for (text, expected) in [
            ("{{a_}}", "{{a_}}"),
            ("*{{*a*}}*", r"\*{{*a*}}\*"),
            ("{{a}}{{_b}}", "{{a}}{{_b}}"),
            ("{{*a*", r"{{\*a\*"),
            ("{{*a*}", r"{{\*a\*}"),
            ("{{*a*{b}}", r"{{\*a\*{b}}"),
            ("{{*a\n*}}", "{{\\*a\n\\*}}"),
            ("{{{*a*}}", "{{{*a*}}"),
            ("{{*a{{*b*}}", r"{{\*a{{*b*}}"),
        ] {
            assert_eq!(escaped(text), expected, "{text}");
        }
    }

    /// Of the line it starts alone.
    #[test]
    fn the_spaces_that_start_a_line_are_kept() {
        for (text, starting, inside) in [
            ("\ta", "&#9;a", "\ta"),
            ("\t\ta", "&#9;&#9;a", "\t\ta"),
            ("a\tb", "a\tb", "a\tb"),
            ("   a", "   a", "   a"),
            ("    a", "&#32;   a", "    a"),
            ("  \ta", "  &#9;a", "  \ta"),
            ("\t", "&#9;", "\t"),
        ] {
            assert_eq!(escape(text, true), starting, "{text:?}");
            assert_eq!(escape(text, false), inside, "{text:?}");
        }
    }
}
