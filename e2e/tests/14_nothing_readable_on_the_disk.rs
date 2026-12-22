//! Journey 14, « Nothing readable on the disk »: something of every kind the application seals is
//! written, and the whole profile is read from outside, as anyone holding the machine would read it
//! — the database and its copies, the logs, the preferences. An attachment opened is the one plain
//! copy, and it goes with the application, even after a crash; what was being typed then is kept.

use e2e::{App, Area, Body, Method, PASSPHRASE, Screen, Shortcut, Spot, step};

// Each a word nothing else on the disk says: read there, it was written in the clear.
const SNIPPET: &str = "larkspur-snippet";
const CODE: &str = "larkspur-code";
const CONTEXT: &str = "larkspur-context";
const FIELD: &str = "larkspur-field";
const NOTE: &str = "larkspur-note";
const TEXT: &str = "larkspur-text";
const LIST: &str = "larkspur-list";
const TASK: &str = "larkspur-task";
const SHEET: &str = "larkspur-sheet";
const RATE: &str = "larkspur_rate";
const SKETCH: &str = "larkspur-sketch";
const DRAWN: &str = "larkspur-drawn";
const SPACE: &str = "larkspur-space";
const FOLDER: &str = "larkspur-folder";
const FILE: &str = "larkspur-file.txt";
const BYTES: &str = "larkspur-bytes";
const GLOBAL: &str = "larkspur-global";
const SEARCHED: &str = "larkspur-searched";
const TYPED: &str = "larkspur-typed";
const COLLECTION: &str = "larkspur-collection";
const REQUEST: &str = "larkspur-request";
const ADDRESS: &str = "larkspur-address";
const HEADER: &str = "larkspur-header";
const BODY: &str = "larkspur-body";
const SECRET: &str = "larkspur-secret";
/// Plain by design, as SQL filters on it: read on the disk, it proves the scan reads the database.
const TAG: &str = "larkspur-tag";

const WRITTEN: [&str; 25] = [
    SNIPPET, CODE, CONTEXT, FIELD, NOTE, TEXT, LIST, TASK, SHEET, RATE, SKETCH, DRAWN, SPACE, FOLDER, FILE,
    BYTES, GLOBAL, SEARCHED, COLLECTION, REQUEST, ADDRESS, HEADER, BODY, SECRET, PASSPHRASE,
];
/// What an opened attachment's plain copy says.
const COPY: [&str; 2] = [FILE, BYTES];

#[test]
fn nothing_readable_on_the_disk() {
    let mut app = App::open("14_nothing_readable_on_the_disk");
    let api = app.serve_api();
    app.window().widen();

    everything_sealed(&mut app, &api);
    an_attachment_opened(&mut app);
    after_a_crash(&mut app);

    app.quit();
}

fn everything_sealed(app: &mut App, api: &str) {
    step("a note of each kind is written, in a space and a folder of its own", || {
        app.files().put(FILE, BYTES.as_bytes());
        app.rail().new_space(SPACE);
        app.rail().new_folder(FOLDER);
        app.rail().open_folder(FOLDER);
        app.press(Shortcut::NewSnippet);
        app.editor().type_title(SNIPPET);
        app.editor().type_code(&format!("echo {CODE} {{{{host}}}}"));
        app.editor().type_context(CONTEXT);
        app.editor().add_tag(TAG);
        app.editor().close();
        app.notes().write_note(NOTE, TEXT);
        app.notes().write_todo_list(LIST, TASK);
        app.press(Shortcut::NewCalculation);
        app.editor().type_title(SHEET);
        app.editor().type_code(&format!("{RATE} = 12\n{RATE} * 2"));
        app.editor().close();
        app.press(Shortcut::NewDrawing);
        app.editor().type_title(SKETCH);
        app.drawing().write(DRAWN, Spot::Middle);
        app.editor().close();
        app.notes().expect_cards(5, "the five notes are cards");
    });

    step("a file is attached, a field filled, a global variable set and a word searched", || {
        app.notes().open(SNIPPET);
        app.attachments().add(FILE);
        app.attachments().expect(1, "the file is attached");
        app.editor().close();
        app.notes().copy_filled(SNIPPET);
        app.fields().type_value(0, FIELD);
        app.fields().copy();
        app.clipboard()
            .expect(&format!("echo {CODE} {FIELD}"), "the snippet is copied, filled");
        app.prefs().open();
        app.prefs().go_to(e2e::Page::Variables);
        app.prefs().add_variable("region", GLOBAL);
        app.prefs().close();
        app.notes().search(SEARCHED);
        app.expect(Screen::nothing_found, "nothing answers the word");
        app.notes().clear_search();
    });

    step("a request is sent with a header, a body and an environment's secret, and saved", || {
        app.window().go_to(Area::Http);
        app.environments().open();
        app.environments().create("Local");
        app.environments().add_secret("token", SECRET);
        app.environments().leave();
        app.environments().choose("Local");
        app.http().new_collection(COLLECTION);
        app.http().new_request(COLLECTION, REQUEST);
        app.request().type_url(&format!("{api}/echo?{ADDRESS}&key={{{{token}}}}"));
        app.request().type_header(&format!("X-Trace: {HEADER}"));
        app.request().choose_method(Method::Post);
        app.request().type_body(Body::Json(&format!("{{\"k\": \"{BODY}\"}}")));
        app.request().send();
        app.response().expect_body(BODY, "it left with its body");
        app.response().expect_body(SECRET, "and the environment's secret");
        app.request().save();
        app.window().go_to(Area::Notes);
    });

    step("closed, the profile reads none of it, nor the passphrase", || {
        app.while_closed(|disk| {
            disk.expect_nowhere(&WRITTEN, "no file of the profile says what was written");
        });
        app.disk()
            .expect_somewhere(TAG, "the tag, plain by design, is read: the scan reads the database");
        app.gate().unlock(PASSPHRASE);
        app.notes().expect_card(SNIPPET, "the library opens on what was written");
    });
}

fn an_attachment_opened(app: &mut App) {
    step("an attachment opened is a plain copy while the application runs, gone once it is closed", || {
        app.notes().open(SNIPPET);
        app.attachments().open(0);
        app.disk().expect_somewhere(BYTES, "the plain copy is under the profile");
        app.editor().close();
        app.while_closed(|disk| disk.expect_nowhere(&COPY, "the copy went with the application"));
        app.gate().unlock(PASSPHRASE);
    });
}

fn after_a_crash(app: &mut App) {
    step("after a crash, the plain copy is gone before the gate is passed", || {
        app.notes().open(SNIPPET);
        app.attachments().open(0);
        app.disk().expect_somewhere(BYTES, "the plain copy is under the profile");
        app.crash_and_launch_again();
        app.disk().expect_nowhere(&COPY, "the copy is gone, the library still shut");
        app.gate().unlock(PASSPHRASE);
        app.notes().open(SNIPPET);
        app.attachments().expect(1, "the file is still attached, sealed");
        app.editor().close();
    });
    step("what was being typed as it crashed is there, sealed like the rest", || {
        app.notes().open(SNIPPET);
        app.editor().add_to_code(TYPED);
        let saved = |s: &Screen| s.card(SNIPPET).is_some_and(|card| card.says(TYPED));
        app.expect(saved, "the card shows what is typed, its field not left");
        app.crash_and_launch_again();
        app.disk().expect_nowhere(&[TYPED], "what was typed is not read on the disk");
        app.gate().unlock(PASSPHRASE);
        app.notes().open(SNIPPET);
        app.editor().expect_code_holding(TYPED, "what was typed is there");
        app.editor().close();
    });
}
