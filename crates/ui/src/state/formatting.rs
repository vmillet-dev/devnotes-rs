//! Prettier's answers, computed off the frame: the one the editor asked for, which it applies
//! through its own history, and the bodies formatted on save, written over the ones typed.

use engine::notes::model::DisplayNote;
use text::format::{Answer, Request};

use super::Revision;
use crate::api;
use crate::backend::{Backend, Pending};

/// An answer for the opening `session`; `seq` tells the editor it has not applied it yet.
pub struct Answered {
    pub session: u64,
    pub seq: u64,
    pub answer: Answer,
    /// The body formatted on save, which the field follows while it holds that text; `None` for
    /// an answer the editor asked for.
    pub saved: Option<String>,
}

/// A body written as it was typed, being formatted.
struct Saving {
    session: u64,
    id: String,
    typed: String,
    pending: Pending<Answer>,
}

#[derive(Default)]
pub struct FormattingState {
    asked: Option<(u64, Pending<Answer>)>,
    answered: Option<Answered>,
    seq: u64,
    saving: Vec<Saving>,
    writes: Vec<Pending<Option<DisplayNote>>>,
}

impl FormattingState {
    pub fn ask(&mut self, backend: &Backend, session: u64, request: Request) {
        self.asked = Some((session, format(backend, request)));
    }

    pub fn busy(&self, session: u64) -> bool {
        self.asked.as_ref().is_some_and(|(asked, _)| *asked == session)
    }

    pub fn answered(&self, session: u64) -> Option<&Answered> {
        self.answered.as_ref().filter(|each| each.session == session)
    }

    /// A body to format once it is written: by `id`, the editor may be closed by then.
    pub fn save(&mut self, backend: &Backend, session: u64, id: String, request: Request) {
        self.saving.push(Saving {
            session,
            id,
            typed: request.text.clone(),
            pending: format(backend, request),
        });
    }

    /// Once a frame: the answer asked for, and the bodies formatted on save, on to the core.
    pub fn update(&mut self, backend: &Backend, revision: &mut Revision) {
        if let Some((session, pending)) = &mut self.asked
            && let Some(answer) = pending.poll()
        {
            let session = *session;
            self.asked = None;
            self.answer(session, answer.unwrap_or(Answer::Failed), None);
        }
        for mut saving in std::mem::take(&mut self.saving) {
            let Some(answer) = saving.pending.poll() else {
                self.saving.push(saving);
                continue;
            };
            // Refused or unchanged, the body stays as it was typed.
            let Ok(Answer::Formatted { text, cursor, changed_lines }) = answer else {
                continue;
            };
            let typed = saving.typed.clone();
            self.writes
                .push(api::notes::write_formatted(backend, saving.id, typed, text.clone()));
            let answer = Answer::Formatted { text, cursor, changed_lines };
            self.answer(saving.session, answer, Some(saving.typed));
        }
        // One that fails is in the log, by its call: the note holds what was typed.
        self.writes.retain_mut(|writing| match writing.poll() {
            None => true,
            Some(answer) => {
                if let Ok(Some(_)) = answer {
                    revision.bump();
                }
                false
            }
        });
    }

    fn answer(&mut self, session: u64, answer: Answer, saved: Option<String>) {
        self.seq += 1;
        self.answered = Some(Answered { session, seq: self.seq, answer, saved });
    }
}

fn format(backend: &Backend, request: Request) -> Pending<Answer> {
    backend.compute(move |_| Ok(text::format::format(&request)))
}
