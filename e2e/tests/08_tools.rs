//! Journey 8, « The tools »: the home and its search, the whole catalogue walked as one table, what
//! is remembered of it, an answer kept as a note, and the tools that read or write files.

use e2e::{App, Area, Copied, Given, Language, Screen, step};

/// A row per tool and reference: its name, what it is given, what it answers, and how that copies.
/// A tool added to the application is a row added here.
const CATALOGUE: &[(&str, Given, &str, Copied)] = &[
    ("Case converter", Given::Example, "parse_url_and_http_server", Copied::Shown("snake_case")),
    ("Line breaks", Given::Example, "2 lines trimmed", Copied::Shown("Result")),
    ("Text statistics", Given::Example, "34 distinct characters", Copied::Nothing),
    ("Diff", Given::Example, "+ 4 lines", Copied::Nothing),
    ("Hash / HMAC", Given::Example, MD5, Copied::Shown("MD5")),
    ("Passwords", Given::Example, "bits of entropy", Copied::Shown("#1")),
    ("Identifiers", Given::Example, "ULID · 26 characters, base32", Copied::Shown("every identifier")),
    ("JWT", Given::Example, "Valid signature.", Copied::Shown("Payload")),
    ("URL", Given::Example, "caf%C3%A9%20cr%C3%A8me", Copied::Shown("Encoded")),
    ("Base64 and other bases", Given::Example, "Q2Fmw6k=", Copied::Shown("Base64")),
    ("JSON ↔ YAML ↔ TOML ↔ XML", Given::Example, "codePostal = \"75001\"", Copied::Shown("Result")),
    ("Colours", Given::Example, "oklch(65.2% 0.19 253.2)", Copied::Shown("OKLCH")),
    ("JSON", Given::Example, "\"createdAt\"", Copied::Shown("Documents")),
    (
        "Fictitious identity",
        Given::Example,
        "the same person comes back",
        Copied::Shown("Document number (made up)"),
    ),
    ("Lorem ipsum", Given::Example, "Lorem ipsum dolor sit amet", Copied::Shown("Lorem ipsum")),
    ("QR code", Given::Example, "25 × 25 modules", Copied::Nothing),
    ("Dates and durations", Given::Example, "2023-11-14T22:13:20Z", Copied::Shown("ISO 8601 · UTC")),
    ("Time zones", Given::Example, "UTC+09:00", Copied::Holding("Asia/Tokyo", "+09:00")),
    ("Cron", Given::Example, "Every 15 minutes, from 9:00 to 18:00", Copied::Nothing),
    ("Sizes and transfer", Given::Example, "4,700,000,000", Copied::Raw("B", "4700000000")),
    ("Unix permissions", Given::Example, "chmod 754 file", Copied::Shown("chmod")),
    (
        "Luhn and IBAN",
        Given::Example,
        "FR76 3000 6000 0112 3456 7890 189",
        Copied::Raw("IBAN", "FR7630006000011234567890189"),
    ),
    ("CIDR subnets", Given::Example, "255.255.248.0", Copied::Shown("Mask")),
    ("HTTP status codes", Given::Search("teapot"), "418", Copied::Shown("418")),
    ("HTTP headers", Given::Search("etag"), "ETag", Copied::Shown("ETag")),
    ("MIME types", Given::Search("svg"), "image/svg+xml", Copied::Shown("image/svg+xml")),
    ("Common ports", Given::Search("postgres"), "5432", Copied::Shown("5432")),
    ("Unix signals", Given::Search("sigterm"), "SIGTERM", Copied::Shown("SIGTERM")),
    ("ASCII table", Given::Search("0x26"), "38", Copied::Shown("&")),
    ("Regex cheat sheet", Given::Search("lookahead"), "(?=…)", Copied::Shown("(?=…)")),
    ("Markdown cheat sheet", Given::Search("footnote"), "[^1]", Copied::Shown("[^1]")),
    ("Mustache cheat sheet", Given::Search("partial"), "{{> partial}}", Copied::Shown("{{> partial}}")),
];

/// Of « hello world », in the Example and in a file.
const MD5: &str = "5eb63bbbe01eeed093cb22bb8f5acdc3";
/// A favourite is not said again among the last ones opened.
const RECENT: [&str; 2] = ["Colours", "Mustache cheat sheet"];
const SPACE: &str = "Workshop";
const FOLDER: &str = "Digests";

#[test]
fn tools() {
    let mut app = App::open("08_tools");
    app.window().widen();
    step("in English, a space and a folder to keep answers in", || {
        app.prefs().change(|prefs| prefs.choose_language(Language::English));
        app.rail().new_space(SPACE);
        app.rail().new_folder(FOLDER);
    });

    the_home(&mut app);
    the_catalogue(&mut app);
    what_is_remembered(&mut app);
    with_the_notes(&mut app);
    with_files(&mut app);
    app.quit();
}

fn the_home(app: &mut App) {
    step("from the notes, the shortcut goes to the tools and their search", || {
        app.tools().go_to_search();
        app.expect_eq(|s| s.tools_listed().len(), CATALOGUE.len(), "the home lists every tool");
        app.capture("home");
    });

    step("a keyword finds the tool it is for, and Enter opens it", || {
        app.tools().search("crlf");
        app.expect(|s| s.tools_listed().iter().any(|tool| tool == "Line breaks"), "the tool answers");
        app.expect(
            |s| {
                let listed = s.tools_listed();
                !listed.is_empty() && !listed.iter().any(|tool| tool == "Hash / HMAC")
            },
            "the others are gone",
        );
        app.tools().open_first();
        app.expect_eq(Screen::tool_open, "Line breaks", "its tool opens");
    });

    step("what no tool answers is found in the references", || {
        app.tools().go_to_search();
        app.tools().search("418");
        app.tools().expect_answer("teapot", "the reference's row is shown");
        app.tools().open_first();
        app.expect_eq(Screen::tool_open, "HTTP status codes", "its reference opens");
    });

    step("the home is sorted by category", || {
        app.tools().go_to_search();
        app.tools().clear_search();
        app.tools().choose_category("Time");
        app.expect(|s| s.tools_listed().iter().any(|tool| tool == "Cron"), "the category's tools are listed");
        app.expect(
            |s| {
                let listed = s.tools_listed();
                !listed.is_empty() && !listed.iter().any(|tool| tool == "Hash / HMAC")
            },
            "the others are not",
        );
        app.tools().show_all();
        app.expect(|s| s.tools_listed().iter().any(|tool| tool == "Hash / HMAC"), "every tool is back");
    });
}

fn the_catalogue(app: &mut App) {
    for &(tool, given, answer, copied) in CATALOGUE {
        step(&format!("{tool}: opened from the keyboard, it answers, and its answer is copied"), || {
            app.tools().open_from_the_keyboard(tool);
            app.tools().give(given);
            app.tools().expect_answer(answer, "it answers");
            app.tools().expect_copied(copied, "the answer is copied");
        });
    }
}

fn what_is_remembered(app: &mut App) {
    step("a star makes a favourite, and the last ones opened are listed, over a relaunch", || {
        app.tools().open_from_the_keyboard("Cron");
        app.tools().flip_star();
        app.tools().open_from_the_keyboard("Colours");
        app.tools().go_to_search();
        app.tools().clear_search();
        app.expect(
            |s| s.tool_favourites().iter().any(|tool| tool == "Cron"),
            "the starred one is a favourite",
        );
        app.expect(
            |s| RECENT.iter().all(|name| s.tool_recents().iter().any(|tool| tool == *name)),
            "the last ones opened are listed",
        );
        app.relaunch_and_unlock();
        app.expect(|s| s.tool_favourites().iter().any(|tool| tool == "Cron"), "it still is");
        app.expect(
            |s| RECENT.iter().all(|name| s.tool_recents().iter().any(|tool| tool == *name)),
            "they still are",
        );
        app.capture("remembered");
    });
}

fn with_the_notes(app: &mut App) {
    step("*Save as note* files the answer where it is told, never what was typed", || {
        app.tools().open_from_the_keyboard("Hash / HMAC");
        app.tools().give(Given::Example);
        app.tools().expect_answer(MD5, "it answers");
        app.tools().save_as_note("Digests of a greeting", (SPACE, FOLDER), "checksum");
        app.window().go_to(Area::Notes);
        app.rail().open_folder(FOLDER);
        app.notes().open("Digests of a greeting");
        app.editor().expect_code_holding(MD5, "the note holds the answer");
        app.expect(
            |s| s.editor().code_shown && !s.editor().code.contains("hello world"),
            "and not what was typed",
        );
        app.expect(|s| s.editor().tags.iter().any(|tag| tag.contains("checksum")), "with its tag");
        app.editor().close();
    });

    step("a tool's text is filled from a note", || {
        app.notes().write_snippet("Search address", "a b&c");
        app.tools().open_from_the_keyboard("URL");
        app.tools().fill_from_note("Search address");
        app.tools().expect_answer("a%20b%26c", "it answers the note");
    });
}

fn with_files(app: &mut App) {
    step("a file is hashed", || {
        app.files().put("greeting.txt", b"hello world");
        app.files().answer("greeting.txt");
        app.tools().open_from_the_keyboard("Hash / HMAC");
        app.tools().hash_file();
        app.tools().expect_answer(MD5, "the file's digest is the text's");
        app.tools().expect_copied(Copied::Shown("MD5"), "it is copied");
    });

    step("a picture is read into Base64, decoded into what it shows, and saved back", || {
        app.files().put_picture("dot.png");
        app.files().answer("dot.png");
        app.tools().open_from_the_keyboard("Base64 and other bases");
        app.tools().encode_file();
        app.tools().expect_copied(Copied::Shown("Base64"), "its Base64 is copied");
        app.tools().decode_what_was_copied();
        app.expect(|s| s.decoded_picture().contains("1 × 1"), "the picture is shown, with its size");
        app.capture("base64");
        app.files().answer("back.png");
        app.tools().save_decoded();
        app.files()
            .expect_same("back.png", "dot.png", "the bytes saved are the picture's");
    });

    step("a QR code is saved as PNG and as SVG", || {
        app.tools().open_from_the_keyboard("QR code");
        app.tools().give(Given::Example);
        app.tools().expect_answer("25 × 25 modules", "the code is drawn");
        app.files().answer("code.png");
        app.tools().save_code_as_png();
        app.files()
            .expect("code.png", |bytes| bytes.starts_with(b"\x89PNG"), "the PNG is written");
        app.files().answer("code.svg");
        app.tools().save_code_as_svg();
        app.files()
            .expect("code.svg", |bytes| bytes.starts_with(b"<"), "the SVG is written");
    });

    step("fictitious people are saved", || {
        app.tools().open_from_the_keyboard("Fictitious identity");
        app.tools().give(Given::Example);
        app.files().answer("people.json");
        app.tools().export_people();
        app.files()
            .expect("people.json", |bytes| bytes.starts_with(b"["), "the people are written");
    });
}
