//! Undo and redo by transaction: the document and the selection as they were before each one.
//! A Note is a few kilobytes, so a whole copy is the simplest step that cannot go wrong.

use crate::model::{Document, Selection};

/// Past this, the oldest steps are let go.
const STEPS: usize = 200;

#[derive(Debug, Default)]
pub struct History {
    done: Vec<(Document, Selection)>,
    undone: Vec<(Document, Selection)>,
}

impl History {
    /// Before a transaction changes `document`: what undo comes back to.
    pub fn record(&mut self, document: &Document, selection: &Selection) {
        if self.done.len() == STEPS {
            self.done.remove(0);
        }
        self.done.push((document.clone(), selection.clone()));
        self.undone.clear();
    }

    /// The state before the last transaction; `now` is kept for redo.
    pub fn undo(&mut self, now: (&Document, &Selection)) -> Option<(Document, Selection)> {
        let before = self.done.pop()?;
        self.undone.push((now.0.clone(), now.1.clone()));
        Some(before)
    }

    pub fn redo(&mut self, now: (&Document, &Selection)) -> Option<(Document, Selection)> {
        let after = self.undone.pop()?;
        self.done.push((now.0.clone(), now.1.clone()));
        Some(after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Block, Inline, Position};

    fn note(text: &str) -> Document {
        Document {
            blocks: vec![Block::Paragraph(vec![Inline::text(text)])],
        }
    }

    fn at(offset: usize) -> Selection {
        Selection::caret(Position {
            path: vec![0],
            offset,
        })
    }

    #[test]
    fn a_transaction_is_undone_to_the_text_and_the_selection_before_it() {
        let mut history = History::default();
        history.record(&note("ab"), &at(2));

        let before = history.undo((&note("abc"), &at(3)));
        assert_eq!(before, Some((note("ab"), at(2))));
        assert_eq!(history.undo((&note("ab"), &at(2))), None);
    }

    #[test]
    fn what_was_undone_is_redone_then_undone_again() {
        let mut history = History::default();
        history.record(&note("a"), &at(1));
        history.undo((&note("ab"), &at(2)));

        assert_eq!(
            history.redo((&note("a"), &at(1))),
            Some((note("ab"), at(2)))
        );
        assert_eq!(history.redo((&note("ab"), &at(2))), None);
        assert_eq!(
            history.undo((&note("ab"), &at(2))),
            Some((note("a"), at(1)))
        );
    }

    #[test]
    fn a_transaction_after_an_undo_lets_go_of_what_was_undone() {
        let mut history = History::default();
        history.record(&note("a"), &at(1));
        history.undo((&note("ab"), &at(2)));
        history.record(&note("a"), &at(1));

        assert_eq!(history.redo((&note("ax"), &at(2))), None);
    }

    #[test]
    fn the_oldest_steps_are_let_go() {
        let mut history = History::default();
        for step in 0..=STEPS {
            history.record(&note(&step.to_string()), &at(0));
        }

        let undone: Vec<Document> = std::iter::from_fn(|| history.undo((&note("now"), &at(0))))
            .map(|(document, _)| document)
            .collect();
        assert_eq!(undone.len(), STEPS);
        assert_eq!(undone[STEPS - 1], note("1"));
    }
}
