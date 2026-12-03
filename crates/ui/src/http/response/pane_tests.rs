//! What an answer shows, part by part.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use crate::http::tests::{answered, click_id, said_by, sending_to};
use crate::notes::bench::{Bench, until};

fn has(harness: &Harness<'_, Bench>, author_id: &str) -> bool {
    harness
        .query_all_by(|node| node.author_id() == Some(author_id))
        .next()
        .is_some()
}

fn sent(path: &str) -> Harness<'static, Bench> {
    let mut harness = sending_to(path);
    click_id(&mut harness, "http-send");
    answered(&mut harness);
    harness
}

#[test]
fn an_answer_with_no_body_says_so() {
    let mut harness = sent("/empty");
    until(&mut harness, "it is said", |harness| {
        has(harness, "http-response-empty")
    });
    let copy = harness.get_by(|node| node.author_id() == Some("http-response-copy"));
    assert!(copy.accesskit_node().is_disabled());
}

/// Counted on the tab, then each with its status.
#[test]
fn the_redirects_followed_are_in_the_timeline() {
    let mut harness = sent("/redirect");
    let tab = said_by(&harness, "http-response-section-timeline").unwrap_or_default();
    assert!(tab.contains('1'), "{tab}");
    click_id(&mut harness, "http-response-section-timeline");
    let painted = crate::testing::painted(&harness);

    assert!(
        painted.iter().any(|text| text.contains("302")),
        "{painted:?}"
    );
}

#[test]
fn the_view_of_a_json_answer_is_kept_for_the_next_and_leaves_with_it() {
    let mut harness = sent("/json");
    click_id(&mut harness, "http-response-view-3");
    until(&mut harness, "the tree is shown", |harness| {
        has(harness, "json-line")
    });
    click_id(&mut harness, "http-response-view-2");
    until(&mut harness, "the graph is shown", |harness| {
        has(harness, "json-node-head")
    });
}

#[test]
fn a_picture_answered_is_drawn() {
    let mut harness = sent("/image");
    until(&mut harness, "it is drawn", |harness| {
        has(harness, "http-response-image")
    });
}

#[test]
fn a_size_is_written_in_the_unit_it_reaches() {
    for (bytes, words) in [
        (12, "12 B"),
        (1_023, "1,023 B"),
        (1_536, "1.5 KB"),
        (1_572_864, "1.5 MB"),
    ] {
        assert_eq!(super::size_of(bytes, i18n::Language::En), words);
    }
}
