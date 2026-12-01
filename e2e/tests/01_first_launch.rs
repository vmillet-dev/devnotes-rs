//! A blank profile: the gate creates the library, then a real relaunch unlocks it.

use e2e::{App, PASSPHRASE, step};

#[test]
fn first_launch() {
    let profile = tempfile::tempdir().unwrap();
    let terminal = tempfile::NamedTempFile::new().unwrap();
    let mut app = App::launch_writing_to("01_first_launch", profile.path(), terminal.path());
    // Typed in two goes: the start alone is under the floor of twelve characters.
    let (start, rest) = PASSPHRASE.split_at(7);

    step(
        "a blank profile opens on the gate, asking the phrase twice",
        || {
            app.wait_for("vault-confirmation");
            assert!(!app.has("area-switch"));
            app.capture("gate-create");
        },
    );

    // Only Linux is launched from a terminal often enough for its lines to be read as faults.
    // Mesa's pair about DRI3 is Xvfb's, which has none: no desktop's X server lacks it.
    step("the launch wrote nothing in the terminal", || {
        let said = std::fs::read_to_string(terminal.path()).unwrap();
        let faults: Vec<&str> = said
            .lines()
            .filter(|line| !(line.starts_with("libEGL warning:") && line.contains("DRI3")))
            .collect();
        if cfg!(target_os = "linux") {
            assert!(faults.is_empty(), "the launch wrote:\n{said}");
        }
    });

    step("a phrase under twelve characters cannot be chosen", || {
        app.fill("vault-passphrase", start);
        app.fill("vault-confirmation", start);
        app.eventually("the submit is disabled", |tree| {
            tree.find("vault-submit")
                .is_some_and(egui::accesskit::Node::is_disabled)
        });
    });

    step(
        "a long enough phrase, twice, creates the library and opens it",
        || {
            app.fill("vault-passphrase", rest);
            app.fill("vault-confirmation", rest);
            app.click("vault-submit");
            app.wait_for("area-notes");
            assert!(app.has("area-switch"));
        },
    );

    // Nothing compares a seeded word: the samples are in the system's language.
    step(
        "a new library opens on its six samples, one left out of the folders",
        || {
            app.eventually("the six cards are drawn", |tree| {
                tree.count("note-card") == 6
            });
            assert_eq!(app.tree().count("note-card-folder"), 5);
            assert!(!app.has("error-banner"));
            app.capture("first-launch-samples");
        },
    );

    let mut app = app.relaunch();

    step("a relaunch asks for the phrase once", || {
        app.wait_for("vault-passphrase");
        assert!(!app.has("vault-confirmation"));
    });

    step("a wrong phrase is refused and says so", || {
        app.fill("vault-passphrase", "not the phrase");
        app.click("vault-submit");
        app.eventually("the problem line speaks", |tree| {
            tree.text("vault-problem")
                .is_some_and(|said| !said.is_empty())
        });
        assert!(!app.has("area-notes"));
        app.capture("gate-wrong");
    });

    step(
        "the phrase chosen opens the library, its samples seeded once",
        || {
            app.fill("vault-passphrase", PASSPHRASE);
            app.click("vault-submit");
            app.wait_for("area-notes");
            app.eventually("the six cards are drawn", |tree| {
                tree.count("note-card") == 6
            });
        },
    );

    app.quit();
}
