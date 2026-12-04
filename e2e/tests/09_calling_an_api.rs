//! Journey 9, « Calling an API »: a collection and its requests, what a request is written with and
//! what its answer says, the environments it is sent with, the code it becomes and what is kept of
//! it. Everything is sent to a server of the journey's own.

use e2e::{App, Area, Auth, Body, BodyView, Method, Part, Screen, Shortcut, step};

const COLLECTION: &str = "Shop";
const FOLDER: &str = "Accounts";

#[test]
fn calling_an_api() {
    let mut app = App::open("09_calling_an_api");
    let api = app.serve_api();
    app.window().widen();

    the_rail(&mut app);
    the_tabs(&mut app);
    what_a_request_is_made_of(&mut app, &api);
    what_the_answer_says(&mut app, &api);
    other_kinds_of_requests(&mut app, &api);
    the_environments(&mut app, &api);
    as_code(&mut app);
    what_is_kept(&mut app, &api);
    app.quit();
}

fn the_rail(app: &mut App) {
    step("a collection, a folder and its requests are made from the empty rail", || {
        app.window().go_to(Area::Http);
        app.http().new_collection(COLLECTION);
        app.http().new_folder(COLLECTION, FOLDER);
        app.http().new_request(FOLDER, "Login");
        app.http().new_socket(FOLDER, "Feed");
        app.http()
            .expect_rows(&[COLLECTION, FOLDER, "GET Login", "WS Feed"], "each is where it was made");
    });

    step("a request is moved by the keys, out of its folder and back into it", || {
        app.http().take_row("Feed");
        app.press(Shortcut::MoveUp);
        app.http()
            .expect_rows(&[COLLECTION, FOLDER, "WS Feed", "GET Login"], "it is before the other");
        app.expect(|s| s.move_said().contains("Login"), "what it passed is said");
        app.press(Shortcut::MoveOut);
        app.http()
            .expect_rows(&[COLLECTION, FOLDER, "GET Login", "WS Feed"], "it is out of the folder");
        app.press(Shortcut::MoveIn);
        app.expect(|s| s.move_said().contains(FOLDER), "it is back in the folder");
    });

    step("a request is renamed in place, by F2 and from its menu", || {
        app.http().rename("Feed", "Live feed");
        app.http().rename_from_the_menu("Live feed", "Orders feed");
    });

    step("a request and a folder are deleted once the rail has said what goes with them", || {
        app.http().new_folder(COLLECTION, "Old");
        app.http().new_request("Old", "Forgotten");
        app.http().new_request(COLLECTION, "Spare");
        app.http().ask_deletion("Old");
        app.expect(Screen::deletion_counted, "the rail says what is in the folder");
        app.http().cancel_deletion();
        app.http().ask_deletion("Old");
        app.http().confirm_deletion();
        app.http().ask_deletion("Spare");
        app.http().confirm_deletion();
        app.http()
            .expect_rows(&[COLLECTION, FOLDER, "GET Login", "WS Orders feed"], "both are gone");
    });
}

fn the_tabs(app: &mut App) {
    step("each request opens in its tab, and a draft asks before it closes", || {
        app.http().open("Login");
        app.http().open("Orders feed");
        app.http().new_draft();
        app.http().close_last_tab_discarding();
        app.http().new_draft();
        app.http().close_last_tab_with_the_middle_button();
        app.capture("rail");
    });

    step("a tab is dragged past the other, the folder folded, and both found over a relaunch", || {
        app.expect_eq(Screen::tabs, ["Login", "Orders feed"], "the tabs are as they were opened");
        app.http().drag_first_tab();
        app.expect_eq(Screen::tabs, ["Orders feed", "Login"], "the first went past the other");
        app.http().fold(FOLDER);
        app.http().expect_rows(&[COLLECTION, FOLDER], "the folder is folded");
        app.relaunch_and_unlock();
        app.http().expect_rows(&[COLLECTION, FOLDER], "it still is");
        app.expect_eq(Screen::tabs, ["Orders feed", "Login"], "the tabs are in their order");
        app.http().fold(FOLDER);
    });
}

fn what_a_request_is_made_of(app: &mut App, api: &str) {
    step("the address and its parameters are kept in step", || {
        app.http().open("Login");
        app.request().type_url(&format!("{api}/echo?page=2&q=x"));
        app.expect_eq(|s| s.request().names, ["page", "q"], "the table follows the address");
        app.request().flip_param(0);
        app.expect_eq(|s| s.request().url, format!("{api}/echo?q=x"), "the address follows the table");
    });

    step("a header is typed as it is read", || {
        app.request().type_header("X-Trace: abc");
        app.expect(
            |s| {
                let request = s.request();
                request.names.first().is_some_and(|name| name == "X-Trace")
                    && request.values.first().is_some_and(|value| value == "abc")
            },
            "it is split into its two cells",
        );
        app.request().send();
        app.response().expect_body("x-trace: abc", "it was sent");
    });

    step("the auth and the headers of the collection go with its requests", || {
        app.http().set_below(COLLECTION, "from-the-shop", ("X-Tenant", "north"));
        app.request().show_auth();
        app.expect(|s| s.request().inherited.contains(COLLECTION), "the auth says where it is from");
        app.request().send();
        app.response()
            .expect_body("Bearer from-the-shop", "the collection's token was sent");
        app.response().expect_body("x-tenant: north", "and its header");
    });

    step("a request has an auth of its own: Basic, Bearer and an API key", || {
        app.request().choose_auth(Auth::Basic { name: "ada", password: "secret" });
        app.request().send();
        app.response().expect_body("Basic YWRhOnNlY3JldA==", "Basic was sent");
        app.request().choose_auth(Auth::Bearer("own-token"));
        app.expect(
            |s| {
                let secret = s.request().secret;
                !secret.is_empty() && secret != "own-token"
            },
            "the token is masked",
        );
        app.request().flip_secret();
        app.expect_eq(|s| s.request().secret, "own-token", "and shown when asked");
        app.request().send();
        app.response().expect_body("Bearer own-token", "Bearer was sent");
        app.request().choose_auth(Auth::ApiKey { name: "X-Api-Key", value: "k3y" });
        app.request().send();
        app.response().expect_body("x-api-key: k3y", "the key was sent");
        app.request().choose_auth(Auth::Inherited);
    });

    step("a body is written in JSON, as a form, in parts, and taken from a file", || {
        app.files().put("invoice.txt", b"one invoice");
        app.files().answer("invoice.txt");
        app.request().choose_method(Method::Post);
        app.request().type_body(Body::Json("{\"amount\": 4900}"));
        app.expect(
            |s| s.request().body_valid && s.request().sent_as.contains("application/json"),
            "the body reads, and its type is said",
        );
        app.request().send();
        app.response().expect_body("{\"amount\": 4900}", "it left as it was written");
        app.request().type_body(Body::Form("city", "Lyon"));
        app.request().send();
        app.response().expect_body("city=Lyon", "the form was sent");
        app.request().type_body(Body::Multipart(("city", "Lyon"), "invoice"));
        app.request().send();
        app.response().expect_body("name=\"city\"", "the part was sent");
        app.response().expect_body("one invoice", "and the file");
        app.request().type_body(Body::File);
        app.request().send();
        app.response().expect_body("one invoice", "the file alone was sent");
        app.capture("body-file");
    });
}

fn what_the_answer_says(app: &mut App, api: &str) {
    step("the answer has its status, its time and its size, and its body four ways", || {
        app.request().choose_method(Method::Get);
        app.request().send_to(&format!("{api}/json"));
        app.expect_eq(|s| s.response().status, "200 OK", "the status is shown");
        app.expect(|s| s.response().timed, "with how long it took and what it weighs");
        app.response().expect_body("Ada", "the body is formatted");
        app.response().show_as(BodyView::Raw);
        app.response().expect_body("\"admin\":true", "it is read as it came");
        app.response().show_as(BodyView::Graph);
        app.json().expect_nodes(2, "it is drawn as a graph");
        app.response().show_as(BodyView::Tree);
        app.expect(|s| s.tree_lines().iter().any(|line| line == "$.name"), "it is a tree");
        app.capture("answer");
    });

    step("its headers, its cookies and the exchange are read beside it, redirects too", || {
        app.response().go_to(Part::Headers);
        app.expect(|s| s.mentions("set-cookie"), "its headers are listed");
        app.response().go_to(Part::Cookies);
        app.expect(|s| s.response().cookies.iter().any(|cookie| cookie == "session"), "its cookie is listed");
        app.request().send_to(&format!("{api}/redirect/3"));
        app.response().go_to(Part::Timeline);
        app.expect_eq(|s| s.response().redirects, 3, "each redirect is shown");
        app.expect(|s| s.response().sent.starts_with(&format!("GET {api}/redirect/3")), "with what was sent");
        app.response().go_to(Part::Body);
        app.request().send_to(&format!("{api}/png"));
        app.expect(|s| s.response().picture, "a picture is shown");
    });

    step("a slow send is cancelled", || {
        app.request().send_to(&format!("{api}/slow"));
        app.request().cancel_send();
        app.expect(|s| s.response().cancelled, "the send is over");
    });

    step("Ctrl+S saves the request, and a draft into the collection", || {
        app.request().save();
        app.http().new_draft();
        app.request().type_url(&format!("{api}/json"));
        app.request().save_as("Health");
        app.http().expect_rows(
            &[COLLECTION, FOLDER, "GET Login", "WS Orders feed", "GET Health"],
            "the draft is in the collection",
        );
        app.http().show_tab("Login");
    });

    step("a value of the answer is kept in a variable by a rule, and the next request uses it", || {
        app.request().send_to(&format!("{api}/json"));
        app.response().show_as(BodyView::Tree);
        app.json().select_in_the_tree("$.name");
        app.response().extract_to("who");
        app.request().send();
        app.expect_eq(|s| s.response().status, "200 OK", "the rule is followed");
        app.request().send_to(&format!("{api}/echo?who={{{{who}}}}"));
        app.response().expect_body("/echo?who=Ada", "the value was sent");
    });

    step("the cookies the server set are listed, and thrown away", || {
        app.http().open_cookies();
        app.expect(|s| s.jar().iter().any(|cookie| cookie == "session"), "the cookie is in the jar");
        app.http().throw_cookies_away();
    });
}

fn other_kinds_of_requests(app: &mut App, api: &str) {
    step("a GraphQL request names the variables it lacks, and is sent", || {
        app.http().new_graphql_draft();
        app.request().type_name("Products");
        app.request()
            .type_query("query One($code: ID!) { product(code: $code) { id } }");
        app.expect(
            |s| s.request().missing.iter().any(|variable| variable == "$code"),
            "the variable is named",
        );
        app.request().add_missing_variables();
        app.expect(|s| s.request().variables_shown && s.request().missing.is_empty(), "it is added");
        app.request().send_to(&format!("{api}/echo"));
        app.response().expect_body("query One", "the query was sent");
        app.http().close_last_tab_discarding();
    });

    step("a WebSocket connects, its log shows what goes and comes, and a message kept is sent again", || {
        let socket = app.serve_socket();
        app.http().open("Orders feed");
        app.request().type_url(&socket);
        app.socket().flip_connection();
        app.expect_eq(|s| s.socket_log().len(), 1, "it is connected");
        app.socket().send("ping");
        app.expect_eq(
            |s| s.socket_log().iter().filter(|line| line.contains("ping")).count(),
            2,
            "the message went, and came back",
        );
        app.socket().keep();
        app.socket().send_kept();
        app.expect_eq(
            |s| s.socket_log().iter().filter(|line| line.contains("ping")).count(),
            4,
            "it went again, and came back",
        );
        app.capture("socket");
        app.socket().flip_connection();
        app.expect_eq(|s| s.socket_log().len(), 6, "it is disconnected");
        app.request().save();
    });
}

fn the_environments(app: &mut App, api: &str) {
    step("two environments are made, each with its colour and its secret", || {
        app.environments().open();
        app.environments().create("Local");
        app.environments().choose_colour(3);
        app.environments().add_variable("base_url", api);
        app.environments().add_secret("api_key", "l0cal");
        app.environments().create("Production");
        app.environments().choose_colour(4);
        app.environments().add_variable("base_url", api);
        app.environments().add_secret("api_key", "pr0d");
        app.environments().protect();
        app.capture("environments");
        app.environments().leave();
    });

    step("a variable takes the value of the environment chosen, and its card says from where", || {
        app.environments().choose("Local");
        app.http().open("Login");
        app.request().type_url("{{base_url}}/echo?key={{api_key}}");
        app.request().point_at_variable("base_url");
        app.expect_eq(|s| s.variable_card().value, api, "the card says its value");
        app.expect(|s| s.variable_card().from.contains("Local"), "and where it is from");
        app.request().point_at_variable("api_key");
        app.expect(
            |s| {
                let value = s.variable_card().value;
                !value.is_empty() && value.chars().all(|it| it == '•')
            },
            "the secret is masked",
        );
        app.request().reveal_variable();
        app.expect_eq(|s| s.variable_card().value, "l0cal", "and shown when asked");
        app.request().send();
        app.response().expect_body("/echo?key=l0cal", "both were sent");
    });

    step("a name set nowhere stops the send, and *Set in…* leads to where it goes", || {
        app.request().type_url("{{base_url}}/echo?{{nowhere}}");
        app.request().send();
        app.expect(|s| s.response().refused.contains("nowhere"), "the send is refused, the name said");
        app.request().point_at_variable("nowhere");
        app.request().define_variable();
        app.environments().type_value_of("nowhere", "found");
        app.environments().leave();
        app.request().send();
        app.response().expect_body("/echo?found", "it is set, and sent");
    });

    step("a protected environment asks before a POST, not before a GET", || {
        app.environments().choose("Production");
        app.request().type_url("{{base_url}}/echo?key={{api_key}}");
        app.request().send();
        app.response().expect_body("/echo?key=pr0d", "the GET left at once");
        app.request().choose_method(Method::Post);
        app.request().send();
        app.expect(
            |s| s.request().asked_before_sending && s.response().status.is_empty(),
            "the POST waits for a yes",
        );
        app.request().do_not_send();
        app.request().send();
        app.request().send_anyway();
        app.response().expect_body("POST /echo?key=pr0d", "the yes let it leave");
    });
}

fn as_code(app: &mut App) {
    step("the request is written as code, its secret left as a variable until a yes", || {
        app.code().open();
        app.expect(|s| s.code_written().contains("/echo?key="), "the address is there");
        app.expect(
            |s| {
                let code = s.code_written();
                !code.is_empty() && !code.contains("pr0d")
            },
            "the secret is not",
        );
        app.code().choose("fetch", "JavaScript · fetch");
        app.expect(|s| s.code_written().contains("await fetch("), "it is written for a browser");
        app.code().choose("elixir", "Elixir · Req");
        app.expect(|s| s.code_written().contains("Req.request!("), "and for Elixir");
        app.code().ask_secrets();
        app.code().include_secrets();
        app.expect(|s| s.code_written().contains("pr0d"), "the secret is there");
        app.capture("code");
        app.code().copy();
        app.clipboard().expect_saying("Req.request!(", "the code is copied");
        app.code().close();
    });
}

fn what_is_kept(app: &mut App, api: &str) {
    step("the history holds what was sent, its secrets masked", || {
        app.sends().open();
        app.sends().read_last_of("Login");
        app.expect(|s| s.send_read() && !s.mentions("pr0d"), "the secret is nowhere");
        app.capture("history");
    });

    step("a send is reopened in its request, another as a draft, and they are erased", || {
        app.sends().reopen();
        app.expect_eq(
            |s| s.request().url,
            format!("{api}/echo?key={{{{api_key}}}}"),
            "its request holds what was sent",
        );
        app.request().save();
        app.sends().open();
        app.sends().read_last_of("Products");
        app.sends().reopen();
        app.expect_eq(|s| s.tabs().len(), 4, "a draft is open beside the requests");
        app.http().close_last_tab_discarding();
        app.sends().open();
        app.sends().erase_first();
        app.sends().erase_all();
        app.sends().leave();
    });

    step("an answer is saved to a file, and another kept as a note", || {
        app.environments().choose("Local");
        app.request().choose_method(Method::Get);
        app.files().answer("large.txt");
        app.request().send_to(&format!("{api}/large"));
        app.response().save_to_file();
        app.files()
            .expect("large.txt", |bytes| bytes.len() > 1024 * 1024, "the whole answer is in the file");
        app.request().send_to(&format!("{api}/json"));
        app.response().save_as_note("Who is there");
        app.request().save();
        app.window().go_to(Area::Notes);
        app.notes().open("Who is there");
        app.editor().expect_code_holding("Ada", "the note holds the answer");
        app.editor().close();
    });
}
