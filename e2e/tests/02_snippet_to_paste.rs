//! Journey 2, « A snippet, from writing to pasting »: written with its fields, copied filled,
//! formatted, explored when it is JSON, its draft kept whatever happens around it, and reached from
//! the keyboard.

use e2e::{App, JsonView, Key, Sample, Screen, Shortcut, step};

const JUMP: &str = "Jump host";
const SAMPLES: usize = 6;

#[test]
fn snippet_to_paste() {
    let mut app = App::open("02_snippet_to_paste");
    app.window().widen();

    writing(&mut app);
    copying(&mut app);
    formatting(&mut app);
    exploring(&mut app);
    keeping_the_draft(&mut app);
    from_the_keyboard(&mut app);

    app.quit();
}

fn writing(app: &mut App) {
    step("an empty snippet left by Esc writes nothing", || {
        app.press(Shortcut::NewSnippet);
        app.editor().expect_code_open("a snippet is open");
        app.editor().leave_by_escape();
        app.notes().expect_cards(SAMPLES, "no note was written");
    });

    step("a title, a language, code with fields, a context and tags make a note", || {
        app.press(Shortcut::NewSnippet);
        app.editor().type_title(JUMP);
        app.editor().choose_language("rust");
        app.editor().type_code("ssh {{host}} -p {{port=22}}");
        app.editor().type_context("runbooks/ssh.md");
        app.editor().add_tag("remote");
        app.editor().add_tag("shell");
        app.expect(|s| s.editor().footer.contains("RS"), "the footer says the language");
        app.expect(|s| s.editor().footer.contains("· 1 "), "the footer counts one line");
        app.capture("snippet");
        app.editor().leave_by_escape();
    });

    step("its card shows them", || {
        app.expect(
            |s| {
                s.card(JUMP)
                    .is_some_and(|card| card.language.contains("RS") && card.fields == 2)
            },
            "the card wears its language and its fields",
        );
        app.notes().expect_cards(SAMPLES + 1, "one note was written");
        app.notes().open(JUMP);
        app.expect_eq(|s| s.editor().context, "runbooks/ssh.md", "the context was written");
        app.editor().close();
    });
}

fn copying(app: &mut App) {
    step("copied from its card, it asks for its fields and is copied filled", || {
        app.notes().copy_filled(JUMP);
        app.fields().type_value(0, "db.internal");
        app.capture("fields");
        app.fields().copy();
        app.clipboard()
            .expect("ssh db.internal -p 22", "the field left empty takes the value the text suggests");
    });

    step("what was typed comes back, and cancelling keeps nothing", || {
        app.notes().copy_filled(JUMP);
        app.expect(
            |s| s.field_values().first().is_some_and(|value| value == "db.internal"),
            "the value typed comes back",
        );
        app.fields().type_value(0, "db.discarded");
        app.fields().cancel();
        app.notes().copy_filled(JUMP);
        app.expect(
            |s| s.field_values().first().is_some_and(|value| value == "db.internal"),
            "what was cancelled is gone",
        );
    });

    step("« Copy as is » keeps the braces", || {
        app.fields().copy_as_is();
        app.clipboard()
            .expect("ssh {{host}} -p {{port=22}}", "the snippet is copied as it is written");
    });

    step("the note open shows its text filled, and gives the code back", || {
        app.notes().open(JUMP);
        app.editor().flip_filled();
        app.expect(|s| s.editor().open && !s.editor().code_shown, "the text is read with its values");
        app.editor().flip_filled();
        app.editor().expect_code_open("the code is back");
        app.editor().close();
    });

    step("a note with no field is copied at once, and the copy acknowledged", || {
        app.notes().clear_toasts();
        app.notes().copy(Sample::ApiResponse);
        app.expect(|s| !s.toasts().is_empty(), "a toast says the copy was done");
        app.clipboard().expect_saying("billing", "the response is copied");
        app.notes().clear_toasts();
    });
}

fn formatting(app: &mut App) {
    step("the sample written on one line is formatted, and « Undo » goes back", || {
        app.notes().open(Sample::SnippetToFormat);
        app.editor().format();
        app.expect(
            |s| {
                let note = s.editor();
                note.notice == "formatted" && note.notice_text.contains(|it: char| it.is_ascii_digit())
            },
            "the notice says how many lines changed",
        );
        app.expect(|s| s.editor().code.lines().count() > 5, "the code is laid out");
        app.editor().undo_format();
        app.expect_eq(|s| s.editor().code.lines().count(), 1, "the code is on one line again");
    });

    step("a syntax error is said, and nothing changes", || {
        app.editor().add_to_code(")");
        app.editor().format();
        app.expect_eq(|s| s.editor().notice, "syntax", "the notice says where it breaks");
        app.expect_eq(|s| s.editor().code.lines().count(), 1, "the code is as typed");
        app.editor().close();
    });

    step("a snippet keeps its fields when it is formatted", || {
        app.press(Shortcut::NewSnippet);
        app.editor().type_title("Call");
        app.editor().choose_language("typescript");
        app.editor().type_code(r#"const url="{{base}}/api/{{version=v2}}";fetch(url)"#);
        app.editor().format();
        app.expect(
            |s| {
                let note = s.editor();
                note.notice == "formatted" && note.notice_text.contains(|it: char| it.is_ascii_digit())
            },
            "the code is formatted",
        );
        app.editor()
            .expect_code_holding("{{base}}/api/{{version=v2}}", "its fields are as written");
        app.editor().close();
    });

    step("a language Prettier does not read says why it is not formatted", || {
        app.notes().open(JUMP);
        app.expect(|s| s.editor().format_disabled, "« Format » is out of reach, with its reason");
        app.editor().point_at_format();
        app.expect(|s| s.mentions("Prettier"), "« Format » is out of reach, with its reason");
        app.editor().close();
    });
}

fn exploring(app: &mut App) {
    step("a JSON snippet opens as a graph, a node selected with its path", || {
        app.notes().open(Sample::ApiResponse);
        app.editor().flip_expanded();
        app.json().show_as(JsonView::Graph);
        app.json().fit();
        app.json().expect_nodes(6, "every node is drawn");
        app.json().select("$.owner");
        app.expect_eq(Screen::json_selected, "$.owner", "the node's path is said");
        app.capture("graph");
    });

    step("everything folds, and opens", || {
        app.json().collapse_all();
        app.json().expect_nodes(1, "the root is alone");
        app.json().open_all();
        app.json().expect_nodes(6, "every node is back");
    });

    step("a search steps to its match, shown in the code", || {
        app.json().search("ONCALL");
        app.expect_eq(Screen::json_matches, "1", "one match is counted");
        app.json().next_match();
        app.expect_eq(Screen::json_selected, "$.owner.onCall", "the match is selected");
        app.json().show_in_code();
        app.editor().expect_code_open("the code is back");
        app.copy();
        app.clipboard().expect("\"@oncall\"", "the match is selected in it");
    });

    step("the tree folds a container", || {
        app.json().show_as(JsonView::Tree);
        app.json().flip_in_the_tree("$.owner");
        app.expect(|s| s.tree_folded("$.owner"), "the owner is folded");
    });

    step("side by side, the code and the graph select in each other", || {
        app.json().show_as(JsonView::Graph);
        app.json().flip_side_by_side();
        app.expect_eq(Screen::side_by_side, true, "the code stands beside the graph");
        app.editor().go_to_start();
        app.editor().go_to_line_end_below();
        app.expect_eq(Screen::json_selected, "$.service", "the caret in a value selects it in the graph");
        app.json().select("$.endpoints");
        app.json().show_in_code();
        app.copy();
        app.clipboard()
            .expect_saying("invoices", "the node's lines are selected in the code");
        app.json().show_as(JsonView::Graph);
        app.json().flip_side_by_side();
        app.expect_eq(Screen::side_by_side, false, "one at a time again");
        app.editor().flip_expanded();
        app.editor().close();
    });
}

fn keeping_the_draft(app: &mut App) {
    step("a word is found and replaced, and Tab stays in the code", || {
        app.notes().open(JUMP);
        app.editor().replace_everywhere("ssh", "mosh");
        app.editor().close_find();
        app.editor().expect_code("mosh {{host}} -p {{port=22}}", "the word is replaced");
        app.editor().go_to_start();
        app.press(Shortcut::Tab);
        app.editor()
            .expect_code_holding("  mosh {{host}}", "a level stands before the code");
    });

    step("a line is gone to by its number", || {
        app.editor().add_to_code(" ");
        app.editor().go_to_line(1);
        app.type_text("#");
        app.editor()
            .expect_code_holding("#    mosh {{host}}", "what is typed is at the line's start");
    });

    step("the draft survives the note expanded and its header folded", || {
        app.editor().add_to_code(" # mine");
        app.editor().flip_expanded();
        app.expect(|s| s.editor().expanded, "the note takes the whole area");
        app.editor().expect_code_holding("# mine", "the draft is there, expanded");
        app.editor().flip_expanded();
        app.editor().fold_header();
        app.editor()
            .expect_code_holding("# mine", "the draft is there, the header folded");
        app.editor().unfold_header();
        app.editor().close();
        app.notes().open(JUMP);
        app.editor().expect_code_holding("# mine", "the draft was written");
    });

    step("a title being typed is kept when another card is clicked", || {
        app.editor().retype_title("Jump by mosh");
        app.notes().open(Sample::PsqlConnection);
        app.editor().close();
        app.notes().expect_card("Jump by mosh", "the card wears its new title");
    });

    step("a title being typed is kept when the application quits", || {
        app.notes().open("Jump by mosh");
        app.editor().retype_title(JUMP);
        app.relaunch_and_unlock();
        app.notes().expect_card(JUMP, "the card wears its new title");
    });
}

fn from_the_keyboard(app: &mut App) {
    step("the arrows walk the cards, Enter opens one, and J the next one", || {
        app.notes().go_to_first_card();
        app.press(Shortcut::Down);
        app.expect(|s| s.card(JUMP).is_some_and(|card| card.focused), "the arrow went down to the snippet");
        app.press(Shortcut::Enter);
        app.editor().expect_title(JUMP, "the snippet is open");
        app.press(Shortcut::CardKey(Key::J));
        app.expect(|s| s.editor().open && s.editor().title != JUMP, "the next note is open");
        app.press(Shortcut::CardKey(Key::K));
        app.editor().expect_title(JUMP, "K goes back to the snippet");
        app.editor().close();
    });

    step("C on a card copies it, asking for its fields", || {
        app.notes().go_to_card(JUMP);
        app.press(Shortcut::CardKey(Key::C));
        app.expect(Screen::fields_asked, "the form asks for the fields");
        app.fields().cancel();
        app.notes().clear_search();
    });

    step("duplicated from its card's menu, the copy is sent to another space", || {
        app.rail().new_space("Work");
        app.rail().show_all_spaces();
        app.notes().duplicate(JUMP);
        app.editor()
            .expect_code_holding("mosh {{host}}", "the copy is open, with the same code");
        app.editor().retype_title("Jump from work");
        app.editor().close();
        app.notes().expect_card(JUMP, "the first one is still there");
        app.notes().move_to_space("Jump from work", "Work");
        app.rail().show_space("Work");
        app.notes().expect_card("Jump from work", "the copy is in the other space");
        app.notes().expect_cards(1, "and it alone");
    });
}
