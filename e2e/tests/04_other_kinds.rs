//! Journey 4, « The other kinds of note »: a Note written formatted and presented, a todo list, a
//! calculation, a drawing inserted into the Note, and the kinds changed into one another.

use e2e::{App, DrawingSize, Kind, RichTool, Sample, Screen, Shortcut, Spot, Tool, step};

const NOTE: &str = "Release plan";
const LIST: &str = "Release checklist";
const SHEET: &str = "Hosting budget";
const SKETCH: &str = "Architecture";

#[test]
fn other_kinds() {
    let mut app = App::open("04_other_kinds");
    app.window().widen();

    a_note(&mut app);
    a_presentation(&mut app);
    a_todo_list(&mut app);
    a_calculation(&mut app);
    a_drawing(&mut app);
    one_kind_into_another(&mut app);

    app.quit();
}

fn a_note(app: &mut App) {
    step("a Note is written formatted, from each button of its toolbar", || {
        app.press(Shortcut::NewNote);
        app.editor().type_title(NOTE);
        app.editor().expect_note_open("a Note is open");
        app.rich().go_to_end();
        for (tool, text) in [
            (RichTool::Heading1, "Plan"),
            (RichTool::Heading2, "Before"),
            (RichTool::Heading3, "Details"),
            (RichTool::Bold, "fat"),
            (RichTool::Italic, "slanted"),
            (RichTool::Strikethrough, "gone"),
            (RichTool::InlineCode, "kubectl"),
            (RichTool::Quote, "said once"),
            (RichTool::BulletList, "first point"),
            (RichTool::NumberedList, "first step"),
            (RichTool::TaskList, "first task"),
        ] {
            app.rich().write_line(tool, text);
        }
        app.rich().write_link("the site", "https://example.org");
        app.capture("note");
    });

    step("it is kept as Markdown", || {
        app.rich().copy_as_markdown();
        for markdown in [
            "# Plan",
            "## Before",
            "### Details",
            "**fat**",
            "*slanted*",
            "~~gone~~",
            "`kubectl`",
            "> said once",
            "- first point",
            "1. first step",
            "- [ ] first task",
            "[the site](https://example.org)",
        ] {
            app.clipboard().expect_saying(markdown, "the Markdown holds what was written");
        }
        app.editor().close();
    });

    step("its shortcuts format too, and what looks like Markdown stays as typed", || {
        app.press(Shortcut::NewNote);
        app.editor().type_title("Product");
        app.editor().type_note("");
        app.rich().type_keys("2 * 3 * 4");
        app.press(Shortcut::Enter);
        app.press(Shortcut::Bold);
        app.type_text("strong");
        app.press(Shortcut::Bold);
        app.press(Shortcut::Italic);
        app.type_text(" light");
        app.rich().expect_text("2 * 3 * 4\nstrong light", "the text is as typed");
        app.editor().close();
        app.notes().open("Product");
        app.rich().expect_text("2 * 3 * 4\nstrong light", "it is read back as typed");
        app.rich().copy_as_markdown();
        app.clipboard().expect_saying("**strong**", "the word is bold");
        app.editor().close();
    });

    step("a code block keeps its language, and the down arrow leaves it", || {
        app.notes().open("Product");
        app.editor().flip_expanded();
        app.rich().go_to_end();
        app.rich().write_code("rust", "let x = 1;");
        app.press(Shortcut::Down);
        app.type_text("After the code");
        app.rich().copy_as_markdown();
        app.clipboard()
            .expect_saying("```rs\nlet x = 1;\n```\n\nAfter the code", "the block is Rust's");
        app.editor().flip_expanded();
        app.editor().close();
    });

    step("a table grows by a row and a column", || {
        app.notes().open(NOTE);
        app.editor().flip_expanded();
        app.rich().go_to_end();
        app.rich().click(RichTool::Table);
        app.type_text("Environment");
        app.rich().click(RichTool::RowBelow);
        app.rich().click(RichTool::ColumnAfter);
        app.rich()
            .copy_table_and_expect(4, 4, "three rows of three became four of four");
        app.editor().flip_expanded();
        app.editor().close();
    });

    step("a box ticked is kept", || {
        app.notes().open(Sample::ReleaseDay);
        app.rich().tick(1);
        app.expect_eq(|s| s.note_tasks().get(1).copied(), Some(true), "the second task is ticked");
        app.editor().close();
        app.notes().open(Sample::ReleaseDay);
        app.expect_eq(|s| s.note_tasks().get(1).copied(), Some(true), "it is still ticked");
        app.editor().close();
    });
}

fn a_presentation(app: &mut App) {
    step("« Present » steps through the sections, opens the map, and leaves on Esc", || {
        app.notes().open(Sample::ReleaseDay);
        app.presentation().open();
        app.expect_eq(Screen::slides, [1, 5], "the cover comes before the text and its sections");
        app.capture("presentation");
        app.presentation().next();
        app.expect_eq(Screen::slides, [2, 5], "the text is shown");
        app.presentation().open_map();
        app.expect_eq(Screen::map_headings, 4, "the map draws the Note and its three headings");
        app.presentation().leave();
        app.editor().close();
        // The window the system gives back is no larger than the screen.
        app.window().widen();
    });
}

fn a_todo_list(app: &mut App) {
    step("a list is typed a task at a time, split by Enter and pasted line by line", || {
        app.press(Shortcut::NewTodoList);
        app.editor().type_title(LIST);
        app.todo().add("Tag the release");
        app.todo().add("Write the notes publish");
        app.todo().split_before(1, "publish");
        app.expect_eq(
            Screen::tasks,
            ["Tag the release", "Write the notes ", "publish"],
            "Enter cut the task in two",
        );
        app.todo().add_empty();
        app.paste("- Freeze the merges\n- [x] Back the database up");
        app.expect_eq(
            Screen::ticked_tasks,
            [false, false, false, false, true],
            "each line pasted is a task, its box read",
        );
    });

    step("a task moves up, and one is removed", || {
        app.todo().move_up(1);
        app.expect_eq(
            Screen::tasks,
            ["Write the notes ", "Tag the release", "publish", "Freeze the merges", "Back the database up"],
            "the second task is the first",
        );
        app.todo().remove(2);
        app.capture("list");
        app.editor().close();
        app.expect(
            |s| s.card(LIST).is_some_and(|card| card.progress == "1/4"),
            "the card counts one task done",
        );
    });

    step("it is ticked from its card without opening it", || {
        app.notes().tick_on_card(LIST, 0);
        app.expect(|s| s.card(LIST).is_some_and(|card| card.progress == "2/4"), "the card counts two");
        app.expect(|s| !s.editor().open, "no note is open");
        app.notes().open(LIST);
        app.expect_eq(Screen::ticked_tasks, [true, false, false, true], "the first task is ticked");
        app.editor().close();
    });
}

fn a_calculation(app: &mut App) {
    step("each line is computed as it is typed, a name usable below it", || {
        app.press(Shortcut::NewCalculation);
        app.editor().type_title(SHEET);
        app.editor()
            .type_code("server = 100\ndomain = 20\nserver + domain\n20 % of 340");
        app.expect_eq(Screen::results, ["100", "20", "120", "68"], "each line has its result");
    });

    step("an error is said beside its line", || {
        app.editor().add_to_code("\n100 + ");
        app.expect(
            |s| {
                let errors = s.calc_errors();
                errors.len() == 1 && errors.iter().all(|error| !error.is_empty())
            },
            "the line says why it has no result",
        );
        app.capture("calculation");
    });

    step("results picked are summed in the footer", || {
        app.calc().pick(0);
        app.expect(|s| s.calc_sum().contains("100"), "the footer says what is picked");
        app.calc().pick_also(2);
        app.expect(|s| s.calc_sum().contains("220"), "the two are summed");
        app.editor().close();
    });

    step("the card shows the last lines, and a relaunch what was written alone", || {
        app.expect(
            |s| s.card(SHEET).is_some_and(|card| card.calculation),
            "the calculation's lines are on its card",
        );
        app.relaunch_and_unlock();
        app.notes().open(SHEET);
        app.editor().expect_code(
            "server = 100\ndomain = 20\nserver + domain\n20 % of 340\n100 + ",
            "the text is as it was typed",
        );
        app.expect_eq(Screen::results, ["100", "20", "120", "68"], "the results are computed again");
        app.editor().close();
    });
}

fn a_drawing(app: &mut App) {
    step("shapes, a text and an arrow are drawn", || {
        app.press(Shortcut::NewDrawing);
        app.editor().type_title(SKETCH);
        app.drawing().draw(Tool::Rectangle, Spot::Left);
        app.drawing().draw(Tool::Ellipse, Spot::Right);
        app.drawing().draw(Tool::Diamond, Spot::Middle);
        app.drawing().write("queue", Spot::Below);
        app.drawing().draw_arrow(Spot::Left, Spot::Right);
        app.drawing().expect_shapes(5, "the five are on the drawing");
        app.capture("drawing");
    });

    step("the arrow follows the shape it starts from", || {
        app.drawing().export_svg("before.svg");
        app.drawing().move_shape(Spot::Right, Spot::Below);
        app.drawing().export_svg("after.svg");
        app.drawing()
            .expect_arrow_moved("before.svg", "after.svg", "its arrow is elsewhere");
    });

    step("a shape is removed with Delete", || {
        app.drawing().delete(Spot::Middle);
        app.drawing().expect_shapes(4, "four are left");
    });

    step("it is zoomed, and shown whole by F", || {
        app.drawing().zoom_in();
        app.expect(|s| s.zoom().starts_with("125"), "it is closer");
        app.drawing().show_whole();
        app.expect(|s| s.zoom().starts_with("100"), "it is whole again");
        app.drawing().export_png("sketch.png");
        app.files()
            .expect("sketch.png", |bytes| bytes.starts_with(b"\x89PNG"), "the picture is written");
        app.editor().close();
        app.expect(|s| s.card(SKETCH).is_some_and(|card| card.picture), "its card shows its picture");
    });

    step("inserted into the Note, it is shown there and resized by its corner", || {
        app.notes().open(NOTE);
        app.editor().flip_expanded();
        app.rich().go_to_start();
        app.rich().insert_drawing();
        app.rich().size_drawing(DrawingSize::Whole);
        let whole = app.rich().drawing_width();
        app.rich().size_drawing(DrawingSize::Quarter);
        app.expect(
            |s| s.embedded_width().is_some_and(|width| (width - whole * 0.25).abs() < 2.0),
            "it takes a quarter of the width",
        );
        app.rich().drag_drawing_corner_out();
        app.expect(
            |s| s.embedded_width().is_some_and(|width| (width - whole * 1.0).abs() < 2.0),
            "dragged, it takes the whole width",
        );
        app.capture("drawing-in-a-note");
        app.editor().close();
        app.notes().open(NOTE);
        app.expect(
            |s| s.embedded_width().is_some_and(|width| (width - whole * 1.0).abs() < 2.0),
            "it was kept so",
        );
        app.editor().flip_expanded();
        app.editor().close();
    });
}

fn one_kind_into_another(app: &mut App) {
    step("the list becomes a Note, and so does a snippet", || {
        app.notes().open(LIST);
        app.editor().convert_to_note();
        app.editor().expect_note_open("the list is a Note");
        app.editor().close();
        app.press(Shortcut::NewSnippet);
        app.editor().type_title("Restart");
        app.editor().type_code("systemctl restart api");
        app.editor().convert_to_note();
        app.editor().expect_note_open("the snippet is a Note");
        app.editor().close();
    });

    step("the conversion is taken back by the undo bar", || {
        app.notes().open(Sample::PsqlConnection);
        app.editor().convert_to_note();
        app.editor().expect_note_open("the snippet is a Note");
        app.notes().undo();
        app.editor().expect_code_open("it is a snippet again");
        app.editor().close();
    });

    step("a drawing offers no change", || {
        app.notes().new_of_kind(Kind::Drawing);
        app.editor().open_kind_menu();
        app.expect_still(|s| s.editor().open && !s.editor().kind_offered, "its kind is said, and is no menu");
        app.editor().close();
    });
}
