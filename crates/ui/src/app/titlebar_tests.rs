//! The title bar is the window's: its controls, its empty space and the window's edges ask the
//! system what its own frame did. macOS keeps its own buttons and edges.
#![cfg(not(target_os = "macos"))]

use egui::{Pos2, ResizeDirection, ViewportCommand as Command, ViewportId, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::DevNotesApp;
use super::tests::{click, commands, open_library, present, settle, startup};

const SIZE: egui::Vec2 = egui::vec2(1100.0, 720.0);
/// On the bar, away from its menus and its toggle: under the name.
const EMPTY: Pos2 = pos2(700.0, 19.0);

fn window(directory: &std::path::Path) -> Harness<'static, DevNotesApp> {
    let mut startup = startup(directory);
    // Its controls are named in the language on screen, the machine's otherwise.
    startup.preferences.set("devnotes.locale", "en");
    // A frame a sixtieth of a second, as on screen: two clicks a step apart are one double click.
    let mut harness = Harness::builder()
        .with_size(SIZE)
        .with_step_dt(1.0 / 60.0)
        .build_eframe(|cc| DevNotesApp::new(cc, startup).unwrap());
    settle(&mut harness);
    harness
}

fn rect_of(harness: &Harness<'_, DevNotesApp>, author_id: &str) -> egui::Rect {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .rect()
}

fn label_of(harness: &Harness<'_, DevNotesApp>, author_id: &str) -> String {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .accesskit_node()
        .label()
        .unwrap_or_default()
}

fn press(harness: &mut Harness<'_, DevNotesApp>, at: Pos2, pressed: bool) {
    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
}

/// What the pointer does in one frame, and what that frame asked of the window.
fn pointer(harness: &mut Harness<'_, DevNotesApp>, at: Pos2, presses: &[bool]) -> Vec<Command> {
    harness.event(egui::Event::PointerMoved(at));
    for pressed in presses {
        press(harness, at, *pressed);
    }
    harness.step();
    commands(harness)
}

fn click_at(harness: &mut Harness<'_, DevNotesApp>, author_id: &str) -> Vec<Command> {
    let at = rect_of(harness, author_id).center();
    pointer(harness, at, &[]);
    pointer(harness, at, &[true, false])
}

fn maximized(harness: &mut Harness<'_, DevNotesApp>) {
    harness
        .input_mut()
        .viewports
        .entry(ViewportId::ROOT)
        .or_default()
        .maximized = Some(true);
    settle(harness);
}

#[test]
fn the_three_controls_end_the_bar_named_and_at_least_24_by_24() {
    let directory = tempfile::tempdir().unwrap();
    let harness = window(directory.path());

    let ids = ["window-minimize", "window-maximize", "window-close"];
    let rects: Vec<egui::Rect> = ids.iter().map(|id| rect_of(&harness, id)).collect();
    let names: Vec<String> = ids.iter().map(|id| label_of(&harness, id)).collect();

    assert_eq!(names, ["Minimize", "Maximize", "Close"]);
    assert!((rects[2].right() - SIZE.x).abs() < 0.5, "{rects:?}");
    for rect in &rects {
        assert!(rect.top().abs() < 0.5, "{rect:?}");
        assert!(rect.width() >= 24.0 && rect.height() >= 24.0, "{rect:?}");
    }
    assert!(rects[0].right() <= rects[1].left() && rects[1].right() <= rects[2].left());
    assert!(rect_of(&harness, "theme-toggle").right() < rects[0].left());
}

#[test]
fn each_control_asks_the_window_what_the_systems_button_did() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = window(directory.path());

    assert!(click_at(&mut harness, "window-minimize").contains(&Command::Minimized(true)));
    assert!(click_at(&mut harness, "window-maximize").contains(&Command::Maximized(true)));
    // The very command the close button's event becomes: `close_asked` takes it from there.
    assert!(click_at(&mut harness, "window-close").contains(&Command::Close));
}

#[test]
fn maximised_the_control_names_and_does_the_restore() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = window(directory.path());
    maximized(&mut harness);

    assert_eq!(label_of(&harness, "window-maximize"), "Restore");
    assert!(click_at(&mut harness, "window-maximize").contains(&Command::Maximized(false)));
}

#[test]
fn a_double_click_on_the_empty_bar_maximises() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = window(directory.path());

    pointer(&mut harness, EMPTY, &[]);
    pointer(&mut harness, EMPTY, &[true, false]);
    let asked = pointer(&mut harness, EMPTY, &[true, false]);

    assert!(asked.contains(&Command::Maximized(true)), "{asked:?}");
}

#[test]
fn a_press_that_moves_on_the_empty_bar_moves_the_window() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = window(directory.path());

    pointer(&mut harness, EMPTY, &[]);
    pointer(&mut harness, EMPTY, &[true]);
    let asked = pointer(&mut harness, EMPTY + egui::vec2(30.0, 4.0), &[]);

    assert!(asked.contains(&Command::StartDrag), "{asked:?}");
}

#[test]
fn the_menus_keep_their_clicks() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = window(directory.path());

    let asked = click_at(&mut harness, "about-open");
    settle(&mut harness);

    assert!(present(&harness, "about-documentation"), "the menu opened");
    assert!(
        !asked
            .iter()
            .any(|command| matches!(command, Command::StartDrag | Command::Maximized(_))),
        "{asked:?}"
    );
}

#[test]
fn a_press_on_an_edge_resizes_from_it_unless_the_window_fills_the_screen() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = window(directory.path());

    pointer(&mut harness, pos2(1.0, 360.0), &[]);
    let west = pointer(&mut harness, pos2(1.0, 360.0), &[true]);
    assert!(west.contains(&Command::BeginResize(ResizeDirection::West)));
    press(&mut harness, pos2(1.0, 360.0), false);
    let corner_at = SIZE.to_pos2() - egui::vec2(2.0, 2.0);
    pointer(&mut harness, corner_at, &[]);
    let corner = pointer(&mut harness, corner_at, &[true]);
    assert!(corner.contains(&Command::BeginResize(ResizeDirection::SouthEast)));
    press(&mut harness, SIZE.to_pos2(), false);

    maximized(&mut harness);
    pointer(&mut harness, pos2(1.0, 360.0), &[]);
    let asked = pointer(&mut harness, pos2(1.0, 360.0), &[true]);
    assert!(
        !asked
            .iter()
            .any(|command| matches!(command, Command::BeginResize(_))),
        "{asked:?}"
    );
}

/// As the system's frame: a dialog open does not hold the window.
#[test]
fn under_a_modal_the_controls_still_answer() {
    let directory = tempfile::tempdir().unwrap();
    let mut harness = open_library(directory.path());
    click(&mut harness, "trash-open");
    assert!(present(&harness, "trash-close"));

    assert!(click_at(&mut harness, "window-minimize").contains(&Command::Minimized(true)));
}
