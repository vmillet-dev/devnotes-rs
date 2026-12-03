//! The explorer on screen, over what the core answers of the text at each frame.

use egui::{Event, Key, Modifiers, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use engine::json::model::{JsonView, explore};
use engine::json::parse::JsonErrorReason;
use engine::json::read::StructureFormat;
use i18n::Language;

use super::{Explorer, ExplorerView, Mode, Output, graph, reason, size_words};
use crate::testing;

const ORDER: &str = r#"{"id":7,"paid":true,"lines":[{"name":"Pro"},{"name":"Basic"}],"note":null}"#;

struct Screen {
    explorer: Explorer,
    text: String,
    format: StructureFormat,
    mode: Mode,
    with_code: bool,
    extractable: bool,
    /// What the frames answered since it was last read.
    said: Output,
}

impl Screen {
    fn view(&self) -> JsonView {
        explore(&self.explorer.query(self.text.clone(), self.format))
    }

    fn selected(&self) -> Option<String> {
        self.explorer.selected_path(&self.view())
    }
}

fn screen(text: &str, mode: Mode) -> Harness<'static, Screen> {
    sized(text, mode, vec2(1_100.0, 800.0))
}

fn sized(text: &str, mode: Mode, size: egui::Vec2) -> Harness<'static, Screen> {
    let state = Screen {
        explorer: Explorer::default(),
        text: text.to_owned(),
        format: StructureFormat::Json,
        mode,
        with_code: true,
        extractable: false,
        said: Output::default(),
    };
    let mut harness = testing::harness().with_size(size).build_ui_state(
        |ui, screen: &mut Screen| {
            let view = screen.view();
            let output = ExplorerView::new(&mut screen.explorer, &view, &screen.text)
                .mode(screen.mode)
                .format(screen.format)
                .with_code(screen.with_code)
                .extractable(screen.extractable)
                .language(Language::En)
                .show(ui);
            let said = &mut screen.said;
            said.chosen = output.chosen.or(said.chosen.take());
            said.show_in_code = output.show_in_code.or(said.show_in_code);
            said.extract = output.extract.or(said.extract.take());
            said.tree_proposed |= output.tree_proposed;
        },
        state,
    );
    harness.run();
    harness
}

fn graph_of(text: &str) -> Harness<'static, Screen> {
    screen(text, Mode::Graph)
}

fn tree_of(text: &str) -> Harness<'static, Screen> {
    screen(text, Mode::Tree)
}

fn present(harness: &Harness<'_, Screen>, author_id: &str) -> bool {
    harness
        .query_all_by(|node| node.author_id() == Some(author_id))
        .next()
        .is_some()
}

fn click(harness: &mut Harness<'_, Screen>, author_id: &str) {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .click();
    harness.run();
}

fn said(harness: &Harness<'_, Screen>, author_id: &str) -> String {
    let node = harness.get_by(|node| node.author_id() == Some(author_id));
    let node = node.accesskit_node();
    node.value().or_else(|| node.label()).unwrap_or_default()
}

/// The entries on screen: nodes, rows or lines, by their path.
fn shown(harness: &Harness<'_, Screen>) -> Vec<String> {
    harness
        .query_all_by(|node| {
            matches!(
                node.author_id(),
                Some("json-node-head" | "json-row" | "json-line")
            )
        })
        .filter_map(|node| node.accesskit_node().description())
        .collect()
}

fn entry<'a>(
    harness: &'a Harness<'_, Screen>,
    author_id: &'a str,
    path: &'a str,
) -> egui_kittest::Node<'a> {
    harness.get_by(|node| {
        node.author_id() == Some(author_id) && node.description().as_deref() == Some(path)
    })
}

fn pick(harness: &mut Harness<'_, Screen>, author_id: &str, path: &str) {
    entry(harness, author_id, path).click();
    harness.run();
}

fn press(harness: &mut Harness<'_, Screen>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

fn walk(harness: &mut Harness<'_, Screen>, steps: &[(Key, &str)]) {
    for (at, (key, path)) in steps.iter().enumerate() {
        press(harness, Modifiers::NONE, *key);
        let selected = harness.state().selected();
        assert_eq!(selected.as_deref(), Some(*path), "step {at}, {key:?}");
    }
}

fn copied(harness: &mut Harness<'_, Screen>, author_id: &str) -> Option<String> {
    harness
        .get_by(|node| node.author_id() == Some(author_id))
        .click();
    let mut copied = None;
    for _ in 0..4 {
        harness.step();
        let commands = &harness.output().platform_output.commands;
        copied = copied.or_else(|| {
            commands.iter().find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
        });
    }
    copied
}

fn searches(harness: &mut Harness<'_, Screen>, words: &str) {
    harness
        .get_by(|node| node.author_id() == Some("json-search"))
        .click();
    harness.run();
    harness
        .get_by(|node| node.author_id() == Some("json-search"))
        .type_text(words);
    for _ in 0..6 {
        harness.step();
    }
    harness.run();
}

// The graph

#[test]
fn a_node_clicked_is_the_selection() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-node-head", "$.lines");

    assert_eq!(said(&harness, "json-selected-path"), "$.lines");
    assert_eq!(harness.state().said.chosen.as_deref(), Some("$.lines"));
}

#[test]
fn a_row_that_holds_a_value_is_selected_and_one_that_opens_folds_and_unfolds() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-row", "$.id");
    assert_eq!(said(&harness, "json-selected-path"), "$.id");
    assert!(shown(&harness).contains(&"$.lines[0]".to_owned()));

    pick(&mut harness, "json-row", "$.lines");
    assert!(!shown(&harness).contains(&"$.lines[0]".to_owned()));
    pick(&mut harness, "json-row", "$.lines");
    assert!(shown(&harness).contains(&"$.lines[0]".to_owned()));
}

/// Down the rows and no further, into a child, back to the row that opened it.
#[test]
fn the_arrows_walk_the_graph() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-node-head", "$");
    walk(
        &mut harness,
        &[
            (Key::ArrowUp, "$"),
            (Key::ArrowDown, "$.id"),
            (Key::ArrowUp, "$"),
            (Key::ArrowRight, "$.id"),
            (Key::ArrowRight, "$.id"),
            (Key::ArrowDown, "$.paid"),
            (Key::ArrowDown, "$.lines"),
            (Key::ArrowRight, "$.lines"),
            (Key::ArrowDown, "$.lines[0]"),
            (Key::ArrowDown, "$.lines[1]"),
            (Key::ArrowDown, "$.lines[1]"),
            (Key::ArrowLeft, "$.lines"),
            (Key::ArrowLeft, "$.lines"),
            (Key::ArrowLeft, "$"),
            (Key::ArrowLeft, "$"),
        ],
    );
}

#[test]
fn the_first_arrow_puts_the_cursor_on_the_root() {
    for key in [
        Key::ArrowDown,
        Key::ArrowUp,
        Key::ArrowLeft,
        Key::ArrowRight,
    ] {
        let mut harness = graph_of(ORDER);
        harness
            .get_by(|node| node.author_id() == Some("json-graph"))
            .focus();
        harness.run();
        walk(&mut harness, &[(key, "$")]);
    }
}

#[test]
fn a_row_is_opened_by_the_right_arrow_and_either_by_enter_or_space() {
    for (key, then) in [
        (Key::Enter, false),
        (Key::Space, false),
        (Key::ArrowRight, true),
    ] {
        let mut harness = graph_of(ORDER);
        pick(&mut harness, "json-node-head", "$");
        for _ in 0..3 {
            press(&mut harness, Modifiers::NONE, Key::ArrowDown);
        }
        press(&mut harness, Modifiers::NONE, Key::Enter);
        assert!(
            !shown(&harness).contains(&"$.lines[0]".to_owned()),
            "folded"
        );
        press(&mut harness, Modifiers::NONE, key);
        assert!(
            shown(&harness).contains(&"$.lines[0]".to_owned()),
            "{key:?}"
        );
        press(&mut harness, Modifiers::NONE, key);
        assert_eq!(
            shown(&harness).contains(&"$.lines[0]".to_owned()),
            then,
            "{key:?}"
        );
    }
}

/// It goes up until the root, whose Escape is the window's.
#[test]
fn escape_goes_back_up_the_graph() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-row", "$.lines[0]");
    let names: Vec<_> = (0..4)
        .map(|_| {
            press(&mut harness, Modifiers::NONE, Key::Escape);
            harness.state().selected().unwrap()
        })
        .collect();

    assert_eq!(names, ["$.lines", "$.lines", "$", "$"]);
}

#[test]
fn shift_and_an_arrow_fold_everything_or_open_it() {
    for mode in [Mode::Graph, Mode::Tree] {
        let mut harness = screen(ORDER, mode);
        let first = if mode == Mode::Graph {
            "json-node-head"
        } else {
            "json-line"
        };
        pick(
            &mut harness,
            first,
            if mode == Mode::Graph { "$" } else { "$.id" },
        );
        press(&mut harness, Modifiers::SHIFT, Key::ArrowLeft);
        assert!(
            !shown(&harness).contains(&"$.lines[0]".to_owned()),
            "{mode:?}"
        );
        press(&mut harness, Modifiers::SHIFT, Key::ArrowRight);
        assert!(
            shown(&harness).contains(&"$.lines[0]".to_owned()),
            "{mode:?}"
        );
    }
}

#[test]
fn the_buttons_fold_everything_and_open_it() {
    for mode in [Mode::Graph, Mode::Tree] {
        let mut harness = screen(ORDER, mode);
        click(&mut harness, "json-collapse-all");
        assert!(
            !shown(&harness).contains(&"$.lines[0]".to_owned()),
            "{mode:?}"
        );
        click(&mut harness, "json-open-all");
        assert!(
            shown(&harness).contains(&"$.lines[0]".to_owned()),
            "{mode:?}"
        );
    }
}

#[test]
fn alt_and_an_arrow_move_the_node_and_the_layout_is_reset() {
    for (key, step) in [
        (Key::ArrowLeft, vec2(-2.0, 0.0)),
        (Key::ArrowRight, vec2(2.0, 0.0)),
        (Key::ArrowUp, vec2(0.0, -1.0)),
        (Key::ArrowDown, vec2(0.0, 1.0)),
    ] {
        let mut harness = graph_of(ORDER);
        assert!(!present(&harness, "json-reset-layout"));
        pick(&mut harness, "json-node-head", "$.lines");
        press(&mut harness, Modifiers::ALT, key);
        assert_eq!(harness.state().explorer.offsets["$.lines"], step, "{key:?}");

        click(&mut harness, "json-reset-layout");
        assert!(harness.state().explorer.offsets.is_empty());
    }
}

/// Moved back where it was placed, there is nothing to reset.
#[test]
fn a_node_moved_there_and_back_is_not_moved() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-node-head", "$.lines");
    press(&mut harness, Modifiers::ALT, Key::ArrowLeft);
    press(&mut harness, Modifiers::ALT, Key::ArrowRight);

    assert!(!present(&harness, "json-reset-layout"));
}

fn drag(harness: &mut Harness<'_, Screen>, from: Pos2, by: egui::Vec2) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(Event::PointerMoved(from));
    harness.event(button(from, true));
    harness.run();
    for part in 1..=4_u8 {
        harness.event(Event::PointerMoved(from + by * (f32::from(part) / 4.0)));
        harness.run();
    }
    harness.event(button(from + by, false));
    harness.run();
}

fn centre(node: &egui_kittest::Node<'_>) -> Pos2 {
    node.rect().center()
}

#[test]
fn a_node_dragged_is_moved_and_not_clicked() {
    let mut harness = graph_of(ORDER);
    let from = centre(&entry(&harness, "json-node-head", "$.lines"));
    drag(&mut harness, from, vec2(40.0, 48.0));

    let moved = harness.state().explorer.offsets["$.lines"];
    assert!((moved.y - 2.0).abs() < 0.3 && moved.x > 1.0, "{moved:?}");
    assert_eq!(harness.state().said.chosen, None);
    let after = centre(&entry(&harness, "json-node-head", "$.lines"));
    assert!(
        (after - from - vec2(40.0, 48.0)).length() < 8.0,
        "{after:?}"
    );
}

#[test]
fn the_ground_dragged_or_scrolled_pans_the_graph() {
    let mut harness = graph_of(ORDER);
    let before = centre(&entry(&harness, "json-node-head", "$"));
    drag(&mut harness, egui::pos2(500.0, 700.0), vec2(30.0, -20.0));
    let panned = centre(&entry(&harness, "json-node-head", "$"));
    assert!(
        (panned - before - vec2(30.0, -20.0)).length() < 8.0,
        "{before:?} {panned:?}"
    );
    assert!(harness.state().explorer.offsets.is_empty());

    scroll(&mut harness, 25.0);
    let scrolled = centre(&entry(&harness, "json-node-head", "$"));
    assert!(
        (scrolled - panned - vec2(0.0, 25.0)).length() < 2.0,
        "{panned:?} {scrolled:?}"
    );
}

fn scroll(harness: &mut Harness<'_, Screen>, by: f32) {
    harness.event(Event::PointerMoved(egui::pos2(500.0, 600.0)));
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, by),
        modifiers: Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    for _ in 0..30 {
        harness.step();
    }
}

fn zoom(harness: &Harness<'_, Screen>) -> String {
    said(harness, "json-zoom-reset")
}

#[test]
fn the_zoom_goes_by_steps_between_its_two_ends() {
    let mut harness = graph_of(ORDER);
    assert_eq!(zoom(&harness), "100 %");
    let mut seen = Vec::new();
    for _ in 0..4 {
        click(&mut harness, "json-zoom-in");
        seen.push(zoom(&harness));
    }
    assert_eq!(seen, ["125 %", "150 %", "200 %", "200 %"]);
    click(&mut harness, "json-zoom-reset");
    assert_eq!(zoom(&harness), "100 %");
    seen.clear();
    for _ in 0..6 {
        click(&mut harness, "json-zoom-out");
        seen.push(zoom(&harness));
    }
    assert_eq!(seen, ["80 %", "67 %", "50 %", "40 %", "25 %", "25 %"]);
}

/// Around the middle of the ground: what is under the eye stays there.
#[test]
fn the_zoom_keeps_the_middle_where_it_is() {
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), vec2(400.0, 300.0));
    let mut ground = graph::Ground::default();
    let middle = |ground: &graph::Ground| (rect.size() / 2.0 - ground.pan()) / ground.zoom();
    let before = middle(&ground);
    ground.zoom_to(rect, 2.0);

    assert!((middle(&ground) - before).length() < 0.01);
}

#[test]
fn fit_brings_the_whole_graph_in() {
    let many: Vec<String> = (0..6)
        .map(|n| format!(r#""k{n}":{{"a":{{"b":[1]}}}}"#))
        .collect();
    let mut harness = sized(
        &format!("{{{}}}", many.join(",")),
        Mode::Graph,
        vec2(700.0, 400.0),
    );
    let nodes = harness.state().view().graph.nodes.len();
    let heads = |harness: &Harness<'_, Screen>| {
        harness
            .query_all_by(|node| node.author_id() == Some("json-node-head"))
            .count()
    };
    assert!(heads(&harness) < nodes);

    click(&mut harness, "json-fit");
    assert_eq!(heads(&harness), nodes);
}

#[test]
fn fit_never_goes_past_the_size_of_the_text() {
    let mut harness = graph_of(ORDER);
    click(&mut harness, "json-zoom-in");
    click(&mut harness, "json-fit");

    assert_eq!(zoom(&harness), "100 %");
}

/// However large, it stays readable: the rest is panned to.
#[test]
fn fit_never_goes_under_the_smallest_zoom() {
    let many: Vec<String> = (0..60)
        .map(|n| format!(r#""k{n}":{{"a":{{"b":[1]}}}}"#))
        .collect();
    let mut harness = graph_of(&format!("{{{}}}", many.join(",")));
    click(&mut harness, "json-open-all");
    click(&mut harness, "json-fit");

    assert_eq!(zoom(&harness), "25 %");
}

#[test]
fn rows_past_what_a_node_shows_are_counted() {
    let many: Vec<String> = (0..260).map(|n| n.to_string()).collect();
    let mut harness = sized(
        &format!("[{}]", many.join(",")),
        Mode::Graph,
        vec2(1_100.0, 5_300.0),
    );
    harness.run();

    let painted = testing::painted(&harness);
    assert!(
        painted.iter().any(|words| words.contains("60")),
        "{painted:?}"
    );
    assert!(shown(&harness).contains(&"$[199]".to_owned()));
    assert!(!shown(&harness).contains(&"$[200]".to_owned()));
}

#[test]
fn a_graph_too_large_is_folded_and_proposes_the_tree() {
    let objects = vec![r#"{"a":1}"#; 200].join(",");
    let arrays: Vec<String> = (0..11).map(|n| format!(r#""k{n}":[{objects}]"#)).collect();
    let mut harness = graph_of(&format!("{{{}}}", arrays.join(",")));
    click(&mut harness, "json-open-all");
    assert!(present(&harness, "json-folded"));

    click(&mut harness, "json-show-tree");
    assert!(harness.state().said.tree_proposed);
}

/// Its cursor out of sight, the ground pans to it.
#[test]
fn the_cursor_is_brought_into_view() {
    let rows: Vec<String> = (0..60).map(|n| format!(r#""k{n}":{n}"#)).collect();
    let mut harness = graph_of(&format!("{{{}}}", rows.join(",")));
    pick(&mut harness, "json-node-head", "$");
    for _ in 0..50 {
        press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    }
    let low = entry(&harness, "json-row", "$.k49").rect();
    assert!(low.bottom() < 764.0 && low.top() > 60.0, "{low:?}");
    for _ in 0..50 {
        press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    }
    let head = entry(&harness, "json-node-head", "$").rect();
    assert!(head.top() >= 59.0, "{head:?}");
}

#[test]
fn the_breadcrumb_names_what_holds_the_selection_and_goes_there() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-row", "$.lines[1]");
    let crumbs = harness.get_by(|node| node.author_id() == Some("json-crumbs"));
    let named = crumbs.accesskit_node().label().unwrap_or_default();
    assert_eq!(named.split(" › ").count(), 3, "{named}");

    let label = named.split(" › ").next().unwrap().to_owned();
    harness
        .get_by(|node| {
            node.role() == egui::accesskit::Role::Link
                && node.label().as_deref() == Some(label.as_str())
        })
        .click();
    harness.run();
    assert_eq!(harness.state().selected().as_deref(), Some("$"));
}

// The tree

/// ← folds a line open and goes to what holds one that is not; → opens it, then goes into it.
#[test]
fn the_arrows_walk_the_tree() {
    let mut harness = tree_of(ORDER);
    pick(&mut harness, "json-line", "$.id");
    walk(
        &mut harness,
        &[
            (Key::ArrowUp, "$"),
            (Key::ArrowUp, "$"),
            (Key::ArrowDown, "$.id"),
            (Key::ArrowRight, "$.id"),
            (Key::ArrowDown, "$.paid"),
            (Key::ArrowDown, "$.lines"),
            (Key::ArrowRight, "$.lines[0]"),
            (Key::ArrowLeft, "$.lines[0]"),
            (Key::ArrowLeft, "$.lines"),
            (Key::ArrowLeft, "$.lines"),
            (Key::ArrowLeft, "$"),
            (Key::ArrowLeft, "$"),
        ],
    );
}

#[test]
fn a_line_is_opened_and_folded_by_a_click_and_by_the_keys() {
    let mut harness = tree_of(ORDER);
    let open = |harness: &Harness<'_, Screen>| shown(harness).contains(&"$.lines[0]".to_owned());
    assert!(open(&harness));
    pick(&mut harness, "json-line", "$.lines");
    assert!(!open(&harness));
    for (key, then) in [
        (Key::ArrowRight, true),
        (Key::Enter, false),
        (Key::Space, true),
    ] {
        press(&mut harness, Modifiers::NONE, key);
        assert_eq!(open(&harness), then, "{key:?}");
    }
}

#[test]
fn the_tree_stops_at_its_last_line() {
    let mut harness = tree_of(r#"{"a":1}"#);
    pick(&mut harness, "json-line", "$.a");
    walk(&mut harness, &[(Key::ArrowDown, "$.a")]);
}

#[test]
fn the_line_reached_by_the_keys_is_scrolled_into_view() {
    let rows: Vec<String> = (0..80).map(|n| format!(r#""k{n}":{n}"#)).collect();
    let mut harness = tree_of(&format!("{{{}}}", rows.join(",")));
    pick(&mut harness, "json-line", "$.k0");
    for _ in 0..70 {
        press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    }
    let low = entry(&harness, "json-line", "$.k70").rect();
    assert!(low.bottom() <= 801.0 && low.top() > 56.0, "{low:?}");
    for _ in 0..70 {
        press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    }
    let high = entry(&harness, "json-line", "$.k0").rect();
    assert!(high.top() > 50.0, "{high:?}");
}

#[test]
fn a_tree_cut_short_says_so() {
    let many: Vec<String> = (0..5_100).map(|n| n.to_string()).collect();
    let mut harness = tree_of(&format!("[{}]", many.join(",")));
    let last = harness.state().view().tree.last().unwrap().path.clone();
    harness.state_mut().explorer.select(&last);
    harness.state_mut().explorer.tree.reveal = true;
    harness.run();
    scroll(&mut harness, -200.0);

    let words = i18n::translate(Language::En, i18n::keys::json::TREE_TRUNCATED, &[]);
    assert!(testing::painted(&harness).contains(&words));
}

// The search

#[test]
fn a_search_waits_for_a_pause_then_counts_its_matches() {
    let mut harness = graph_of(ORDER);
    assert!(!present(&harness, "json-match-next"));
    searches(&mut harness, "name");

    assert_eq!(harness.state().view().match_count, 2);
    assert_eq!(said(&harness, "json-match-count"), "2");
}

#[test]
fn the_matches_are_walked_by_the_buttons_and_by_enter() {
    let mut harness = graph_of(ORDER);
    searches(&mut harness, "name");
    let (first, second) = ("$.lines[0].name", "$.lines[1].name");
    let goes = |harness: &Harness<'_, Screen>| harness.state().selected().unwrap_or_default();

    click(&mut harness, "json-match-next");
    assert_eq!(
        (
            goes(&harness).as_str(),
            said(&harness, "json-match-count").as_str()
        ),
        (first, "1 / 2")
    );
    click(&mut harness, "json-match-next");
    assert_eq!(goes(&harness), second);
    click(&mut harness, "json-match-next");
    assert_eq!(goes(&harness), first);
    click(&mut harness, "json-match-previous");
    assert_eq!(goes(&harness), second);
    click(&mut harness, "json-match-previous");
    assert_eq!(goes(&harness), first);

    harness
        .get_by(|node| node.author_id() == Some("json-search"))
        .focus();
    harness.run();
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(goes(&harness), second);
    press(&mut harness, Modifiers::SHIFT, Key::Enter);
    assert_eq!(goes(&harness), first);
    assert!(
        harness
            .get_by(|node| node.author_id() == Some("json-search"))
            .is_focused()
    );
}

#[test]
fn with_no_match_there_is_nowhere_to_go() {
    let mut harness = graph_of(ORDER);
    searches(&mut harness, "nowhere");
    click(&mut harness, "json-match-next");

    assert_eq!(harness.state().said.chosen, None);
    assert_eq!(said(&harness, "json-match-count"), "0");
}

#[test]
fn escape_empties_the_search() {
    let mut harness = graph_of(ORDER);
    searches(&mut harness, "name");
    press(&mut harness, Modifiers::NONE, Key::Escape);
    for _ in 0..6 {
        harness.step();
    }

    assert!(!present(&harness, "json-match-next"));
    assert_eq!(harness.state().view().match_count, 0);
}

// The selection and the document

#[test]
fn with_nothing_chosen_the_root_is_described() {
    let harness = graph_of(ORDER);

    assert_eq!(said(&harness, "json-selected-path"), "$");
    assert!(said(&harness, "json-selected-kind").contains('4'));
}

#[test]
fn each_kind_is_said() {
    let text = r#"{"o":{"a":1},"l":[1,2],"s":"x","n":1.5,"b":true,"z":null}"#;
    for (path, kind) in [
        ("$.o", "Object"),
        ("$.l", "Array"),
        ("$.s", "String"),
        ("$.n", "Number"),
        ("$.b", "Boolean"),
        ("$.z", "Null"),
    ] {
        for mode in [Mode::Graph, Mode::Tree] {
            let mut harness = screen(text, mode);
            harness.state_mut().explorer.select(path);
            harness.run();
            let words = said(&harness, "json-selected-kind").to_lowercase();
            assert!(words.contains(&kind.to_lowercase()), "{path}: {words}");
        }
    }
    let mut harness = screen("at = 1979-05-27T07:32:00Z\n", Mode::Graph);
    harness.state_mut().format = StructureFormat::Toml;
    harness.state_mut().explorer.select("$.at");
    harness.run();
    assert!(
        said(&harness, "json-selected-kind")
            .to_lowercase()
            .contains("date")
    );
}

/// A string without its quotes, anything else as it is written.
#[test]
fn the_path_and_the_value_are_copied() {
    let text = r#"{"s":"a \"b\"","l":[1, 2]}"#;
    for (path, value) in [("$.s", r#"a "b""#), ("$.l", "[1, 2]")] {
        for width in [1_100.0, 500.0] {
            let mut harness = sized(text, Mode::Tree, vec2(width, 800.0));
            harness.state_mut().explorer.select(path);
            harness.run();
            assert_eq!(
                copied(&mut harness, "json-copy-path").as_deref(),
                Some(path),
                "{width}"
            );
            assert_eq!(
                copied(&mut harness, "json-copy-value").as_deref(),
                Some(value),
                "{width}"
            );
        }
    }
}

#[test]
fn it_is_shown_in_the_code_where_there_is_one() {
    let mut harness = graph_of(ORDER);
    pick(&mut harness, "json-row", "$.id");
    click(&mut harness, "json-show-in-code");
    let span = harness.state().said.show_in_code.unwrap();
    assert_eq!(super::utf16_slice(ORDER, span), "7");

    harness.state_mut().with_code = false;
    harness.run();
    assert!(!present(&harness, "json-show-in-code"));
}

#[test]
fn an_entry_is_extracted_under_an_answer_alone() {
    let mut harness = graph_of(ORDER);
    assert!(!present(&harness, "json-extract"));
    harness.state_mut().extractable = true;
    pick(&mut harness, "json-row", "$.id");
    click(&mut harness, "json-extract");

    assert_eq!(harness.state().said.extract.as_deref(), Some("$.id"));
}

#[test]
fn narrow_the_panel_keeps_the_path_and_its_actions() {
    let harness = sized(ORDER, Mode::Graph, vec2(500.0, 800.0));

    assert!(present(&harness, "json-selected-path") && present(&harness, "json-copy-value"));
    assert!(!present(&harness, "json-selected-kind") && !present(&harness, "json-stats"));
}

#[test]
fn the_document_is_measured() {
    let harness = graph_of(ORDER);
    let stats = said(&harness, "json-stats");

    assert_eq!(stats, "Keys 6 · Depth 2 · Size 74 B");
}

#[test]
fn a_size_is_written_in_the_unit_it_reaches() {
    for (bytes, words) in [
        (0, "0 B"),
        (1_023, "1,023 B"),
        (1_024, "1 KB"),
        (1_536, "1.5 KB"),
        (1_048_576, "1 MB"),
    ] {
        assert_eq!(size_words(bytes, Language::En), words);
    }
}

#[test]
fn what_the_format_drops_is_said() {
    for (format, text, says) in [
        (StructureFormat::Json, r#"{"a":1}"#, false),
        (StructureFormat::Yaml, "a: 1", true),
        (StructureFormat::Toml, "a = 1", true),
        (StructureFormat::Xml, "<a/>", true),
    ] {
        let mut harness = graph_of(text);
        harness.state_mut().format = format;
        harness.run();
        assert_eq!(present(&harness, "json-format-note"), says, "{format:?}");
        assert!(!present(&harness, "json-notice"));
    }
    let mut harness = graph_of("a: 1\n---\nb: 2\n");
    harness.state_mut().format = StructureFormat::Yaml;
    harness.run();
    assert!(
        present(&harness, "json-notice"),
        "the second document is not read"
    );
}

#[test]
fn a_text_that_cannot_be_read_says_where_and_goes_there() {
    let mut harness = graph_of(r#"{"a":}"#);
    let words = said(&harness, "json-invalid");
    assert!(words.contains("JSON") && words.contains('6'), "{words}");
    assert!(!present(&harness, "json-search"));

    click(&mut harness, "json-error-show");
    let span = harness.state().said.show_in_code.unwrap();
    assert_eq!((span.start, span.end), (5, 5));
}

#[test]
fn every_reason_has_its_own_words() {
    use JsonErrorReason as Reason;
    let mut said: Vec<String> = [
        Reason::UnexpectedEnd,
        Reason::UnexpectedCharacter,
        Reason::InvalidNumber,
        Reason::InvalidEscape,
        Reason::ControlCharacter,
        Reason::TrailingCharacters,
        Reason::TooDeep,
        Reason::Malformed,
        Reason::TooLarge,
    ]
    .map(|each| i18n::translate(Language::En, reason(each), &[]))
    .to_vec();
    said.sort();
    said.dedup();

    assert_eq!(said.len(), 9);
}
