//! Journey 10, « Scripts, tests and runs »: what a request's scripts do before and after it is sent,
//! what its tests say, what stops a send or waits for a yes, and a collection run as a whole.

use e2e::{App, Area, Part, Script, step};

const COLLECTION: &str = "Shop";
const THROWS: &str = "\nthrow new Error('no stock');";
const TEST: &str = "test('found', () => { expect(res.status).toBe(200); });";

#[test]
fn scripts_and_runs() {
    let mut app = App::open("10_scripts_and_runs");
    let api = app.serve_api();
    app.window().widen();
    step("a collection to work in", || {
        app.window().go_to(Area::Http);
        app.http().new_collection(COLLECTION);
    });

    scripts_and_tests(&mut app, &api);
    what_stops_a_send(&mut app);
    a_run(&mut app, &api);
    what_is_left(app);
}

fn scripts_and_tests(app: &mut App, api: &str) {
    step("a script before the send adds a header, and the console hears it", || {
        app.http().new_request(COLLECTION, "Order");
        app.request().type_url(&format!("{api}/echo"));
        app.request()
            .type_script(Script::Before, "req.headers.set('X-Order', '42');\nconsole.log('order prepared');");
        app.request().send();
        app.response().expect_body("x-order: 42", "the header was sent");
        app.response().open_console();
        app.response().expect_console("order prepared", "the console heard the script");
        app.response().expect_console(&format!("GET {api}/echo"), "and the send");
    });

    step("a script after the answer keeps a value of it, which the next request uses", || {
        app.request()
            .type_script(Script::After, "env.set('who', res.json().name);\nconsole.log('value kept');");
        app.response().clear_console();
        app.request().send_to(&format!("{api}/json"));
        app.response().expect_console("value kept", "the console heard it");
        app.request().type_script(Script::After, "");
        app.request().send_to(&format!("{api}/echo?who={{{{who}}}}"));
        app.response().expect_body("/echo?who=Ada", "the value was sent");
    });

    step("a test reads the answer, and says what it expected and what it received", || {
        app.request().type_script(Script::Tests, TEST);
        app.request().send_to(&format!("{api}/json"));
        app.response().go_to(Part::Tests);
        app.response().expect_test_passed("found", "the test passed");
        app.request().send_to(&format!("{api}/missing"));
        app.response().go_to(Part::Tests);
        app.response()
            .expect_test_failed("found", ("200", "404"), "the test failed on the status");
        app.capture("tests");
    });
}

fn what_stops_a_send(app: &mut App) {
    step("a script that throws stops the send, and leads back to its line", || {
        app.request().type_script(Script::Before, THROWS);
        app.request().show_script(Script::Tests);
        app.request().send();
        app.response().expect_stopped("no stock", "the stop is said, and where");
        app.capture("stopped");
        app.response().open_script();
        app.request().expect_script(THROWS, "its script is shown");
    });

    step("a file a script asks to send waits for a yes", || {
        let key = app.files().put_apart("id_ed25519", b"not a key");
        app.request().type_script(
            Script::Before,
            &format!("pm.request.body.update({{ mode: 'file', file: {{ src: '{key}' }} }});"),
        );
        app.request().send();
        app.response()
            .expect_file_asked("id_ed25519", "the file is named, nothing left");
        app.capture("file-asked");
        app.response().refuse_file();
        app.request().send();
        app.response().expect_file_asked("id_ed25519", "it is asked again");
        app.response().allow_file();
        app.response().expect_status("404 Not Found", "the yes let it leave");
        app.request().type_script(Script::Before, "");
        app.request().save();
    });
}

fn a_run(app: &mut App, api: &str) {
    step("a collection of three requests, two of them with a test", || {
        for (name, path) in [("Login", "/json"), ("Client", "/missing")] {
            app.http().new_request(COLLECTION, name);
            app.request().type_url(&format!("{api}{path}"));
            app.request().type_script(Script::Tests, TEST);
            app.request().save();
        }
        app.sends().open();
        app.sends().erase_all();
        app.sends().leave();
    });

    step("it runs twice over, one request left out by Space, what failed open", || {
        app.runner().open(COLLECTION);
        app.runner().set_iterations("2");
        app.runner().flip_request("Order");
        app.runner().run();
        app.runner().expect_results(2, (2, 2), "each iteration ran the two others");
        app.runner().expect_not_run("Order", "the one left out did not run");
        app.runner()
            .expect_assertion("found", "404", "what failed is open on its assertion");
        app.capture("run");
        app.runner().show_failed();
        app.runner().expect_results(2, (0, 2), "the failed are shown alone");
        app.runner().show_all();
    });

    step("a data file gives it an iteration a row", || {
        app.files().put("clients.csv", b"customer\ncus_1\ncus_2\ncus_3\n");
        app.files().answer("clients.csv");
        app.runner().choose_data();
        app.runner().run();
        app.runner().expect_results(3, (3, 3), "it ran once a row");
    });

    step("a run writes nothing in the history", || {
        app.sends().open();
        app.sends().expect_none("nothing is listed");
        app.sends().leave();
    });

    step("the order is arranged, and *Stop at the first failure* ends the run", || {
        app.runner().open(COLLECTION);
        app.runner()
            .expect_order(&["Order", "Login", "Client"], "they are in the collection's order");
        app.runner().move_down("Login");
        app.runner()
            .expect_order(&["Order", "Client", "Login"], "the order is arranged");
        app.runner().flip_request("Order");
        app.runner().flip_stop();
        app.runner().run();
        app.runner().expect_results(1, (0, 1), "the first failure ended the run");
    });
}

fn what_is_left(mut app: App) {
    step("the order arranged is kept over a relaunch", || {
        app.relaunch_and_unlock();
        app.runner().open(COLLECTION);
        app.runner()
            .expect_order(&["Order", "Client", "Login"], "the order is the one arranged");
    });

    step("quitting with a request left changed asks first", || {
        app.http().open("Login");
        app.request().add_to_url("/changed");
        app.http().ask_to_quit();
        app.http().cancel_leaving();
        app.http().ask_to_quit();
        app.http().save_and_quit();
    });
}
