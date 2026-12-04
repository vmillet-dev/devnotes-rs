//! The state over a real core, without a window: an action applied, and everything it asked of
//! the core adopted.

use crate::action::Action;
use crate::backend::Backend;
use crate::notes;
use crate::services::preferences::Preferences;
use crate::state::AppState;
use crate::testing;

pub(crate) struct Held {
    pub(crate) state: AppState,
    pub(crate) backend: Backend,
    pub(crate) ctx: egui::Context,
    pub(crate) profile: tempfile::TempDir,
}

/// An open library, whatever was written through `backend` before.
pub(crate) fn held((backend, profile): (Backend, tempfile::TempDir)) -> Held {
    let mut state = AppState::new(Preferences::default(), true);
    state.language = i18n::Language::En;
    state.gate.ask(&backend);
    let mut held = Held { state, backend, ctx: egui::Context::default(), profile };
    held.settle();
    held
}

impl Held {
    /// As the frame's loop does, its name checked first: every action the state tests apply.
    pub(crate) fn apply(&mut self, action: Action) {
        let name = action.name();
        let named = name
            .split("::")
            .all(|part| !part.is_empty() && part.chars().all(char::is_alphanumeric));
        assert!(named, "{name:?} is no name");
        self.state.act(action, &self.ctx, &self.backend);
        self.settle();
    }

    pub(crate) fn notes(&mut self, action: notes::Action) {
        self.apply(Action::Notes(action));
    }

    pub(crate) fn key(&mut self, key: notes::canvas::shortcuts::CanvasKey) {
        self.notes(notes::Action::Canvas(key));
    }

    /// Until nothing more is asked of the core: an answer may ask it again.
    pub(crate) fn settle(&mut self) {
        loop {
            self.backend.settle();
            let launched = self.backend.launched();
            let state = &mut self.state;
            state.gate.update(&self.backend, &mut state.status, &mut state.errors);
            state.update_library(&self.ctx, &self.backend);
            if self.backend.launched() == launched {
                return;
            }
        }
    }

    /// The last thing that failed, in words.
    pub(crate) fn failed(&self) -> Option<String> {
        Some(self.state.errors.notice()?.text(i18n::Language::En))
    }

    /// The last thing that was done, in words.
    pub(crate) fn done(&self) -> Option<String> {
        Some(self.state.status.latest()?.1.text(i18n::Language::En))
    }

    /// The titles of the cards shown, in their order.
    pub(crate) fn shown(&self) -> Vec<String> {
        let view = self.state.notes_query.view();
        view.into_iter()
            .flat_map(engine::notes::view::NotesView::cards)
            .map(|card| card.title.clone())
            .collect()
    }

    pub(crate) fn note(&self, id: &str) -> engine::notes::model::DisplayNote {
        let id = id.to_owned();
        engine::db::run_here(self.backend.engine(), move |engine| engine::notes::get_note(engine, &id))
            .unwrap()
    }

    /// The library closed under the window: whatever is asked next, the core refuses.
    pub(crate) fn close_library(&self) {
        testing::close_library(&self.backend);
    }
}
