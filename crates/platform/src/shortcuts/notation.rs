//! A key as each Wayland way writes it, from ours (`Ctrl+Alt+P`, egui's names): the portal's
//! (`CTRL+ALT+p`, the shortcuts specification's) and GNOME's (`<Control><Alt>p`, GTK's). Both
//! name the key by its xkb keysym. A key neither can name is answered as not taken.

/// `CTRL+ALT+p`.
pub(super) fn portal(accelerator: &str) -> Option<String> {
    let (modifiers, key) = split(accelerator)?;
    let mut parts: Vec<&str> = modifiers
        .iter()
        .map(|modifier| match modifier {
            Modifier::Ctrl => "CTRL",
            Modifier::Alt => "ALT",
            Modifier::Shift => "SHIFT",
            Modifier::Super => "LOGO",
        })
        .collect();
    parts.push(&key);
    Some(parts.join("+"))
}

/// `<Control><Alt>p`.
pub(super) fn gnome(accelerator: &str) -> Option<String> {
    let (modifiers, key) = split(accelerator)?;
    let mut written: String = modifiers
        .iter()
        .map(|modifier| match modifier {
            Modifier::Ctrl => "<Control>",
            Modifier::Alt => "<Alt>",
            Modifier::Shift => "<Shift>",
            Modifier::Super => "<Super>",
        })
        .collect();
    written.push_str(&key);
    Some(written)
}

/// As a shell reads it back whole: GNOME splits a custom shortcut's command as a shell does.
pub(super) fn shell_quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+:=@%,".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// A string as `GVariant`'s text format writes it, for `gsettings set`.
pub(super) fn gvariant(text: &str) -> String {
    format!("'{}'", text.replace('\\', r"\\").replace('\'', r"\'"))
}

/// A list of strings as `gsettings get` prints it: `['/a/', '/b/']`, or `@as []` when empty.
pub(super) fn gvariant_list(printed: &str) -> Vec<String> {
    let inner = printed
        .trim()
        .trim_start_matches("@as")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    inner
        .split(',')
        .map(|item| item.trim().trim_matches('\'').to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

#[derive(Clone, Copy)]
enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

fn split(accelerator: &str) -> Option<(Vec<Modifier>, String)> {
    let mut tokens: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    let key = keysym(tokens.pop()?)?;
    let modifiers = tokens
        .into_iter()
        .map(|token| match token {
            "Ctrl" => Some(Modifier::Ctrl),
            "Alt" => Some(Modifier::Alt),
            "Shift" => Some(Modifier::Shift),
            "Super" => Some(Modifier::Super),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((modifiers, key))
}

/// egui's names of the keys that are not a letter, a digit or F1 to F35, and their keysyms.
const NAMED: [(&str, &str); 19] = [
    ("Minus", "minus"),
    ("Equals", "equal"),
    ("Comma", "comma"),
    ("Period", "period"),
    ("Semicolon", "semicolon"),
    ("Slash", "slash"),
    ("Backslash", "backslash"),
    ("OpenBracket", "bracketleft"),
    ("CloseBracket", "bracketright"),
    ("Backtick", "grave"),
    ("Quote", "apostrophe"),
    ("Enter", "Return"),
    ("Backspace", "BackSpace"),
    ("Delete", "Delete"),
    ("Insert", "Insert"),
    ("Home", "Home"),
    ("End", "End"),
    ("PageUp", "Prior"),
    ("PageDown", "Next"),
];

/// The xkb keysym of a key as egui names it.
fn keysym(name: &str) -> Option<String> {
    let mut chars = name.chars();
    if let (Some(first), None) = (chars.next(), chars.next())
        && first.is_ascii_alphanumeric()
    {
        return Some(first.to_ascii_lowercase().to_string());
    }
    if name.len() > 1
        && let Some(number) = name.strip_prefix('F')
        && number.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n))
    {
        return Some(name.to_owned());
    }
    NAMED
        .iter()
        .find(|(ours, _)| *ours == name)
        .map(|(_, keysym)| (*keysym).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_keys_read_in_both_notations() {
        assert_eq!(portal("Ctrl+Alt+P").as_deref(), Some("CTRL+ALT+p"));
        assert_eq!(gnome("Ctrl+Alt+P").as_deref(), Some("<Control><Alt>p"));
        assert_eq!(portal("Ctrl+Shift+F12").as_deref(), Some("CTRL+SHIFT+F12"));
        assert_eq!(
            gnome("Ctrl+Shift+F12").as_deref(),
            Some("<Control><Shift>F12")
        );
    }

    #[test]
    fn super_digits_and_punctuation_have_their_keysym() {
        assert_eq!(portal("Super+Alt+1").as_deref(), Some("LOGO+ALT+1"));
        assert_eq!(gnome("Ctrl+Period").as_deref(), Some("<Control>period"));
        assert_eq!(portal("Ctrl+PageDown").as_deref(), Some("CTRL+Next"));
    }

    #[test]
    fn what_neither_can_name_is_none() {
        assert_eq!(portal("Ctrl+Nothing"), None);
        assert_eq!(gnome("Hyper+P"), None);
        assert_eq!(portal("Ctrl+F99"), None);
    }

    #[test]
    fn a_path_with_a_space_or_a_quote_stays_one_word() {
        assert_eq!(shell_quoted("/usr/bin/devnotes"), "/usr/bin/devnotes");
        assert_eq!(
            shell_quoted("/home/a b/Dev'Notes.AppImage"),
            r"'/home/a b/Dev'\''Notes.AppImage'"
        );
    }

    #[test]
    fn a_gvariant_string_escapes_its_quotes_and_backslashes() {
        assert_eq!(gvariant(r"it's a\b"), r"'it\'s a\\b'");
    }

    #[test]
    fn a_printed_list_reads_back() {
        assert!(gvariant_list("@as []\n").is_empty());
        assert_eq!(
            gvariant_list("['/a/custom0/', '/a/devnotes-palette/']\n"),
            ["/a/custom0/", "/a/devnotes-palette/"]
        );
    }
}
