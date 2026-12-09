//! Journey 3, « Keeping, correcting and losing a note »: pinned and dated, its files, its versions,
//! deleted and taken back.

use e2e::{App, Key, QuickFilter, RichTool, Sample, Screen, Shortcut, step};

const NOTE: &str = "Nightly dump";
const SAMPLES: usize = 6;
const DIAGRAM: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120"><rect width="200" height="120" fill="#e5484d"/></svg>"##;
/// One byte past the 10 MB a file may weigh.
const TOO_HEAVY: usize = 10 * 1024 * 1024 + 1;

#[test]
fn keeping_a_note() {
    let mut app = App::open("03_keeping_a_note");
    app.window().widen();
    step("a snippet to keep", || app.notes().write_snippet(NOTE, "pg_dump one"));

    on_top(&mut app);
    with_its_files(&mut app);
    and_its_versions(&mut app);
    its_sections(&mut app);
    deleted_and_taken_back(&mut app);
    in_the_trash(&mut app);

    app.quit();
}

fn on_top(app: &mut App) {
    step("pinned, given a priority from its digit and a due date, it sorts on top", || {
        app.notes().go_to_card(NOTE);
        app.press(Shortcut::CardKey(Key::P));
        app.press(Shortcut::CardKey(Key::Num4));
        app.notes().clear_search();
        app.expect(
            |s| {
                s.cards()
                    .first()
                    .is_some_and(|card| card.is(NOTE) && card.pinned && card.prioritised)
            },
            "it is the first card, pinned, with its priority",
        );
        app.notes().open(NOTE);
        app.editor().choose_due_tomorrow();
        app.editor().close();
    });

    step("« Untriaged » finds it, and « Pinned » too", || {
        app.notes().filter(QuickFilter::Untriaged);
        app.notes().expect_cards(2, "the two notes with a due date are listed");
        app.notes().expect_card(NOTE, "this one is among them");
        app.notes().filter(QuickFilter::Pinned);
        app.notes().expect_card(NOTE, "it is among the pinned ones");
        app.notes().filter(QuickFilter::All);
        app.notes().expect_cards(SAMPLES + 1, "every note is back");
    });
}

fn with_its_files(app: &mut App) {
    step("a file and a pasted picture are attached, and the card counts them", || {
        app.files().put("diagram.svg", DIAGRAM);
        app.notes().open(NOTE);
        app.attachments().add("diagram.svg");
        app.attachments().expect(1, "the file is attached");
        app.attachments().paste_picture();
        app.attachments().expect(2, "the picture is attached");
        app.capture("attachments");
        app.editor().close();
        app.expect(|s| s.card(NOTE).is_some_and(|card| card.files == 2), "the card counts two files");
    });

    step("the picture grows in the lightbox, and Esc takes it away", || {
        app.notes().open(NOTE);
        app.attachments().grow();
        app.attachments().shrink();
    });

    step("two files of one name stay apart", || {
        app.attachments().add("diagram.svg");
        app.expect_eq(
            |s| s.attachments().iter().filter(|file| file.contains("diagram.svg")).count(),
            2,
            "both are listed under the name",
        );
    });

    step("a file over 10 MB is refused, and nothing is attached", || {
        app.files().put("dump.sql", &vec![b' '; TOO_HEAVY]);
        app.attachments().add("dump.sql");
        app.expect(Screen::banner, "a banner says it is too heavy");
        app.dismiss_banner();
        app.attachments().expect(3, "the files are as they were");
    });

    step("an attachment is saved elsewhere", || {
        app.attachments().save(0, "elsewhere.svg");
        app.files()
            .expect("elsewhere.svg", |bytes| bytes == DIAGRAM, "its bytes are the file's");
    });

    step("a removal needs a second click", || {
        app.attachments().remove(0);
        app.attachments().expect(3, "the first click asks");
        app.attachments().remove(0);
        app.attachments().expect(2, "the second one removes");
        app.editor().close();
    });

    step("a picture pasted in a Note is drawn in its text, stays, and Delete gives it to the strip", || {
        app.notes().write_note("Schema", "the plan");
        app.notes().open("Schema");
        app.rich().go_to_end();
        app.rich().paste_picture();
        app.attachments().expect(0, "the strip leaves it out");
        app.editor().close();
        app.notes().open("Schema");
        app.expect(|s| s.embedded_width().is_some(), "the picture is still in the text");
        app.rich().delete_last_picture();
        app.attachments().expect(1, "the strip has it back");
        app.editor().close();
    });
}

fn and_its_versions(app: &mut App) {
    step("each edit keeps the version before it, the newest first", || {
        for code in ["pg_dump two", "pg_dump three"] {
            app.notes().open(NOTE);
            app.editor().retype_code(code);
            app.editor().close();
        }
        app.notes().open(NOTE);
        app.history().open();
        app.expect_eq(Screen::versions, 2, "two versions are listed");
        app.history().look_at(1);
        app.expect(
            |s| {
                s.lines_restored().iter().any(|line| line.contains("pg_dump one"))
                    && s.lines_dropped().iter().any(|line| line.contains("pg_dump three"))
            },
            "going back shows what it would change",
        );
        app.capture("history");
    });

    step("going back drops the later ones", || {
        app.history().go_back();
        app.editor().expect_code("pg_dump one", "the first version is back");
        app.expect(|s| s.editor().open && !s.history_offered(), "no version is left");
        app.editor().close();
    });

    step("a Note keeps its versions too", || {
        app.notes().write_note("Runbook", "call the team");
        app.notes().open("Runbook");
        app.editor().type_note(" first");
        app.editor().close();
        app.notes().open("Runbook");
        app.history().open();
        app.expect_eq(Screen::versions, 1, "one version is listed");
        app.editor().close();
    });

    step("a todo list has none", || {
        app.notes().write_todo_list("Before the dump", "stop the writes");
        app.notes().open("Before the dump");
        app.todo().add("tell the team");
        app.editor().close();
        app.notes().open("Before the dump");
        app.expect(|s| s.editor().open && !s.history_offered(), "no version is offered");
        app.editor().close();
    });
}

fn its_sections(app: &mut App) {
    step("a section moved above another from « Plan », then taken back with Ctrl+Z", || {
        app.press(Shortcut::NewNote);
        app.editor().type_title("Rollout");
        app.editor().expect_note_open("a Note is open");
        app.rich().go_to_end();
        app.rich().write_line(RichTool::Heading2, "Build");
        app.type_text("cargo build");
        app.press(Shortcut::Enter);
        app.rich().write_line(RichTool::Heading2, "Tests");
        app.type_text("cargo test");
        app.rich().open_outline();
        app.expect_eq(Screen::outline, ["Build", "Tests"], "« Plan » lists the headings");

        app.rich().drag_heading(1, 0);
        app.expect_eq(Screen::outline, ["Tests", "Build"], "Tests went above Build");
        app.expect(|s| s.editor().rich.ends_with("Build\ncargo build"), "with the text under it");
        app.press(Shortcut::Undo);
        app.expect_eq(Screen::outline, ["Build", "Tests"], "Ctrl+Z took it back");
        app.expect(|s| s.editor().rich.ends_with("Tests\ncargo test"), "the text as it was");
        app.editor().close();
    });
}

fn deleted_and_taken_back(app: &mut App) {
    step("deleted from the keyboard in two presses, the undo bar takes it back", || {
        app.notes().delete_from_the_keyboard(NOTE);
        app.capture("undo");
        app.notes().undo();
        app.notes().clear_search();
        app.notes().expect_card(NOTE, "the note is back");
    });

    step("once the bar has gone, Ctrl+Z still does", || {
        app.notes().delete_from_the_keyboard(NOTE);
        app.expect(|s| s.undo_offer().is_empty(), "the bar had its time");
        app.press(Shortcut::Undo);
        app.notes().clear_search();
        app.notes().expect_card(NOTE, "the note is back");
    });
}

fn in_the_trash(app: &mut App) {
    step("the trash restores one note", || {
        for title in [NOTE, "Runbook", "Before the dump"] {
            app.notes().delete_from_the_keyboard(title);
            app.notes().dismiss_undo();
        }
        app.notes().clear_search();
        app.trash().open();
        app.trash()
            .expect(&[NOTE, "Runbook", "Before the dump"], "the three notes wait there");
        app.trash().restore(NOTE);
        app.trash().expect(&["Runbook", "Before the dump"], "two are left");
        app.trash().close();
        app.notes().expect_card(NOTE, "the note restored has its card");
    });

    step("it deletes one for good, and empties the rest", || {
        app.trash().open();
        app.trash().purge("Runbook");
        app.trash().expect(&["Before the dump"], "one is left");
        app.trash().empty();
        app.trash().expect(&[], "the trash says it is empty");
        app.trash().close();
    });

    step("a relaunch finds it as left", || {
        app.relaunch_and_unlock();
        app.notes().expect_card(NOTE, "the note restored is there");
        app.expect(
            |s| !s.cards().is_empty() && s.card("Runbook").is_none(),
            "the one deleted for good is not",
        );
        app.notes().expect_card(Sample::Welcome, "the others were not touched");
        app.trash().open();
        app.trash().expect(&[], "the trash is still empty");
        app.trash().close();
    });
}
