//! Journey 1, « First day »: a machine where DevNotes never ran. The gate makes the library, a real
//! relaunch opens it, and the samples are walked as their own list proposes.

use e2e::{App, JsonView, PASSPHRASE, Sample, Shortcut, step};

#[test]
fn first_day() {
    let mut app = App::first_launch("01_first_day");

    making_the_library(&mut app);
    coming_back(&mut app);
    first_tour(&mut app);
    the_documentation(&mut app);

    app.quit();
}

fn making_the_library(app: &mut App) {
    // Typed in two goes: the start alone is under the floor of twelve characters.
    let (start, rest) = PASSPHRASE.split_at(7);

    step("the first launch asks to protect the library, and says nothing in the terminal", || {
        app.gate().expect_new_phrase_asked("the phrase is asked twice");
        app.expect_silent_terminal("the launch wrote nothing in the terminal");
        app.capture("gate");
    });

    step("a phrase under twelve characters is refused", || {
        app.gate().type_phrase(start);
        app.gate().confirm_phrase(start);
        app.gate().expect_phrase_refused("the button stays out of reach");
    });

    step("two phrases that differ are refused", || {
        app.gate().type_phrase(rest);
        app.gate().expect_phrases_differ("the gate says the two phrases differ");
    });

    step("a good phrase, twice, opens the notes on their samples", || {
        app.gate().confirm_phrase(rest);
        app.gate().submit();
        app.notes().expect_samples("the sample notes are on the screen");
        app.capture("samples");
    });
}

fn coming_back(app: &mut App) {
    step("quit and started again, DevNotes asks for the phrase, once", || {
        app.relaunch();
        app.gate().expect_phrase_asked("the phrase is asked once");
    });

    step("a wrong phrase is refused, and nothing opens", || {
        app.gate().try_phrase("not the phrase");
        app.gate().expect_wrong_phrase("the gate says the phrase is wrong");
    });

    step("the right one opens the library, its samples seeded once", || {
        app.gate().unlock(PASSPHRASE);
        app.notes().expect_samples("the sample notes are on the screen");
    });
}

fn first_tour(app: &mut App) {
    step("a sample opens from its card", || {
        app.notes().open(Sample::Welcome);
        app.editor().expect_note_open("the welcome is read formatted");
        app.editor().close();
    });

    step("« psql connection » is copied with its fields filled", || {
        app.notes().copy_filled(Sample::PsqlConnection);
        app.fields().type_value(0, "db.internal");
        app.fields().copy();
        app.clipboard()
            .expect_saying("psql -h db.internal -p 5432", "the connection is copied, filled");
    });

    step("the API response opens as a graph", || {
        app.notes().open(Sample::ApiResponse);
        app.editor().show_json_as(JsonView::Graph);
        app.editor().expect_graph("the response is drawn as a graph");
        app.editor().close();
    });

    step("a word is found in « Release day »", || {
        app.notes().open(Sample::ReleaseDay);
        app.editor().find("kubectl");
        app.editor().expect_matches("1 / 1", "the word is found once");
        app.editor().close_find();
        app.editor().close();
    });

    step("the snippet to format is formatted", || {
        app.notes().open(Sample::SnippetToFormat);
        app.press(Shortcut::Format);
        app.editor().expect_several_lines("the code is laid out");
        app.editor().close();
    });

    step("an item of « Things to try » is ticked from its card", || {
        app.notes().tick_on_card(Sample::ThingsToTry, 0);
        app.notes()
            .expect_progress(Sample::ThingsToTry, "1/9", "the card counts one thing tried");
    });
}

fn the_documentation(app: &mut App) {
    step("the documentation opens without the network, each page of its kind", || {
        app.help().open_documentation();
        app.help().expect_documentation("its eleven pages are listed");
        app.capture("documentation");
        app.help()
            .expect_every_page_read("each page has its sections, the overview its cards");
    });

    step("Esc goes back to the notes", || {
        app.press(Shortcut::Escape);
        app.notes().expect_card(Sample::Welcome, "the notes are where they were left");
    });
}
