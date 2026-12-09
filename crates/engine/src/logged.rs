//! What a write says in the log (D35): the ids it touched, and what a person wrote through
//! [`Sensitive`].

use crate::sensitive::Sensitive;

/// How many ids a line names before it counts the rest.
const NAMED: usize = 10;

/// The ids, whole, the first ten of them.
pub(crate) fn listed<T: AsRef<str>>(ids: impl IntoIterator<Item = T>) -> String {
    let all: Vec<T> = ids.into_iter().collect();
    let named = all.iter().take(NAMED).map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
    match all.len().saturating_sub(NAMED) {
        0 => named,
        more => format!("{named} and {more} more"),
    }
}

/// Several things a person wrote — tags, field values, items —, as one [`Sensitive`].
pub(crate) fn written<T: AsRef<str>>(texts: impl IntoIterator<Item = T>) -> String {
    let texts: Vec<T> = texts.into_iter().collect();
    let texts: Vec<&str> = texts.iter().map(AsRef::as_ref).collect();
    Sensitive(&texts.join(", ")).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_ids_are_named_and_the_rest_counted() {
        let many: Vec<String> = (1..=12).map(|n| format!("id-{n}")).collect();

        assert_eq!(listed(["a", "b"]), "a, b");
        assert_eq!(listed(&many), format!("{} and 2 more", many[..10].join(", ")));
    }

    #[test]
    fn what_was_written_is_its_length_unrevealed() {
        assert_eq!(written(["urgent", "prod"]), "‹12 chars›");
    }
}
