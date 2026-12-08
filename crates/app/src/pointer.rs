//! The `e2e` flavour's pointer is the driver's alone, and a click of it is a click however long
//! its press. The system's pointer — a hand on the mouse, or what the window manager reports as
//! the window comes back — would land between a press and its release, and egui would read a
//! drag; so would a press held past egui's 0.8 s, which a frame of a busy runner outlasts.

use egui::{Context, Event, RawInput};

pub(crate) fn attach(ctx: &Context) {
    ctx.options_mut(|options| options.input_options.max_click_duration = f64::INFINITY);
}

/// Called before the inspection plugin adds the driver's events to the frame.
pub(crate) fn drop_system_pointer(raw_input: &mut RawInput) {
    raw_input.events.retain(|event| {
        !matches!(
            event,
            Event::PointerMoved(_)
                | Event::MouseMoved(_)
                | Event::PointerButton { .. }
                | Event::PointerGone
                | Event::MouseWheel { .. }
                | Event::Touch { .. }
        )
    });
}
