use crate::closed_enum::closed_enum;

closed_enum! {
    /// Closed, like `Language`: the front receives a generated union, so an unknown
    /// value stops compiling there. Declared in the order the kind rail counts them.
    pub enum NoteKind {
        /// Default, and what every note written before todo lists reads back as.
        #[default]
        Snippet = "snippet",
        /// Prose, written in the rich editor and stored as Markdown.
        Note = "note",
        Checklist = "checklist",
        /// A sheet: one result a line, computed when it is read and never stored.
        Calc = "calc",
        /// A sketch: the scene the front draws and the pictures it made of it, one JSON body.
        Drawing = "drawing",
    }
}

impl NoteKind {
    /// Only a snippet's body is code: the others are read for no language, and pick none.
    pub fn has_language(self) -> bool {
        self == Self::Snippet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_of_no_stated_kind_is_a_snippet() {
        assert_eq!(NoteKind::default(), NoteKind::Snippet);
    }

    #[test]
    fn only_a_snippet_has_a_language() {
        for kind in NoteKind::ALL {
            assert_eq!(kind.has_language(), kind == NoteKind::Snippet, "{kind}");
        }
    }

    /// Stored in every library and every export: a spelling never changes.
    #[test]
    fn each_kind_keeps_its_stored_spelling_in_the_rail_s_order() {
        let spellings = NoteKind::ALL.map(NoteKind::as_str);

        assert_eq!(
            spellings,
            ["snippet", "note", "checklist", "calc", "drawing"]
        );
    }
}
