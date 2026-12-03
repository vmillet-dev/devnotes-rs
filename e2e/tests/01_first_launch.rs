//! A blank profile: the gate creates the library, then a real relaunch unlocks it.

use e2e::{App, PASSPHRASE, step};

#[test]
fn first_launch() {
    let mut app = App::first_launch("01_first_launch");

    step("a blank profile opens on the gate, asking the phrase twice", || {
        app.gate().expect_new_phrase_asked("the phrase is asked twice");
        app.expect_silent_terminal("the launch wrote nothing in the terminal");
        app.capture("gate-create");
    });

    // Typed in two goes: the start alone is under the floor of twelve characters.
    let (start, rest) = PASSPHRASE.split_at(7);

    step("a phrase under twelve characters cannot be chosen", || {
        app.gate().type_phrase(start);
        app.gate().confirm_phrase(start);
        app.gate().expect_phrase_refused("the button stays out of reach");
    });

    step("a long enough phrase, twice, creates the library and opens it on its samples", || {
        app.gate().type_phrase(rest);
        app.gate().confirm_phrase(rest);
        app.gate().submit();
        app.notes().expect_samples("the sample notes are on the screen");
        app.capture("first-launch-samples");
    });

    step("a relaunch asks for the phrase once", || {
        app.relaunch();
        app.gate().expect_phrase_asked("the phrase is asked once");
    });

    step("a wrong phrase is refused and says so", || {
        app.gate().try_phrase("not the phrase");
        app.gate().expect_wrong_phrase("the gate says the phrase is wrong");
        app.capture("gate-wrong");
    });

    step("the phrase chosen opens the library, its samples seeded once", || {
        app.gate().unlock(PASSPHRASE);
        app.notes().expect_samples("the sample notes are on the screen");
    });

    app.quit();
}
