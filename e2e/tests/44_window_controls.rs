//! The window's own controls at the end of the title bar, the system's frame gone: maximise then
//! restore, remembered by the next launch; minimise; close, which ends the application with
//! « Close to tray » off (`43_close_to_tray` holds the close with it on). Maximised is the
//! system's answer — under Linux the window manager's — read from the control's name. macOS
//! keeps its own three buttons: nothing here runs there.
#![cfg(not(target_os = "macos"))]

use std::path::Path;

use e2e::{App, step};

fn maximized_on_disk(profile: &Path) -> bool {
    platform::window::read(&profile.join("window.json"))
        .expect("the geometry is kept")
        .maximized
}

fn name_of(app: &mut App, author_id: &str) -> String {
    app.tree()
        .text(author_id)
        .unwrap_or_else(|| panic!("{author_id} is named"))
}

#[test]
fn maximised_then_restored_and_the_next_launch_remembers() {
    let profile = tempfile::tempdir().unwrap();
    let mut app = App::launch("44_window_controls", profile.path());
    app.wait_for("window-maximize");
    let maximize = name_of(&mut app, "window-maximize");

    step("maximised, the control names the restore", || {
        app.click("window-maximize");
        app.eventually("the window is maximised", |tree| {
            tree.text("window-maximize")
                .is_some_and(|name| name != maximize)
        });
        app.capture("maximised");
    });

    let mut app = app.relaunch();
    step("the next launch opens maximised", || {
        assert!(maximized_on_disk(profile.path()));
        app.eventually("the window comes back maximised", |tree| {
            tree.text("window-maximize")
                .is_some_and(|name| name != maximize)
        });
    });

    step("restored, the control names the maximise again", || {
        app.click("window-maximize");
        app.eventually("the window is restored", |tree| {
            tree.text("window-maximize").as_deref() == Some(maximize.as_str())
        });
    });

    app.quit();
    assert!(!maximized_on_disk(profile.path()));
}

#[test]
fn minimised_it_goes_out_of_sight_and_a_launch_brings_it_back() {
    let profile = tempfile::tempdir().unwrap();
    let mut app = App::launch("44_window_controls", profile.path());
    app.wait_for("window-minimize");
    let before: u32 = app
        .tree()
        .text("window-put-away")
        .and_then(|count| count.parse().ok())
        .expect("the e2e flavour counts the window put away");

    app.click("window-minimize");
    app.launch_again();

    let once_more = (before + 1).to_string();
    app.eventually("the window went out of sight once, and is back", |tree| {
        tree.has("window-shown") && tree.text("window-put-away").as_deref() == Some(&once_more)
    });
    app.quit();
}

#[test]
fn with_the_preference_off_close_ends_the_application() {
    let profile = tempfile::tempdir().unwrap();
    std::fs::write(
        profile.path().join("preferences.json"),
        r#"{ "devnotes.closeToTray": "false" }"#,
    )
    .unwrap();
    let mut app = App::launch("44_window_controls", profile.path());
    app.wait_for("window-close");

    app.click("window-close");
    app.ended();
}
