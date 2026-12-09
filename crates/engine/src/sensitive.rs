//! What a person wrote, in a log line: whole in a development build's terminal, its length
//! everywhere else (D35).

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

static REVEALED: AtomicBool = AtomicBool::new(false);

/// Shows every [`Sensitive`] whole from now on. Called once by a development build's binary,
/// whose file keeps no line below a warning; nothing else calls it, the tests included.
pub fn reveal() {
    REVEALED.store(true, Ordering::Relaxed);
}

/// Text a person wrote — a title, a body, a name, a URL —, in a line at `info` or below.
/// ⚠️ Never in a warning or an error: those reach the file of every build. No `Debug`, which
/// `{:?}` would print whole.
pub struct Sensitive<'a>(pub &'a str);

impl fmt::Display for Sensitive<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        shown(self.0, REVEALED.load(Ordering::Relaxed), out)
    }
}

fn shown(text: &str, revealed: bool, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    if revealed {
        return write!(out, "« {text} »");
    }
    match text.chars().count() {
        1 => write!(out, "‹1 char›"),
        count => write!(out, "‹{count} chars›"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both branches, the process's switch left alone: other tests run beside this one.
    struct Shown<'a>(&'a str, bool);

    impl fmt::Display for Shown<'_> {
        fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
            shown(self.0, self.1, out)
        }
    }

    #[test]
    fn what_was_written_is_its_length_until_revealed() {
        assert_eq!(Sensitive("psql -h prod").to_string(), "‹12 chars›");
        assert_eq!(Sensitive("é").to_string(), "‹1 char›");
        assert_eq!(Sensitive("").to_string(), "‹0 chars›");
    }

    #[test]
    fn revealed_it_is_whole() {
        assert_eq!(Shown("psql -h prod", true).to_string(), "« psql -h prod »");
        assert_eq!(Shown("psql -h prod", false).to_string(), "‹12 chars›");
    }
}
