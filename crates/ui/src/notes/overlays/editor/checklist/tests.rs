use egui::{Event, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use engine::notes::checklist::ChecklistItem;
use engine::notes::kind::NoteKind;
use engine::notes::model::NotePatch;

use super::pasted_item;
use crate::notes::bench::{Bench, area, click_id, settle};
use crate::testing;

type Harness = egui_kittest::Harness<'static, Bench>;

fn item(text: &str, done: bool) -> ChecklistItem {
    ChecklistItem {
        text: text.into(),
        done,
    }
}

/// A list holding `items`, open in the editor.
fn list(items: &[ChecklistItem]) -> (Harness, String) {
    let (backend, profile) = testing::unlocked();
    let id = testing::note(&backend, "groceries").id.clone();
    let patch = NotePatch {
        kind: Some(NoteKind::Checklist),
        content: Some(String::new()),
        items: Some(items.to_vec()),
        ..NotePatch::default()
    };
    let at = id.clone();
    engine::db::run_here(backend.engine(), move |engine| {
        engine::notes::update_note(engine, &at, &patch)
    })
    .unwrap();
    let mut harness = area(backend, profile);
    // A list's card is mostly its ticks: it opens as Enter on the card opens it.
    harness.state_mut().state.editor.open(id.clone());
    settle(&mut harness);
    (harness, id)
}

fn stored(harness: &Harness, id: &str) -> Vec<(String, bool)> {
    let id = id.to_owned();
    engine::db::run_here(harness.state().backend.engine(), move |engine| {
        engine::notes::get_note(engine, &id)
    })
    .unwrap()
    .items
    .clone()
    .into_iter()
    .map(|item| (item.text, item.done))
    .collect()
}

fn rows(harness: &Harness) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("checklist-text"))
        .map(|node| node.value().unwrap_or_default())
        .collect()
}

fn focus_row(harness: &mut Harness, index: usize) {
    harness
        .query_all_by(|node| node.author_id() == Some("checklist-text"))
        .nth(index)
        .unwrap()
        .click();
    settle(harness);
}

fn press(harness: &mut Harness, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    settle(harness);
}

fn owned(pairs: &[(&str, bool)]) -> Vec<(String, bool)> {
    pairs
        .iter()
        .map(|(text, done)| ((*text).to_owned(), *done))
        .collect()
}

#[test]
fn a_task_added_and_typed_is_written_on_close_and_a_tick_at_once() {
    let (mut harness, id) = list(&[item("milk", false)]);

    click_id(&mut harness, "checklist-add");
    harness
        .query_all_by(|node| node.author_id() == Some("checklist-text"))
        .nth(1)
        .unwrap()
        .type_text("bread");
    settle(&mut harness);
    click_id(&mut harness, "editor-close");
    assert_eq!(
        stored(&harness, &id),
        owned(&[("milk", false), ("bread", false)])
    );

    harness.state_mut().state.editor.open(id.clone());
    settle(&mut harness);
    harness
        .query_all_by(|node| node.author_id() == Some("checklist-check"))
        .nth(1)
        .unwrap()
        .click();
    settle(&mut harness);
    assert_eq!(
        stored(&harness, &id),
        owned(&[("milk", false), ("bread", true)])
    );
    let progress = harness
        .get_by(|node| node.author_id() == Some("checklist-progress"))
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert!(progress.starts_with("1/"), "{progress}");
}

#[test]
fn enter_splits_a_task_at_the_caret_and_backspace_joins_it_back() {
    let (mut harness, id) = list(&[item("milkbread", false)]);
    focus_row(&mut harness, 0);
    press(&mut harness, Modifiers::NONE, Key::End);
    for _ in 0..5 {
        press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    }
    press(&mut harness, Modifiers::NONE, Key::Enter);

    assert_eq!(rows(&harness), ["milk", "bread"]);
    assert_eq!(
        stored(&harness, &id),
        owned(&[("milk", false), ("bread", false)])
    );

    press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert_eq!(rows(&harness), ["milkbread"]);
}

#[test]
fn backspace_in_an_empty_task_removes_it_and_the_cross_does_too() {
    // The core keeps no empty task: one is added here.
    let (mut harness, id) = list(&[item("milk", false), item("eggs", false)]);
    click_id(&mut harness, "checklist-add");
    assert_eq!(rows(&harness), ["milk", "eggs", ""]);
    press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert_eq!(rows(&harness), ["milk", "eggs"]);

    harness
        .query_all_by(|node| node.author_id() == Some("checklist-remove"))
        .nth(1)
        .unwrap()
        .click();
    settle(&mut harness);
    assert_eq!(stored(&harness, &id), owned(&[("milk", false)]));
}

#[test]
fn lines_pasted_are_tasks_their_boxes_read() {
    let (mut harness, id) = list(&[item("x", false)]);
    click_id(&mut harness, "checklist-add");
    harness.event(Event::Paste(
        "- [x] ship it\n\n- [ ] tag it\n3. announce".into(),
    ));
    settle(&mut harness);

    assert_eq!(
        stored(&harness, &id),
        owned(&[
            ("x", false),
            ("ship it", true),
            ("tag it", false),
            ("announce", false)
        ])
    );
}

#[test]
fn alt_arrows_move_a_task_and_the_grip_drags_it() {
    let (mut harness, id) = list(&[item("a", false), item("b", false), item("c", false)]);
    focus_row(&mut harness, 0);
    press(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(
        stored(&harness, &id),
        owned(&[("b", false), ("a", false), ("c", false)])
    );

    let grips: Vec<egui::Rect> = harness
        .query_all_by(|node| node.author_id() == Some("checklist-grip"))
        .map(|node| node.rect())
        .collect();
    let (from, to) = (grips[0].center(), grips[2].center());
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for step in [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0] {
        harness.hover_at(from + (to - from) * step);
        harness.run();
    }
    harness.drop_at(to);
    settle(&mut harness);

    assert_eq!(
        stored(&harness, &id),
        owned(&[("a", false), ("c", false), ("b", false)])
    );
}

#[test]
fn a_pasted_line_reads_its_marker_and_its_box() {
    assert_eq!(pasted_item("  - [X] done "), item("done", true));
    assert_eq!(pasted_item("1) first"), item("first", false));
    assert_eq!(pasted_item("* [ ] open"), item("open", false));
    assert_eq!(pasted_item("plain line"), item("plain line", false));
    assert_eq!(pasted_item("-dash"), item("dash", false));
}

#[test]
fn a_box_clicked_while_a_row_is_typed_in_is_ticked() {
    let (mut harness, id) = list(&[item("milk", false), item("eggs", false)]);
    focus_row(&mut harness, 1);
    harness
        .query_all_by(|node| node.author_id() == Some("checklist-check"))
        .next()
        .unwrap()
        .click();
    settle(&mut harness);

    assert_eq!(
        stored(&harness, &id),
        owned(&[("milk", true), ("eggs", false)])
    );
}

fn texts(harness: &Harness) -> Vec<String> {
    harness
        .get_all_by(|node| node.author_id() == Some("checklist-text"))
        .map(|node| node.value().unwrap_or_default())
        .collect()
}

/// Expanded, the list narrows to the tasks left to do or to those done; beside the cards it
/// shows them all.
#[test]
fn expanded_the_tasks_shown_narrow_to_those_open_or_done() {
    let (mut harness, _) = list(&[item("milk", true), item("bread", false)]);
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("checklist-shown-0"))
            .is_none()
    );
    harness.state_mut().state.settings.editor_fullscreen = true;
    settle(&mut harness);

    click_id(&mut harness, "checklist-shown-1");
    assert_eq!(texts(&harness), ["bread"]);
    click_id(&mut harness, "checklist-shown-2");
    assert_eq!(texts(&harness), ["milk"]);

    click_id(&mut harness, "checklist-add");
    assert_eq!(
        texts(&harness),
        ["milk", "bread", ""],
        "a task added shows them all"
    );
}

/// The list, the row and the caret it leaves, and whether there is something to write.
type Done = (Vec<(String, bool)>, Option<(usize, usize)>, bool);

fn view(items: &[(&str, bool)]) -> super::ChecklistView {
    super::ChecklistView {
        items: items.iter().map(|(text, done)| item(text, *done)).collect(),
        ..super::ChecklistView::default()
    }
}

fn after(items: &[(&str, bool)], index: usize, outcome: super::Outcome) -> Done {
    let mut view = view(items);
    let written = super::apply(&mut view, index, outcome);
    let items = view
        .items
        .into_iter()
        .map(|item| (item.text, item.done))
        .collect();
    (items, view.focus, written)
}

#[test]
fn each_thing_a_row_asks_is_done_to_the_list() {
    use super::{Outcome, RowKey};

    let two = [("un", false), ("deux", true)];
    let end = usize::MAX;
    for (index, outcome, items, focus, written) in [
        (
            1,
            Outcome::Toggled,
            vec![("un", false), ("deux", false)],
            None,
            true,
        ),
        (
            1,
            Outcome::Removed,
            vec![("un", false)],
            Some((0, end)),
            true,
        ),
        (
            0,
            Outcome::Removed,
            vec![("deux", true)],
            Some((0, end)),
            true,
        ),
        (0, Outcome::Left, two.to_vec(), None, true),
        (
            0,
            Outcome::Dropped(1),
            vec![("deux", true), ("un", false)],
            None,
            true,
        ),
        (0, Outcome::Dropped(0), two.to_vec(), None, false),
        (0, Outcome::Dropped(2), two.to_vec(), None, false),
        (0, Outcome::Key(RowKey::Move(-1)), two.to_vec(), None, false),
        (
            1,
            Outcome::Key(RowKey::Split(2)),
            vec![("un", false), ("de", true), ("ux", false)],
            Some((2, 0)),
            true,
        ),
        (
            1,
            Outcome::Key(RowKey::Split(9)),
            vec![("un", false), ("deux", true), ("", false)],
            Some((2, 0)),
            true,
        ),
        (
            1,
            Outcome::Key(RowKey::Join),
            vec![("undeux", false)],
            Some((0, 2)),
            true,
        ),
        (0, Outcome::Key(RowKey::Join), two.to_vec(), None, false),
        (
            1,
            Outcome::Key(RowKey::Remove),
            vec![("un", false)],
            Some((0, end)),
            true,
        ),
        (
            0,
            Outcome::Key(RowKey::Paste(Vec::new())),
            two.to_vec(),
            None,
            true,
        ),
    ] {
        let (list, at, wrote) = after(&two, index, outcome);
        assert_eq!(list, owned(&items));
        assert_eq!(wrote, written, "{items:?}");
        if focus.is_some() {
            assert_eq!(at, focus, "{items:?}");
        }
    }
    let (list, focus, _) = after(&[("seul", false)], 0, super::Outcome::Removed);
    assert!(list.is_empty() && focus.is_none());
}

/// What the row held goes before the first line, its tick with it; on an empty row, the lines alone.
#[test]
fn lines_pasted_follow_what_the_row_held() {
    let lines = || super::RowKey::Paste(vec!["- [x] a".to_owned(), "2. b".to_owned()]);
    let (list, focus, _) = after(
        &[("avant ", false), ("suite", false)],
        0,
        super::Outcome::Key(lines()),
    );
    assert_eq!(
        list,
        owned(&[("avant a", false), ("b", false), ("suite", false)])
    );
    assert_eq!(focus, Some((1, 1)));

    let (list, _, _) = after(&[("  ", false)], 0, super::Outcome::Key(lines()));
    assert_eq!(list, owned(&[("a", true), ("b", false)]));
}

/// The drag's keyboard twin, from the grip as from the row.
#[test]
fn the_grip_moves_its_task_with_alt_and_an_arrow() {
    let (mut harness, _) = list(&[item("un", false), item("deux", false)]);
    harness
        .query_all_by(|node| node.author_id() == Some("checklist-grip"))
        .next()
        .unwrap()
        .focus();
    settle(&mut harness);
    press(&mut harness, Modifiers::ALT, Key::ArrowDown);

    assert_eq!(rows(&harness), ["deux", "un"]);
}
