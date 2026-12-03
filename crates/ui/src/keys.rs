//! Who gets a key (D14). egui propagates keys like the DOM does not — no capture, no bubbling —
//! so without one order Escape, `Ctrl+Z`, Tab and `Ctrl+1/2/3` would fight between screens:
//!
//! 1. a composition under way (an IME) keeps everything;
//! 2. while drawing, the focused widget consumes what it handles;
//! 3. after drawing, [`dispatch`] reads what is left by level — the top modal, then the area on
//!    screen, then the application — and the first level that knows the key takes it;
//! 4. while a text field has the focus, only the entries marked `while_typing` are read.

use egui::{Context, Event, ImeEvent, Key, Modifiers};

use crate::action::{Action, AppAction};
use crate::state::Area;

/// How a binding reads its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// By position, as a W3C `code`: on AZERTY, `Ctrl+1` is the key that types « & ».
    Position,
    /// By the character it types, as the canvas's keys are.
    Character,
}

#[derive(Debug, Clone)]
pub struct Binding {
    pub key: Key,
    pub modifiers: Modifiers,
    pub read: Read,
    /// Read even while a text field has the focus.
    pub while_typing: bool,
    pub action: Action,
}

/// Every area's key, `Ctrl` and its rank in the switch, read by position.
pub static APPLICATION: [Binding; 6] = [
    area(Key::Num1, Area::Notes),
    area(Key::Num2, Area::Tools),
    area(Key::Num3, Area::Http),
    Binding {
        key: Key::T,
        modifiers: Modifiers::COMMAND.plus(Modifiers::SHIFT),
        read: Read::Character,
        while_typing: true,
        action: Action::App(AppAction::SearchTools),
    },
    // The window's own: it answers when the global key could not be taken.
    Binding {
        key: Key::P,
        modifiers: Modifiers::COMMAND.plus(Modifiers::ALT),
        read: Read::Position,
        while_typing: true,
        action: Action::Global(crate::action::GlobalAction::PaletteHere),
    },
    // ⌘ is only ever held on a Mac, where the menu bar that would answer is not there.
    Binding {
        key: Key::Q,
        modifiers: Modifiers::MAC_CMD,
        read: Read::Character,
        while_typing: true,
        action: Action::Global(crate::action::GlobalAction::Quit),
    },
];

/// The notes area's, read while it is on screen.
pub static NOTES: [Binding; 1] = [Binding {
    key: Key::K,
    modifiers: Modifiers::COMMAND,
    read: Read::Character,
    while_typing: true,
    action: Action::Notes(crate::notes::Action::FocusSearch),
}];

/// The note open, while no field has the focus: J the next card, K the one before, in the order
/// they are shown; F2 its title.
pub static EDITOR: [Binding; 3] = [
    editing(Key::J, crate::notes::Editing::Step(1)),
    editing(Key::K, crate::notes::Editing::Step(-1)),
    editing(Key::F2, crate::notes::Editing::FocusTitle),
];

const fn editing(key: Key, asked: crate::notes::Editing) -> Binding {
    Binding {
        key,
        modifiers: Modifiers::NONE,
        read: Read::Character,
        while_typing: false,
        action: Action::Notes(crate::notes::Action::Editor(asked)),
    }
}

/// The rail's, in the three areas, wherever the person moved it.
pub fn rail(bindings: &crate::services::shortcuts::Bindings) -> Binding {
    let (key, modifiers) = bindings
        .keystroke(crate::services::shortcuts::RAIL_ACTION)
        .unwrap_or((Key::B, Modifiers::COMMAND));
    Binding {
        key,
        modifiers,
        read: Read::Character,
        while_typing: true,
        action: Action::App(AppAction::ToggleRail),
    }
}

/// The HTTP area's, read while it is on screen.
pub static HTTP: [Binding; 2] = [
    Binding {
        key: Key::S,
        modifiers: Modifiers::COMMAND,
        read: Read::Character,
        while_typing: true,
        action: Action::Http(crate::http::Action::SaveActive),
    },
    Binding {
        key: Key::Enter,
        modifiers: Modifiers::COMMAND,
        read: Read::Character,
        while_typing: true,
        action: Action::Http(crate::http::Action::Send(None)),
    },
];

/// The Tools area's, read while it is on screen.
pub static TOOLS: [Binding; 1] = [Binding {
    key: Key::K,
    modifiers: Modifiers::COMMAND,
    read: Read::Character,
    while_typing: true,
    action: Action::Tools(crate::tools::Action::SearchAsked),
}];

const fn area(key: Key, area: Area) -> Binding {
    Binding {
        key,
        modifiers: Modifiers::COMMAND,
        read: Read::Position,
        while_typing: true,
        action: Action::App(AppAction::ShowArea(area)),
    }
}

/// Who reads what the widgets left of the keys, on what is on screen: the one answer the window
/// and the tests' bench both ask. A modal takes the keys, and what is under it hears none; the
/// palette lets the application's through. A modal the stack does not know of (one held in a
/// view) is seen in egui's memory.
pub fn read(state: &crate::state::AppState, ctx: &Context) -> Option<Action> {
    let unlocked = state.gate.is_open();
    let bindings = &state.settings.bindings;
    let canvas = crate::notes::canvas::shortcuts::bound_to(bindings);
    let rail = [rail(bindings)];
    let modal =
        state.dialogs.top().is_some() || ctx.memory(egui::Memory::top_modal_layer).is_some();
    let levels: &[&[Binding]] = if state.palette.is_open() {
        &[&APPLICATION]
    } else if modal {
        &[]
    } else if !unlocked {
        &[&APPLICATION]
    } else {
        match state.settings.area {
            Area::Notes if !state.modal_open() => &[&NOTES, &rail, &canvas, &APPLICATION],
            Area::Notes if !state.overlay_open() => &[&NOTES, &rail, &EDITOR, &APPLICATION],
            Area::Notes => &[&NOTES, &rail, &APPLICATION],
            Area::Http => &[&HTTP, &rail, &APPLICATION],
            Area::Tools => &[&TOOLS, &rail, &APPLICATION],
        }
    };
    dispatch(ctx, levels)
}

/// The first binding of `levels`, top level first, that a key pressed this frame and left by
/// the widgets matches. The key is consumed.
pub fn dispatch(ctx: &Context, levels: &[&[Binding]]) -> Option<Action> {
    if composing(ctx) {
        return None;
    }
    // A text field asks for the IME while it has the focus; a focused button asks for nothing.
    let typing = ctx.output(|output| output.ime.is_some());
    ctx.input_mut(|input| {
        let (at, action) = input.events.iter().enumerate().find_map(|(at, event)| {
            let Event::Key {
                key,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            levels
                .iter()
                .flat_map(|level| level.iter())
                .filter(|binding| binding.while_typing || !typing)
                .find(|binding| {
                    let pressed = match binding.read {
                        Read::Position => physical_key.unwrap_or(*key),
                        Read::Character => *key,
                    };
                    pressed == binding.key && modifiers.matches_exact(binding.modifiers)
                })
                .map(|binding| (at, binding.action.clone()))
        })?;
        input.events.remove(at);
        Some(action)
    })
}

/// Whether an input method is composing: its keys are the composition's.
fn composing(ctx: &Context) -> bool {
    let id = egui::Id::unique("keys.composing");
    let mut composing = ctx.data(|data| data.get_temp::<bool>(id).unwrap_or(false));
    ctx.input(|input| {
        for event in &input.events {
            if let Event::Ime(ime) = event {
                composing = matches!(ime, ImeEvent::Preedit { text, .. } if !text.is_empty());
            }
        }
    });
    ctx.data_mut(|data| data.insert_temp(id, composing));
    composing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::GlobalAction;

    fn key(key: Key, physical: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: Some(physical),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn escape(action: GlobalAction) -> Binding {
        Binding {
            key: Key::Escape,
            modifiers: Modifiers::NONE,
            read: Read::Character,
            while_typing: false,
            action: Action::Global(action),
        }
    }

    /// One frame: the events given, an optional focused field, then the levels read.
    struct Frame {
        events: Vec<Event>,
        field: bool,
        modal: bool,
        heard: Option<Action>,
    }

    fn run(events: Vec<Event>, field: bool, modal: bool) -> Option<Action> {
        let mut harness = crate::testing::harness().build_ui_state(
            |ui, frame: &mut Frame| {
                if frame.field {
                    let mut text = String::new();
                    let label = ui.label("Search");
                    ui.text_edit_singleline(&mut text)
                        .labelled_by(label.id)
                        .request_focus();
                }
                for event in frame.events.drain(..) {
                    ui.ctx().input_mut(|input| input.events.push(event));
                }
                let modal = [escape(GlobalAction::Quit)];
                let area = [escape(GlobalAction::NewNote)];
                let levels: Vec<&[Binding]> = if frame.modal {
                    vec![&modal, &area, &APPLICATION]
                } else {
                    vec![&area, &APPLICATION]
                };
                frame.heard = frame.heard.take().or(dispatch(ui.ctx(), &levels));
            },
            Frame {
                events: Vec::new(),
                field,
                modal,
                heard: None,
            },
        );
        harness.run();
        harness.state_mut().events = events;
        harness.step();
        harness.state().heard.clone()
    }

    #[test]
    fn escape_goes_to_the_modal_before_the_area() {
        let pressed = || vec![key(Key::Escape, Key::Escape, Modifiers::NONE)];

        assert_eq!(
            run(pressed(), false, true),
            Some(Action::Global(GlobalAction::Quit))
        );
        assert_eq!(
            run(pressed(), false, false),
            Some(Action::Global(GlobalAction::NewNote))
        );
    }

    #[test]
    fn an_area_key_is_read_by_position_whatever_the_layout_types() {
        // AZERTY: the key at the place of « 1 » types « & », which egui names after its place.
        let ampersand = key(Key::Num1, Key::Num1, Modifiers::COMMAND);

        assert_eq!(
            run(vec![ampersand], false, false),
            Some(Action::App(AppAction::ShowArea(Area::Notes)))
        );
    }

    #[test]
    fn while_typing_only_the_marked_entries_are_read() {
        let escape = || vec![key(Key::Escape, Key::Escape, Modifiers::NONE)];
        let tools = || vec![key(Key::Num2, Key::Num2, Modifiers::COMMAND)];

        assert_eq!(run(escape(), true, false), None);
        assert_eq!(
            run(tools(), true, false),
            Some(Action::App(AppAction::ShowArea(Area::Tools)))
        );
    }

    #[test]
    fn an_extra_modifier_is_another_key() {
        let shifted = key(Key::Num1, Key::Num1, Modifiers::COMMAND | Modifiers::SHIFT);

        assert_eq!(run(vec![shifted], false, false), None);
    }

    #[test]
    fn a_composition_keeps_its_keys() {
        let events = vec![
            Event::Ime(ImeEvent::Preedit {
                text: "か".to_string(),
                active_range_chars: None,
            }),
            key(Key::Escape, Key::Escape, Modifiers::NONE),
        ];

        assert_eq!(run(events, false, false), None);
    }

    #[test]
    fn a_key_taken_is_consumed() {
        let ctx = Context::default();
        let mut input = egui::RawInput::default();
        input
            .events
            .push(key(Key::Escape, Key::Escape, Modifiers::NONE));
        let area = [escape(GlobalAction::NewNote)];
        let mut output = ctx.run_ui(input, |ui| {
            assert!(dispatch(ui.ctx(), &[&area]).is_some());
            assert!(dispatch(ui.ctx(), &[&area]).is_none(), "taken once");
        });
        output.textures_delta.clear();
    }

    /// What `read` answers to a keystroke, on the state given.
    fn heard(state: &crate::state::AppState, pressed: Event) -> Option<Action> {
        let ctx = Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(pressed);
        let mut answer = None;
        let mut output = ctx.run_ui(input, |ui| answer = read(state, ui.ctx()));
        output.textures_delta.clear();
        answer
    }

    fn unlocked() -> crate::state::held::Held {
        crate::state::held::held(crate::testing::unlocked())
    }

    fn ctrl(letter: Key) -> Event {
        key(letter, letter, Modifiers::COMMAND)
    }

    fn bare(letter: Key) -> Event {
        key(letter, letter, Modifiers::NONE)
    }

    const ELSEWHERE: Action = Action::App(AppAction::ShowArea(Area::Tools));

    #[test]
    fn each_area_hears_its_own_keys_and_the_application_s() {
        let mut held = unlocked();
        for (area, pressed, answer) in [
            (Area::Notes, ctrl(Key::K), Some(NOTES[0].action.clone())),
            (Area::Tools, ctrl(Key::K), Some(TOOLS[0].action.clone())),
            (Area::Http, ctrl(Key::K), None),
            (Area::Http, ctrl(Key::S), Some(HTTP[0].action.clone())),
            (Area::Http, ctrl(Key::Enter), Some(HTTP[1].action.clone())),
            (Area::Notes, ctrl(Key::S), None),
            (Area::Tools, ctrl(Key::Enter), None),
        ] {
            held.state.settings.area = area;
            assert_eq!(heard(&held.state, pressed), answer, "{area:?}");
            assert_eq!(
                heard(&held.state, ctrl(Key::Num2)),
                Some(ELSEWHERE),
                "{area:?}"
            );
            assert_eq!(
                heard(&held.state, ctrl(Key::B)),
                Some(Action::App(AppAction::ToggleRail)),
                "{area:?}"
            );
        }
    }

    #[test]
    fn before_the_library_is_open_only_the_application_hears() {
        let state =
            crate::state::AppState::new(crate::services::preferences::Preferences::default(), true);

        assert_eq!(heard(&state, ctrl(Key::K)), None);
        assert_eq!(heard(&state, ctrl(Key::B)), None);
        assert_eq!(heard(&state, ctrl(Key::Num2)), Some(ELSEWHERE));
    }

    #[test]
    fn a_modal_keeps_the_keys_from_all_that_is_under_it() {
        let mut held = unlocked();
        held.state.dialogs.open(
            crate::widgets::Layer::App,
            egui::Id::unique("a-modal"),
            None,
        );

        for pressed in [ctrl(Key::K), ctrl(Key::Num2), bare(Key::J)] {
            assert_eq!(heard(&held.state, pressed), None);
        }
    }

    /// A modal held in a view: the stack does not know of it, egui does.
    #[test]
    fn a_modal_only_egui_knows_of_keeps_the_keys_too() {
        let held = unlocked();
        let ctx = Context::default();
        let mut answers = Vec::new();
        for pass in 0..2 {
            let mut input = egui::RawInput::default();
            input.events.push(ctrl(Key::Num2));
            let mut output = ctx.run_ui(input, |ui| {
                if pass == 1 {
                    answers.push(read(&held.state, ui.ctx()));
                }
                egui::Modal::new(egui::Id::unique("in-a-view"))
                    .show(ui.ctx(), |ui| ui.label("kept"));
            });
            output.textures_delta.clear();
        }
        assert_eq!(answers, [None]);
    }

    #[test]
    fn the_palette_lets_the_application_s_keys_through() {
        let mut held = unlocked();
        held.state.palette.open(&held.backend, false);
        held.settle();

        assert_eq!(heard(&held.state, ctrl(Key::Num2)), Some(ELSEWHERE));
        assert_eq!(heard(&held.state, ctrl(Key::K)), None);
    }

    /// The canvas's keys are the cards'; with a note open, J and K are the note's.
    #[test]
    fn the_canvas_hears_its_keys_until_a_note_is_open() {
        let (backend, profile) = crate::testing::unlocked();
        let id = crate::testing::note(&backend, "psql").id.clone();
        let mut held = crate::state::held::held((backend, profile));
        let pin = Action::Notes(crate::notes::Action::Canvas(
            crate::notes::canvas::shortcuts::CanvasKey::Pin,
        ));
        assert_eq!(heard(&held.state, bare(Key::P)), Some(pin));
        assert_eq!(heard(&held.state, bare(Key::J)), None);

        held.notes(crate::notes::Action::OpenNote(id));
        assert!(held.state.editor.is_open());
        assert_eq!(heard(&held.state, bare(Key::P)), None);
        assert_eq!(
            heard(&held.state, bare(Key::J)),
            Some(EDITOR[0].action.clone())
        );

        held.notes(crate::notes::Action::Trash(crate::notes::Trash::Open));
        assert_eq!(
            heard(&held.state, bare(Key::J)),
            None,
            "the trash is over the note"
        );
        assert_eq!(heard(&held.state, ctrl(Key::K)), None);
    }

    #[test]
    fn the_rail_answers_on_the_key_it_was_moved_to() {
        let mut held = unlocked();
        held.state
            .settings
            .bindings
            .set(crate::services::shortcuts::RAIL_ACTION, "Ctrl+L".to_owned());

        assert_eq!(
            heard(&held.state, ctrl(Key::L)),
            Some(Action::App(AppAction::ToggleRail))
        );
        assert_eq!(heard(&held.state, ctrl(Key::B)), None);
    }

    #[test]
    fn a_composition_ended_gives_the_keys_back() {
        let ime = |text: &str| {
            Event::Ime(ImeEvent::Preedit {
                text: text.to_owned(),
                active_range_chars: None,
            })
        };
        let area = [escape(GlobalAction::NewNote)];
        let ctx = Context::default();
        let mut answers = Vec::new();
        for events in [
            vec![ime("か")],
            vec![bare(Key::Escape)],
            vec![ime("")],
            vec![bare(Key::Escape)],
        ] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                answers.push(dispatch(ui.ctx(), &[&area]).is_some());
            });
            output.textures_delta.clear();
        }
        assert_eq!(answers, [false, false, false, true]);
    }
}
