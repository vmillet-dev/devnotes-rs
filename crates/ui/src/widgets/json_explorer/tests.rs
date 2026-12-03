//! The explorer's reads over views the core answered, as the reference's model specs had them.

use egui_kittest::kittest::Queryable;
use engine::json::model::{JsonOpening, JsonQuery, JsonView, explore};
use engine::json::parse::Span;
use engine::json::read::StructureFormat;

use super::reads::{find, preview, trail_of};
use super::{Explorer, ExplorerView, Mode, entry_at, span_of, utf16_slice};

const EVENT: &str =
    r#"{"id":"evt_1","data":{"object":{"amount":4900,"lines":[{"description":"Pro · mensuel"}]}}}"#;

fn view(text: &str, opening: JsonOpening) -> JsonView {
    explore(&JsonQuery {
        text: text.to_owned(),
        format: StructureFormat::Json,
        search: String::new(),
        opening,
    })
}

#[test]
fn a_row_is_found_in_its_node_and_its_trail_reads_the_parents() {
    let view = view(EVENT, JsonOpening::All);
    let found = find(&view.graph, "$.data.object.amount").unwrap();
    assert_eq!(found.node().path, "$.data.object");
    assert_eq!(
        trail_of(&view, "$.data.object.amount"),
        ["$", "$.data", "$.data.object", "$.data.object.amount"]
    );
}

#[test]
fn the_tree_s_depths_give_the_trail_of_a_line_the_graph_does_not_draw() {
    let mut view = view(EVENT, JsonOpening::All);
    view.graph.nodes.clear();
    assert_eq!(
        trail_of(&view, "$.data.object.lines"),
        ["$", "$.data", "$.data.object", "$.data.object.lines"]
    );
}

#[test]
fn the_innermost_entry_holds_the_caret() {
    let view = view(EVENT, JsonOpening::All);
    let at = EVENT.find("Pro").unwrap();
    let offset = u32::try_from(EVENT[..at].encode_utf16().count()).unwrap();
    assert_eq!(
        entry_at(&view, offset),
        Some("$.data.object.lines[0].description")
    );
    let span = span_of(&view, "$.data.object.lines[0].description").unwrap();
    assert_eq!(utf16_slice(EVENT, span), "\"Pro · mensuel\"");
}

#[test]
fn a_span_is_read_back_in_utf16_units_past_a_wide_character() {
    let text = "🦀: \"a\"";
    assert_eq!(utf16_slice(text, Span { start: 4, end: 7 }), "\"a\"");
    assert_eq!(utf16_slice(text, Span { start: 9, end: 12 }), "");
}

#[test]
fn the_preview_shows_one_level_its_containers_folded() {
    let view = view(EVENT, JsonOpening::All);
    let data = view
        .graph
        .nodes
        .iter()
        .find(|node| node.path == "$.data.object")
        .unwrap();
    assert_eq!(
        preview(data),
        "{\n  \"amount\": 4900,\n  \"lines\": [ … ]\n}"
    );
}

#[test]
fn folded_away_the_selection_falls_back_to_what_held_it_and_comes_back() {
    let open = view(EVENT, JsonOpening::All);
    let mut explorer = Explorer::default();
    explorer.select("$.data.object.amount");
    explorer.collapse_all(&open);
    let folded = view(
        EVENT,
        JsonOpening::Paths {
            paths: Vec::new(),
            reveal: None,
        },
    );
    assert_eq!(explorer.selected_path(&folded).as_deref(), Some("$.data"));
    assert_eq!(
        explorer.selected_path(&open).as_deref(),
        Some("$.data.object.amount")
    );
}

#[test]
fn stepping_to_a_match_reveals_it_and_wraps_around() {
    let mut explorer = Explorer::default();
    let found = explore(&JsonQuery {
        text: r#"{"a":"x","b":{"c":"x"}}"#.to_owned(),
        format: StructureFormat::Json,
        search: "x".to_owned(),
        opening: JsonOpening::Initial,
    });
    assert_eq!(explorer.step(&found, false).as_deref(), Some("$.b.c"));
    assert_eq!(explorer.step(&found, true).as_deref(), Some("$.a"));
    let asked = explorer.query(String::new(), StructureFormat::Json);
    assert!(matches!(
        asked.opening,
        JsonOpening::Paths { reveal: Some(path), .. } if path == "$.a"
    ));
}

#[test]
fn the_line_the_search_goes_to_is_scrolled_into_view() {
    let rows: Vec<String> = (0..300).map(|n| format!(r#""k{n}":{n}"#)).collect();
    let text = format!("{{{}}}", rows.join(","));
    let mut harness = crate::testing::harness()
        .with_size(egui::vec2(1_100.0, 800.0))
        .build_ui_state(
            |ui, (explorer, view, text): &mut (Explorer, JsonView, String)| {
                ExplorerView::new(explorer, view, text)
                    .mode(Mode::Tree)
                    .show(ui);
            },
            (Explorer::default(), view(&text, JsonOpening::All), text),
        );
    harness.run();
    let explorer = &mut harness.state_mut().0;
    explorer.select("$.k250");
    explorer.tree.reveal = true;
    harness.run();

    let line = harness.get_by(|node| node.description().as_deref() == Some("$.k250"));
    assert!(line.rect().bottom() <= 801.0, "{:?}", line.rect());
}

/// Escape is the window's once there is nothing to empty.
#[test]
fn escape_empties_the_search_and_stays_in_it() {
    let state = (Explorer::default(), 0);
    let mut harness = crate::testing::harness()
        .with_size(egui::vec2(1_100.0, 800.0))
        .build_ui_state(
            |ui, (explorer, escapes): &mut (Explorer, usize)| {
                let view = view(EVENT, JsonOpening::All);
                ExplorerView::new(explorer, &view, EVENT).show(ui);
                *escapes += usize::from(ui.input(|input| input.key_pressed(egui::Key::Escape)));
            },
            state,
        );
    harness.run();
    harness
        .get_by(|node| node.author_id() == Some("json-search"))
        .click();
    harness.run();
    harness
        .get_by(|node| node.author_id() == Some("json-search"))
        .type_text("pro");
    harness.run();
    assert_eq!(harness.state().0.search, "pro");

    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(
        (harness.state().0.search.as_str(), harness.state().1),
        ("", 0)
    );
    assert!(
        harness
            .get_by(|node| node.author_id() == Some("json-search"))
            .is_focused()
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().1, 1);
}

#[test]
fn the_count_starts_over_when_the_document_lost_the_match_it_was_on() {
    let found = |text: &str| {
        explore(&JsonQuery {
            text: text.to_owned(),
            format: StructureFormat::Json,
            search: "x".to_owned(),
            opening: JsonOpening::All,
        })
    };
    let mut explorer = Explorer::default();
    let before = found(r#"{"a":"x","b":"x","c":"x"}"#);
    for path in ["$.a", "$.b", "$.c"] {
        assert_eq!(explorer.step(&before, true).as_deref(), Some(path));
    }
    let after = found(r#"{"a":"x","b":"x"}"#);

    assert_eq!(explorer.step(&after, true).as_deref(), Some("$.a"));
}

/// Beside the tree and the graph are a panel and a breadcrumb, where egui would take the focus.
#[test]
fn the_arrows_stay_in_the_tree_and_in_the_graph() {
    use egui::Key;
    for (mode, entry, steps) in [
        (
            Mode::Tree,
            "json-line",
            [
                (Key::ArrowRight, "$.id"),
                (Key::ArrowDown, "$.data"),
                (Key::ArrowDown, "$.data.object"),
                (Key::ArrowUp, "$.data"),
            ],
        ),
        (
            Mode::Graph,
            "json-row",
            [
                (Key::ArrowRight, "$.id"),
                (Key::ArrowDown, "$.data"),
                (Key::ArrowUp, "$.id"),
                (Key::ArrowLeft, "$"),
            ],
        ),
    ] {
        let mut harness = crate::testing::harness()
            .with_size(egui::vec2(1_100.0, 800.0))
            .build_ui_state(
                move |ui, explorer: &mut Explorer| {
                    let view = view(EVENT, JsonOpening::All);
                    ExplorerView::new(explorer, &view, EVENT)
                        .mode(mode)
                        .show(ui);
                },
                Explorer::default(),
            );
        harness.run();
        harness
            .get_by(|node| {
                node.author_id() == Some(entry) && node.description().as_deref() == Some("$.id")
            })
            .click();
        harness.run();
        for (at, (key, path)) in steps.into_iter().enumerate() {
            harness.key_press(key);
            harness.run();
            let selected = harness.state().selected.as_deref();
            assert_eq!(selected, Some(path), "{mode:?}, step {at}");
        }
    }
}
