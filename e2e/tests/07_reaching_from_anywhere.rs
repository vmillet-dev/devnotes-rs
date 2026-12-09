//! Journey 7, « Reaching the application from anywhere »: a second launch, the palette, the
//! clipboard, the keys of the whole machine and the tray, with the window in sight, put away or
//! minimised — the same on every system.

use e2e::{App, Area, Global, Sample, Screen, Switch, TrayEntry, step};

const SNIPPET: &str = "Jump host";
const NOTHING: &str = "zq nothing is called this";
const WORDS: &str = "captured from elsewhere";
/// macOS keeps its own buttons, its « minimise » among them, out of a journey's reach: closing with
/// « Close to tray » is what minimises there.
const OWN_BUTTONS: bool = !cfg!(target_os = "macos");

#[test]
fn reaching_from_anywhere() {
    let mut app = App::open_with_a_tray("07_reaching_from_anywhere");
    step("a snippet and a request to reach", || {
        app.notes().write_snippet(SNIPPET, "ssh {{host}} -p {{port=22}}");
        app.window().go_to(Area::Http);
        app.http().new_collection("Shop");
        app.http().new_request("Shop", "Checkout");
        app.window().go_to(Area::Notes);
    });

    a_second_launch(&mut app);
    the_palette(&mut app);
    from_the_machine(&mut app);
    put_away(&mut app);
    the_tray(&mut app);
    without_the_tray(app);
}

fn a_second_launch(app: &mut App) {
    step("a second launch hands over to the running window, and ends", || {
        app.window().start_again();
        app.expect(Screen::in_sight, "the one window is on the screen");
        app.notes().expect_card(SNIPPET, "the library is as it was, still open");
    });
}

fn the_palette(app: &mut App) {
    step("the palette opens from the window's key, narrows, and opens a note on Enter", || {
        app.palette().open();
        app.expect(|s| !s.palette_answers().is_empty(), "the recent notes are listed");
        app.capture("palette");
        app.palette().search("withRetry");
        app.expect_eq(|s| s.palette_answers().len(), 1, "one note answers");
        app.palette().choose_first();
        app.editor().expect_code_open("the note is open");
        app.editor().close();
    });

    step("it copies a note, asking for its fields", || {
        app.press_global(Global::Palette);
        app.expect(Screen::palette_has_keyboard, "a second launch opens it too");
        app.palette().search(SNIPPET);
        app.expect(
            |s| {
                let answers = s.palette_answers();
                answers.len() == 1 && answers[0].contains(SNIPPET)
            },
            "the snippet alone answers",
        );
        app.palette().copy_first();
        app.expect(Screen::fields_asked, "the form asks for the fields");
        app.fields().type_value(0, "db.internal");
        app.fields().copy();
        app.clipboard().expect("ssh db.internal -p 22", "the snippet is copied, filled");
    });

    step("a name nothing has becomes a new note", || {
        app.palette().open();
        app.palette().search(NOTHING);
        app.expect(Screen::palette_offers_a_note, "a note of that name is offered");
        app.palette().choose_first();
        app.editor().expect_title(NOTHING, "the note is open, named so");
        app.editor().close();
        app.notes().expect_card(NOTHING, "it has its card");
    });

    step("« > » lists the commands", || {
        app.palette().open();
        app.palette().search(">");
        app.expect(|s| s.palette_answers().len() >= 5 && s.palette_groups() > 0, "the commands are listed");
        app.palette().close();
    });

    step("« @ » chooses where to search, the notes of one space included", || {
        app.rail().new_space("Annex");
        app.notes().write_snippet("Annex door", "open sesame");
        app.rail().show_all_spaces();
        app.palette().open();
        app.palette().narrow_to("@Annex");
        app.expect(
            |s| {
                let answers = s.palette_answers();
                answers.len() == 1 && answers[0].contains("Annex door")
            },
            "the space's one note is listed",
        );
        app.palette().close();
    });

    step("« # » lists the notes of a tag", || {
        app.notes().open(SNIPPET);
        app.editor().add_tag("quokka");
        app.editor().close();
        app.palette().open();
        app.palette().narrow_to("#quokka");
        app.expect(
            |s| {
                let answers = s.palette_answers();
                answers.len() == 1 && answers[0].contains(SNIPPET)
            },
            "the one note with the tag is listed",
        );
        app.palette().close();
    });

    step("it finds requests, tools and spaces too", || {
        app.palette().open();
        app.palette().search("Checkout");
        app.expect(
            |s| s.palette_answers().iter().any(|answer| answer.contains("Checkout")),
            "the request is found",
        );
        app.palette().search("base64");
        app.expect(
            |s| s.palette_answers().iter().any(|answer| answer.contains("Base64")),
            "the tool is found",
        );
        app.palette().search("Annex");
        app.expect(
            |s| s.palette_answers().iter().any(|answer| answer.contains("Annex")),
            "the space is found, with its note",
        );
        app.palette().close();
    });
}

fn from_the_machine(app: &mut App) {
    step("the clipboard is captured into a note", || {
        app.notes().write_snippet("Source", WORDS);
        app.notes().copy("Source");
        app.clipboard().expect(WORDS, "the words are on the clipboard");
        app.press_global(Global::PasteFromClipboard);
        app.rich().expect_text(WORDS, "a note holds them");
        app.editor().close();
    });

    step("a new empty note opens", || {
        app.press_global(Global::NewNote);
        app.editor().expect_title("", "an empty note is open");
        app.editor().close();
    });
}

fn put_away(app: &mut App) {
    step(
        "closed with « Close to tray » on, the application stays, and a second launch brings it back",
        || {
            app.window().close_to_tray();
            app.window().start_again();
            app.window().expect_back("the window went away once, and is back");
            app.notes().expect_card(SNIPPET, "the library is still open");
        },
    );

    step("the keys of the machine answer with the window put away", || {
        app.window().close_to_tray();
        app.press_global(Global::Palette);
        app.window().expect_back("the window is back");
        app.expect(Screen::palette_has_keyboard, "the palette over it");
        app.palette().close();
        app.window().close_to_tray();
        app.press_global(Global::NewNote);
        app.window().expect_back("the window is back");
        app.editor().expect_title("", "an empty note is open");
        app.editor().close();
        app.window().close_to_tray();
        app.press_global(Global::PasteFromClipboard);
        app.window().expect_back("the window is back");
        app.rich().expect_text(WORDS, "a note holds the clipboard");
        app.editor().close();
    });

    if !OWN_BUTTONS {
        step("macOS has its own « minimise »: closing minimised, and the keys answered", || {
            app.expect(|s| !s.own_window_controls(), "the application draws none of its own");
        });
        return;
    }

    step("they answer with it minimised", || {
        app.window().minimize();
        app.press_global(Global::Palette);
        app.window().expect_back("the window is back");
        app.expect(Screen::palette_has_keyboard, "the palette over it");
        app.palette().close();
        app.window().minimize();
        app.press_global(Global::NewNote);
        app.window().expect_back("the window is back");
        app.editor().leave_by_escape();
    });

    step("with « Minimize to tray » on, minimising puts it away too", || {
        app.prefs().change(|prefs| prefs.flip(Switch::MinimizeToTray));
        app.window().minimize_to_tray();
        app.window().start_again();
        app.window().expect_back("a second launch brings it back");
        app.prefs().change(|prefs| prefs.flip(Switch::MinimizeToTray));
    });
}

fn the_tray(app: &mut App) {
    step("« Palette », « New note » and « Paste from clipboard » do what they say", || {
        app.window().close_to_tray();
        app.tray().choose(TrayEntry::Palette);
        app.window().expect_back("the window is back");
        app.expect(Screen::palette_has_keyboard, "the palette over it");
        app.palette().close();
        app.window().close_to_tray();
        app.tray().choose(TrayEntry::NewNote);
        app.window().expect_back("the window is back");
        app.editor().expect_title("", "an empty note is open");
        app.editor().close();
        app.window().close_to_tray();
        app.tray().choose(TrayEntry::PasteFromClipboard);
        app.window().expect_back("the window is back");
        app.rich().expect_text(WORDS, "a note holds the clipboard");
    });

    step("the tray's « Open » brings the window back as it was", || {
        app.window().close_to_tray();
        app.tray().choose(TrayEntry::Open);
        app.window().expect_back("the window is back");
        app.rich().expect_text(WORDS, "the note is still open");
        app.editor().close();
    });
}

fn without_the_tray(mut app: App) {
    step("« Quit » ends the application, its window out of sight", || {
        app.window().close_to_tray();
        app.tray().choose(TrayEntry::Quit);
        app.start_after_the_end();
        app.notes().expect_card(SNIPPET, "the library is as it was left");
    });

    step("with « Close to tray » off, closing ends it, and the library is found as it was", || {
        app.prefs().change(|prefs| prefs.flip(Switch::CloseToTray));
        app.window().close_for_good();
        app.start_after_the_end();
        app.notes().expect_card(Sample::Welcome, "the library is as it was left");
    });

    app.quit();
}
