//! What each tool answers, case by case: what is typed, what is pressed, and the line that says it.

use std::sync::Arc;

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use platform::dialog::{Fixed, NoDialog};

use super::text_tests::{click, has, opened, output_values, type_in, value_of, waits_for};
use crate::notes::bench::{Bench, settle};
use crate::testing::painted;

enum Do {
    /// Into the field of that id.
    Type(&'static str, &'static str),
    Press(&'static str),
}
use Do::{Press, Type};

/// The tool with each thing done, and the line of that id on screen.
#[track_caller]
fn says(tool: &str, done: &[Do], id: &str) -> Harness<'static, Bench> {
    let mut harness = opened(tool);
    // The whole page: what is below the window is not drawn.
    harness.set_size(egui::vec2(1_300.0, 3_000.0));
    settle(&mut harness);
    for each in done {
        match each {
            Type(field, text) => type_in(&mut harness, field, text),
            Press(control) => click(&mut harness, control),
        }
    }
    waits_for(&mut harness, &format!("{tool} says {id}"), |harness| {
        has(harness, id)
    });
    for text in painted(&harness) {
        assert!(
            !text.contains("{{") && !text.starts_with("tools."),
            "{tool}: {text}"
        );
    }
    harness
}

fn saying(harness: &Harness<'_, Bench>, id: &str, part: &str) {
    let said = value_of(harness, id);
    assert!(said.contains(part), "{id}: {said:?} lacks {part:?}");
}

// Base64

#[test]
fn a_text_is_written_in_its_six_encodings_with_what_it_weighs() {
    let harness = says(
        "base64",
        &[Type("base64-input", "Café")],
        "base64-encodings",
    );
    let values = output_values(&harness);

    for value in [
        "Q2Fmw6k=",
        "Q2Fmw6k",
        "INQWNQ5J",
        "43 61 66 c3 a9",
        "67 97 102 195 169",
    ] {
        assert!(
            values.iter().any(|shown| shown == value),
            "{value} in {values:?}"
        );
    }
    saying(&harness, "base64-facts", "é");
}

#[test]
fn hexadecimal_is_spaced_and_lowercase_unless_asked() {
    let harness = says(
        "base64",
        &[
            Type("base64-input", "Café"),
            Press("base64-spaced"),
            Press("base64-uppercase"),
        ],
        "base64-encodings",
    );

    assert!(
        output_values(&harness)
            .iter()
            .any(|value| value == "436166C3A9")
    );
}

#[test]
fn what_is_decoded_says_how_it_was_read() {
    let harness = says(
        "base64",
        &[
            Press("base64-direction-1"),
            Type("base64-input", "Q2Fmw6k="),
        ],
        "base64-output",
    );
    saying(&harness, "base64-output", "Café");
    assert!(has(&harness, "base64-reading"));

    let harness = says(
        "base64",
        &[
            Press("base64-direction-1"),
            Type("base64-input", "data:text/plain;base64,Q2Fmw6k="),
        ],
        "base64-output",
    );
    saying(&harness, "base64-reading", "text/plain");
}

#[test]
fn what_does_not_decode_says_where() {
    for (typed, reading) in [
        ("Q2F*w6k=", "base64-reading-choice-1"),
        ("4x", "base64-reading-choice-4"),
        ("012", "base64-reading-choice-5"),
    ] {
        let harness = says(
            "base64",
            &[
                Press("base64-direction-1"),
                Type("base64-input", typed),
                Press(reading),
            ],
            "base64-problem",
        );
        assert!(!value_of(&harness, "base64-problem").is_empty());
    }
}

#[test]
fn bytes_that_are_no_text_are_offered_as_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("decoded.bin");
    let mut harness = says(
        "base64",
        &[
            Press("base64-direction-1"),
            Type("base64-input", "/wD+AQ=="),
        ],
        "base64-binary",
    );
    harness.state_mut().state.dialog = Arc::new(NoDialog);
    click(&mut harness, "base64-save-file");
    harness.state_mut().state.dialog = Arc::new(Fixed(file.clone()));
    assert!(!file.exists());

    click(&mut harness, "base64-save-file");
    waits_for(&mut harness, "the file is written", |_| file.exists());
    settle(&mut harness);
    assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0x00, 0xfe, 0x01]);
}

#[test]
fn a_file_is_read_as_its_two_base64() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("cafe.txt");
    std::fs::write(&file, "Café").unwrap();
    let mut harness = opened("base64");
    harness.state_mut().state.dialog = Arc::new(Fixed(file));
    click(&mut harness, "base64-source-1");
    click(&mut harness, "base64-pick-file");
    waits_for(&mut harness, "the file is read", |harness| {
        has(harness, "base64-file")
    });

    saying(&harness, "base64-file", "cafe.txt");
    assert_eq!(output_values(&harness), ["Q2Fmw6k=", "Q2Fmw6k"]);
}

#[test]
fn a_file_that_is_not_there_says_so() {
    let mut harness = opened("base64");
    harness.state_mut().state.dialog = Arc::new(Fixed("no-such-file.bin".into()));
    click(&mut harness, "base64-source-1");
    click(&mut harness, "base64-pick-file");

    waits_for(&mut harness, "it is refused", |harness| {
        has(harness, "base64-file-problem")
    });
}

#[test]
fn a_picture_decoded_is_shown_with_its_size() {
    // A 1 × 1 GIF.
    let gif = "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    let mut harness = says(
        "base64",
        &[Press("base64-direction-1"), Type("base64-input", gif)],
        "base64-image-facts",
    );
    saying(&harness, "base64-image-facts", "GIF · 1 × 1 px");
    waits_for(&mut harness, "it is drawn", |harness| {
        has(harness, "base64-image-picture")
    });
}

// Cron

#[test]
fn each_expression_is_read_in_words() {
    for expression in [
        "* * * * * *",
        "*/10 * * * * *",
        "5,20 * * * *",
        "0 * * * *",
        "0 */4 * * *",
        "0 2 1-15/2 * *",
        "0 2 L * *",
        "0 2 15W * *",
        "0 2 * * 5L",
        "0 2 * * 5#2",
        "0 2 1 1,7 *",
        "0 2 10 3 *",
    ] {
        let harness = says("cron", &[Type("cron-input", expression)], "cron-sentence");
        assert!(
            value_of(&harness, "cron-sentence").chars().count() > 8,
            "{expression}"
        );
    }
}

#[test]
fn a_shortcut_is_expanded_and_a_reboot_has_no_time() {
    let harness = says("cron", &[Type("cron-input", "@daily")], "cron-expanded");
    saying(&harness, "cron-expanded", "0 0 * * *");
    says("cron", &[Type("cron-input", "@reboot")], "cron-reboot");
}

#[test]
fn a_day_of_the_month_and_of_the_week_are_either_one() {
    says(
        "cron",
        &[Type("cron-input", "0 2 1 * 1")],
        "cron-either-day",
    );
}

#[test]
fn a_date_asked_of_a_schedule_is_answered_with_the_nearest_runs() {
    let harness = says(
        "cron",
        &[
            Type("cron-input", "0 2 * * *"),
            Type("cron-check", "2026-10-14 03:00"),
        ],
        "cron-nearest-after",
    );
    saying(&harness, "cron-nearest-before", "2026-10-14 02:00");
    saying(&harness, "cron-nearest-after", "2026-10-15 02:00");
    says(
        "cron",
        &[Type("cron-input", "0 2 * * *"), Type("cron-check", "soon")],
        "cron-verdict",
    );
}

#[test]
fn a_window_is_counted_or_says_why_not() {
    let window = |from, until| {
        [
            Type("cron-input", "0 2 * * *"),
            Type("cron-from", from),
            Type("cron-until", until),
        ]
    };
    let harness = says(
        "cron",
        &window("2026-10-01", "2026-10-31"),
        "cron-window-count",
    );
    saying(&harness, "cron-window-count", "30");
    for (from, until) in [
        ("soon", "2026-10-31"),
        ("2026-10-31", "2026-10-01"),
        ("2026-10-01", "2126-10-01"),
    ] {
        says("cron", &window(from, until), "cron-window-problem");
    }
}

#[test]
fn a_long_window_lists_its_first_and_last_runs() {
    let harness = says(
        "cron",
        &[
            Type("cron-input", "0 * * * *"),
            Type("cron-from", "2026-10-01"),
            Type("cron-until", "2026-10-31"),
        ],
        "cron-window-gap",
    );
    assert!(has(&harness, "cron-run"));
}

#[test]
fn an_expression_that_never_runs_says_so() {
    says("cron", &[Type("cron-input", "0 0 30 2 *")], "cron-no-runs");
}

#[test]
fn a_zone_is_found_chosen_and_left_for_the_local_one() {
    let mut harness = says(
        "cron",
        &[
            Type("cron-input", "0 2 * * *"),
            Type("cron-zone-search", "auckland"),
        ],
        "cron-zone-found-Pacific/Auckland",
    );
    click(&mut harness, "cron-zone-found-Pacific/Auckland");
    waits_for(&mut harness, "it is chosen", |harness| {
        has(harness, "cron-zone-local")
    });
    click(&mut harness, "cron-zone-local");
    assert!(!has(&harness, "cron-zone-local"));
}

// Dates and durations

#[test]
fn a_gap_is_measured_or_says_why_not() {
    let gap = |from, to| [Type("dates-from", from), Type("dates-to", to)];
    says(
        "dates",
        &gap("2026-10-14 10:00", "2026-10-16 12:30"),
        "dates-gap-calendar",
    );
    says(
        "dates",
        &gap("2026-10-16", "2026-10-14"),
        "dates-gap-negative",
    );
    says("dates", &gap("soon", "2026-10-14"), "dates-gap-problem");
}

#[test]
fn now_is_put_where_a_gap_ends() {
    let mut harness = opened("dates");
    type_in(&mut harness, "dates-from", "2026-01-01");
    click(&mut harness, "dates-to-now");

    assert!(!value_of(&harness, "dates-to").is_empty());
}

#[test]
fn a_duration_is_read_or_says_why_not() {
    says(
        "dates",
        &[Type("dates-duration", "PT1H30M")],
        "dates-duration-read",
    );
    says(
        "dates",
        &[Type("dates-duration", "1h 30m")],
        "dates-duration-read",
    );
    says("dates", &[Type("dates-duration", "P1M")], "dates-no-totals");
    says(
        "dates",
        &[Type("dates-duration", "1 furlong")],
        "dates-duration-problem",
    );
}

#[test]
fn a_date_that_does_not_read_says_so() {
    for typed in ["the day before", "2026-13-45"] {
        says("dates", &[Type("dates-input", typed)], "dates-problem");
    }
}

// Time zones

#[test]
fn zones_are_added_found_by_their_city_and_removed() {
    let mut harness = says(
        "zones",
        &[
            Type("zones-input", "2026-10-14 10:00"),
            Type("zones-search", "auckland"),
        ],
        "zones-found-Pacific/Auckland",
    );
    click(&mut harness, "zones-found-Pacific/Auckland");
    waits_for(&mut harness, "it is a row", |harness| {
        has(harness, "zones-remove-Pacific/Auckland")
    });
    click(&mut harness, "zones-remove-Pacific/Auckland");
    assert!(!has(&harness, "zones-remove-Pacific/Auckland"));
    says("zones", &[Type("zones-search", "zzzzz")], "zones-no-match");
}

#[test]
fn a_time_that_does_not_read_says_so() {
    says(
        "zones",
        &[Type("zones-input", "half past")],
        "zones-problem",
    );
}

// Hashes

#[test]
fn a_digest_says_what_it_could_be() {
    for digest in [
        "d41d8cd98f00b204e9800998ecf8427e",
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
        "abc",
        "not a digest at all",
        "LPJNul+wow4m6DsqxbninhsWHlwfp0JecwQzYpOLmCQ=",
    ] {
        says("hash", &[Type("hash-expected", digest)], "hash-shape");
    }
}

#[test]
fn a_digest_that_is_not_the_text_s_says_so() {
    let digest = "d41d8cd98f00b204e9800998ecf8427e";
    let harness = says(
        "hash",
        &[Type("hash-input", "hello"), Type("hash-expected", digest)],
        "hash-verdict",
    );
    assert!(!value_of(&harness, "hash-verdict").contains("MD5 matches"));
}

#[test]
fn a_file_is_hashed_and_one_that_is_not_there_says_so() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("hello.txt");
    std::fs::write(&file, "hello").unwrap();
    let mut harness = opened("hash");
    harness.state_mut().state.dialog = Arc::new(Fixed(file));
    click(&mut harness, "hash-source-1");
    click(&mut harness, "hash-pick-file");
    waits_for(&mut harness, "it is hashed", |harness| {
        has(harness, "hash-results")
    });
    let sha256 = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    assert!(output_values(&harness).iter().any(|value| value == sha256));

    harness.state_mut().state.dialog = Arc::new(Fixed("no-such-file.txt".into()));
    click(&mut harness, "hash-pick-file");
    waits_for(&mut harness, "it is refused", |harness| {
        has(harness, "hash-problem")
    });
}

// Checks

#[test]
fn each_iban_says_what_is_wrong_with_it() {
    for (iban, part) in [
        ("FR76 3000 6000 0112 3456 7890 189", ""),
        ("FR77 3000 6000 0112 3456 7890 189", "76"),
        ("FR76 3000 6000 0112", "27"),
        ("FR76 30!0", ""),
        ("ZZ68 5390 0754 7034", "ZZ"),
        ("DE89 3704 0044 0532 0130 00", ""),
        ("GB82 WEST 1234 5698 7654 32", ""),
    ] {
        let mut harness = opened("checks");
        type_in(&mut harness, "checks-input", iban);
        waits_for(&mut harness, iban, |harness| {
            has(harness, "checks-verdict") || has(harness, "checks-problem")
        });
        assert!(
            painted(&harness).iter().any(|text| text.contains(part)),
            "{iban}"
        );
    }
}

#[test]
fn a_number_is_checked_by_luhn_or_says_why_not() {
    for (number, id) in [
        ("4539 1488 0343 6467", "checks-verdict"),
        ("4539 1488 0343 6468", "checks-verdict"),
        ("7", "checks-problem"),
        ("4539x1488", "checks-problem"),
    ] {
        says(
            "checks",
            &[Press("checks-kind-1"), Type("checks-input", number)],
            id,
        );
    }
}

// Networks

#[test]
fn a_network_of_either_family_is_described() {
    for network in [
        "10.0.0.0/8",
        "192.168.1.17/29",
        "203.0.113.0/27",
        "2001:db8::/32",
        "fe80::1/64",
        "10.0.0.1",
    ] {
        says("cidr", &[Type("cidr-network", network)], "cidr-facts");
    }
    says(
        "cidr",
        &[Type("cidr-network", "300.0.0.0/8")],
        "cidr-problem",
    );
}

#[test]
fn an_address_is_in_a_network_or_out_of_it() {
    for address in ["10.1.2.3", "192.168.0.1", "not an address"] {
        says(
            "cidr",
            &[
                Type("cidr-network", "10.0.0.0/8"),
                Type("cidr-member", address),
            ],
            "cidr-membership",
        );
    }
}

#[test]
fn a_network_is_split_and_the_rest_counted() {
    let mut harness = says(
        "cidr",
        &[Type("cidr-network", "10.0.0.0/8")],
        "cidr-split-choice-11",
    );
    click(&mut harness, "cidr-split-choice-11");
    waits_for(&mut harness, "it is split", |harness| {
        painted(harness)
            .iter()
            .any(|text| text.contains("10.32.0.0/11"))
    });
}

#[test]
fn a_plan_says_what_has_no_room_and_what_does_not_read() {
    let plan = "web 100
huge 100000
nothing";
    let harness = says(
        "cidr",
        &[Type("cidr-network", "10.0.0.0/24"), Type("cidr-plan", plan)],
        "cidr-plan-lines",
    );
    assert!(
        painted(&harness)
            .iter()
            .any(|text| text.contains("10.0.0.0/25"))
    );
    assert!(
        painted(&harness)
            .iter()
            .any(|text| text.contains("nothing"))
    );
}

#[test]
fn a_list_of_networks_is_summed_and_what_does_not_read_is_named() {
    let list = "10.0.0.0/25
10.0.0.128/25
abc";
    let harness = says(
        "cidr",
        &[Type("cidr-network", "10.0.0.0/8"), Type("cidr-list", list)],
        "cidr-list-unreadable",
    );
    saying(&harness, "cidr-list-unreadable", "abc");
    assert!(
        painted(&harness)
            .iter()
            .any(|text| text.contains("10.0.0.0/24"))
    );
}

// Differences

#[test]
fn two_texts_are_compared_by_lines_words_or_characters() {
    for granularity in [
        "text-diff-granularity-0",
        "text-diff-granularity-1",
        "text-diff-granularity-2",
    ] {
        let harness = says(
            "diff",
            &[
                Type("text-diff-a", "one two\nthree"),
                Type("text-diff-b", "one too\nthree\nfour"),
                Press(granularity),
            ],
            "text-diff-added",
        );
        assert!(has(&harness, "text-diff-removed"));
    }
}

#[test]
fn a_difference_reads_side_by_side_or_as_one() {
    let harness = says(
        "diff",
        &[
            Type("text-diff-a", "one\ntwo"),
            Type("text-diff-b", "one\nthree"),
            Press("text-diff-layout-1"),
        ],
        "text-diff-unified",
    );
    let lines: Vec<String> = harness
        .query_all_by(|node| node.author_id() == Some("text-diff-unified-line"))
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert!(
        lines.contains(&"-two".to_owned()) && lines.contains(&"+three".to_owned()),
        "{lines:?}"
    );
}

#[test]
fn what_is_ignored_leaves_two_texts_identical() {
    says(
        "diff",
        &[
            Type("text-diff-a", "One  two"),
            Type("text-diff-b", "one two"),
            Press("text-diff-ignore-case"),
            Press("text-diff-ignore-whitespace"),
        ],
        "text-diff-identical",
    );
}

#[test]
fn two_documents_are_offered_as_values_and_a_text_as_text() {
    let mut harness = says(
        "diff",
        &[
            Type("text-diff-a", r#"{"a": 1}"#),
            Type("text-diff-b", r#"{"a": 2}"#),
        ],
        "text-diff-json",
    );
    click(&mut harness, "text-diff-as-values");
    waits_for(&mut harness, "compared as values", |harness| {
        has(harness, "structured-diff-modified")
    });

    let mut harness = says(
        "diff",
        &[
            Press("diff-mode-1"),
            Type("structured-diff-a", "just words"),
            Type("structured-diff-b", "other words"),
        ],
        "structured-diff-not-structured-a",
    );
    click(&mut harness, "structured-diff-as-text-a");
    waits_for(&mut harness, "compared as texts", |harness| {
        has(harness, "text-diff-rows")
    });
}

#[test]
fn values_are_compared_key_by_key_in_any_format() {
    for (a, b) in [
        (r#"{"a": 1, "c": {"d": 1}}"#, r#"{"a": 2, "e": {"f": 1}}"#),
        (r#"{"a": [1, 2]}"#, r#"{"a": null}"#),
        (r#"{"b": [1, 2]}"#, r#"{"b": [2, 1]}"#),
        ("a: 1\nb: two\n", "a: 1\nb: three\nc: 4\n"),
        ("a = 1\n[t]\nb = 2\n", "a = 1\n[t]\nb = 3\n"),
        ("<r><a>1</a></r>", "<r><a>2</a><b/></r>"),
    ] {
        says(
            "diff",
            &[
                Press("diff-mode-1"),
                Type("structured-diff-a", a),
                Type("structured-diff-b", b),
            ],
            "structured-diff-change",
        );
    }
}

#[test]
fn a_change_of_values_is_shown_where_it_is() {
    let mut harness = says(
        "diff",
        &[
            Press("diff-mode-1"),
            Type("structured-diff-a", r#"{"a": 1, "b": 2}"#),
            Type("structured-diff-b", r#"{"a": 1, "b": 3}"#),
        ],
        "structured-diff-change",
    );
    harness
        .query_all_by(|node| node.author_id() == Some("structured-diff-change"))
        .next()
        .unwrap()
        .click();
    settle(&mut harness);
    click(&mut harness, "structured-diff-layout-1");
    assert!(has(&harness, "structured-diff-line"));
}

#[test]
fn values_that_do_not_read_or_do_not_differ_say_so() {
    says(
        "diff",
        &[
            Press("diff-mode-1"),
            Type("structured-diff-a", r#"{"a": 1"#),
            Type("structured-diff-b", r#"{"a": 1}"#),
        ],
        "structured-diff-unreadable-a",
    );
    says(
        "diff",
        &[
            Press("diff-mode-1"),
            Type("structured-diff-a", r#"{"a": 1}"#),
            Type("structured-diff-b", r#"{ "a":1 }"#),
        ],
        "structured-diff-identical",
    );
}

// The others

#[test]
fn a_size_or_a_transfer_that_does_not_read_says_so() {
    says(
        "sizes",
        &[Type("sizes-input", "12 parsecs")],
        "sizes-problem",
    );
    says("sizes", &[Type("sizes-input", "1536 KiB")], "sizes-results");
}

#[test]
fn permissions_are_read_from_either_notation_or_refused() {
    says(
        "permissions",
        &[Type("permissions-symbolic", "rwxz")],
        "permissions-problem",
    );
    says(
        "permissions",
        &[Type("permissions-umask", "9")],
        "permissions-umask-problem",
    );
    says("permissions", &[], "permissions-umask-result");
}

#[test]
fn a_document_that_does_not_convert_says_so() {
    says(
        "convert",
        &[Type("convert-input", r#"{"a": "#)],
        "convert-unreadable",
    );
}

#[test]
fn a_token_that_is_no_token_says_so() {
    says("jwt", &[Type("jwt-token", "not.a.token")], "jwt-problem");
}

#[test]
fn a_url_that_does_not_read_says_so() {
    says(
        "url-codec",
        &[Press("url-tab-1"), Type("url-parser-input", "http://")],
        "url-parser-problem",
    );
}

/// What was shown of it goes with it, and nothing is left for the next opening.
#[test]
fn a_tool_cleared_has_nothing_typed_left() {
    for (tool, fields) in [
        ("base64", vec!["base64-input"]),
        ("cron", vec!["cron-input"]),
        ("dates", vec!["dates-input"]),
        ("checks", vec!["checks-input"]),
        ("cidr", vec!["cidr-network"]),
        ("diff", vec!["text-diff-a", "text-diff-b"]),
        ("hash", vec!["hash-input"]),
        ("jwt", vec!["jwt-token"]),
        ("url-codec", vec!["url-codec-decoded", "url-codec-encoded"]),
        ("convert", vec!["convert-input"]),
        ("text-stats", vec!["text-stats-input"]),
    ] {
        let mut harness = opened(tool);
        click(&mut harness, "tool-sample");
        waits_for(&mut harness, tool, |harness| {
            !value_of(harness, fields[0]).is_empty()
        });
        click(&mut harness, "tool-clear");
        for field in fields {
            assert_eq!(value_of(&harness, field), "", "{tool} {field}");
        }
    }
}

/// New York's, whatever the machine's own zone.
fn in_new_york(text: &str, id: &str) -> Harness<'static, Bench> {
    let here = "zones-type-in-America/New_York";
    let mut harness = says(
        "zones",
        &[Type("zones-input", "2026-07-01 12:00")],
        "zones-row",
    );
    if !has(&harness, here) {
        type_in(&mut harness, "zones-search", "new york");
        waits_for(&mut harness, "it is found", |harness| {
            has(harness, "zones-found-America/New_York")
        });
        click(&mut harness, "zones-found-America/New_York");
        waits_for(&mut harness, "it is a row", |harness| has(harness, here));
    }
    click(&mut harness, here);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    let field = |harness: &Harness<'_, Bench>| value_of(harness, "zones-input");
    harness
        .get_by(|node| node.author_id() == Some("zones-input"))
        .focus();
    harness.step();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.step();
    type_in(&mut harness, "zones-input", text);
    assert_eq!(field(&harness), text);
    waits_for(&mut harness, text, |harness| has(harness, id));
    harness
}

#[test]
fn a_time_the_clocks_repeated_is_one_of_two() {
    let mut harness = in_new_york("2026-11-01 01:30", "zones-reading-1");
    click(&mut harness, "zones-reading-1");
    waits_for(&mut harness, "the second is taken", |harness| {
        let second = harness.get_by(|node| node.author_id() == Some("zones-reading-1"));
        second.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    });
}

#[test]
fn a_time_the_clocks_skipped_says_so() {
    let harness = in_new_york("2026-03-08 02:30", "zones-problem");

    saying(&harness, "zones-problem", "America/New_York");
}

#[test]
fn now_is_put_where_a_time_is_typed() {
    let mut harness = opened("zones");
    click(&mut harness, "zones-now");
    waits_for(&mut harness, "a time is there", |harness| {
        !value_of(harness, "zones-input").is_empty()
    });
}

#[test]
fn a_negative_or_endless_size_says_so() {
    for text in ["-12 KB", "99999999999999999999999999999999999999 YB"] {
        says("sizes", &[Type("sizes-input", text)], "sizes-problem");
    }
}

/// Named by its field, so the wrong one is the one corrected.
#[test]
fn each_thing_wrong_with_a_transfer_is_said() {
    for (size, rate) in [
        ("lots", "100"),
        ("1", "fast"),
        ("-1", "100"),
        ("1", "0"),
        ("1", "-2"),
    ] {
        says(
            "sizes",
            &[Type("transfer-size", size), Type("transfer-rate", rate)],
            "transfer-problem",
        );
    }
}

#[test]
fn each_form_of_a_code_is_encoded() {
    for (kind, fields) in [
        (
            "qr-kind-3",
            [
                ("qr-to", "ada@example.test"),
                ("qr-subject", "Hello"),
                ("qr-body", "Body"),
                ("qr-to", "x"),
            ],
        ),
        (
            "qr-kind-4",
            [
                ("qr-name", "Ada Lovelace"),
                ("qr-phone", "+33 1 02 03 04 05"),
                ("qr-email", "ada@example.test"),
                ("qr-organisation", "Analytical"),
            ],
        ),
    ] {
        let mut done = vec![Press(kind)];
        done.extend(fields.map(|(field, text)| Type(field, text)));
        says("qr", &done, "qr-facts");
    }
}

#[test]
fn an_identifier_is_recognised_or_said_not_to_be() {
    for (text, id) in [
        ("0190163d-8694-739b-aea5-966c26f8ad91", "identifiers-facts"),
        ("00000000-0000-0000-0000-000000000000", "identifiers-facts"),
        ("507f1f77bcf86cd799439011", "identifiers-facts"),
        ("01ARZ3NDEKTSV4RRFFQ69G5FAV", "identifiers-facts"),
        ("8ZZZZZZZZZZZZZZZZZZZZZZZZZ", "identifiers-out-of-range"),
        ("V1StGXR8_Z5jdHi6B-myT", "identifiers-possible"),
        ("no id at all !", "identifiers-unrecognised"),
    ] {
        says("identifiers", &[Type("identifiers-checked", text)], id);
    }
}

#[test]
fn how_many_are_drawn_goes_by_one_within_its_bounds() {
    let mut harness = opened("identifiers");
    let count = |harness: &Harness<'_, Bench>| value_of(harness, "identifiers-count");
    assert_eq!(count(&harness), "5");
    click(&mut harness, "identifiers-more");
    assert_eq!(count(&harness), "6");
    for _ in 0..8 {
        click(&mut harness, "identifiers-fewer");
    }
    assert_eq!(count(&harness), "1");
}

#[test]
fn another_draw_gives_other_identifiers() {
    let mut harness = opened("identifiers");
    waits_for(&mut harness, "they are drawn", |harness| {
        has(harness, "identifiers-list")
    });
    let ids = |harness: &Harness<'_, Bench>| {
        painted(harness)
            .into_iter()
            .filter(|text| text.len() == 36 && text.matches('-').count() == 4)
            .collect::<Vec<_>>()
    };
    let before = ids(&harness);
    assert_eq!(before.len(), 5, "{before:?}");
    click(&mut harness, "identifiers-generate");
    waits_for(&mut harness, "others are drawn", |harness| {
        let now = ids(harness);
        now.len() == 5 && now != before
    });
}

/// Every tool that offers an example can be cleared of it.
#[test]
fn a_sample_is_gone_once_its_tool_is_cleared() {
    for entry in &super::TOOLS {
        let mut tool = (entry.make)();
        if !tool.has_sample() {
            continue;
        }
        tool.sample(i18n::Language::En);
        tool.clear();
        assert!(tool.result(i18n::Language::En).is_none(), "{}", entry.id);
    }
}

/// Copied in once, where the tool says a note can fill it.
#[test]
fn a_note_is_taken_in_wherever_a_tool_offers_to() {
    for entry in &super::TOOLS {
        for (slot, _) in entry.from_note {
            let mut tool = (entry.make)();
            let note = crate::tools::PickedNote {
                title: "Standup".to_owned(),
                content: "picked from a note".to_owned(),
                language: None,
            };
            tool.imported(slot, &note);
            let mut harness = opened(entry.id);
            harness.set_size(egui::vec2(1_300.0, 3_000.0));
            harness.state_mut().state.tools_view.put(entry.id, tool);
            settle(&mut harness);
            if entry.id == "qr" {
                click(&mut harness, "qr-kind-0");
            }
            assert!(
                painted(&harness)
                    .iter()
                    .any(|text| text.contains("picked from a note")),
                "{} {slot}",
                entry.id
            );
        }
    }
}
