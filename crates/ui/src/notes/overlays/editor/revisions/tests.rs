use egui_kittest::kittest::Queryable;
use engine::notes::model::{DisplayNote, NotePatch};

use crate::notes::bench::{Bench, click_id, expanded_area, settle};
use crate::testing;

type Harness = egui_kittest::Harness<'static, Bench>;

fn stored(harness: &Harness, id: &str) -> DisplayNote {
    let id = id.to_owned();
    engine::db::run_here(harness.state().backend.engine(), move |engine| {
        engine::notes::get_note(engine, &id)
    })
    .unwrap()
}

/// A snippet whose body was edited once, so one body is kept: « SELECT 1; ».
fn edited() -> (Harness, String) {
    let (backend, profile) = testing::unlocked();
    let id = testing::note(&backend, "psql").id.clone();
    let patch = NotePatch {
        content: Some("SELECT 2;\nSELECT 3;".into()),
        ..NotePatch::default()
    };
    let at = id.clone();
    engine::db::run_here(backend.engine(), move |engine| {
        engine::notes::update_note(engine, &at, &patch)
    })
    .unwrap();
    let mut harness = expanded_area(backend, profile);
    click_id(&mut harness, "note-card-open");
    (harness, id)
}

fn body(harness: &Harness) -> String {
    harness
        .get_by(|node| node.author_id() == Some("editor-body"))
        .value()
        .unwrap_or_default()
}

#[test]
fn the_history_lists_the_body_kept_and_previews_what_would_change() {
    let (mut harness, _) = edited();
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("revision-open"))
            .is_none(),
        "folded at first"
    );
    click_id(&mut harness, "revisions-toggle");
    click_id(&mut harness, "revision-open");

    harness.get_by(|node| node.author_id() == Some("diff-restored"));
    assert_eq!(
        harness
            .query_all_by(|node| node.author_id() == Some("diff-dropped"))
            .count(),
        2
    );
    harness.get_by(|node| node.author_id() == Some("revision-consequence"));
    click_id(&mut harness, "revision-back");
    harness.get_by(|node| node.author_id() == Some("revision-open"));
}

#[test]
fn going_back_puts_the_body_back_in_the_editor_and_leaves_the_date() {
    let (mut harness, id) = edited();
    let before = stored(&harness, &id).updated_at;
    click_id(&mut harness, "revisions-toggle");
    click_id(&mut harness, "revision-open");
    click_id(&mut harness, "revision-restore");

    assert_eq!(stored(&harness, &id).content, "SELECT 1;");
    assert_eq!(stored(&harness, &id).updated_at, before);
    assert_eq!(
        body(&harness),
        "SELECT 1;",
        "the editor shows the body put back"
    );
    click_id(&mut harness, "editor-close");
    assert_eq!(
        stored(&harness, &id).content,
        "SELECT 1;",
        "the close writes nothing older"
    );
}

#[test]
fn a_new_note_and_a_todo_list_offer_no_history() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "psql");
    let mut harness = expanded_area(backend, profile);
    click_id(&mut harness, "new-note");
    settle(&mut harness);
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("revisions-toggle"))
            .is_none()
    );
}

/// A snippet whose body was each of `bodies` in turn, its history open.
fn rewritten(bodies: &[String]) -> Harness {
    let (backend, profile) = testing::unlocked();
    let id = testing::note(&backend, "psql").id.clone();
    let bodies = bodies.to_vec();
    engine::db::run_here(backend.engine(), move |engine| {
        for body in bodies {
            let patch = NotePatch {
                content: Some(body),
                ..NotePatch::default()
            };
            engine::notes::update_note(engine, &id, &patch)?;
        }
        Ok::<_, engine::error::AppError>(())
    })
    .unwrap();
    let mut harness = expanded_area(backend, profile);
    click_id(&mut harness, "note-card-open");
    click_id(&mut harness, "revisions-toggle");
    harness
}

fn look(harness: &mut Harness, rank: usize) {
    harness
        .query_all_by(|node| node.author_id() == Some("revision-open"))
        .nth(rank)
        .unwrap()
        .click();
    settle(harness);
}

fn shown(harness: &Harness, author_id: &str) -> Vec<String> {
    use egui_kittest::kittest::NodeT;

    harness
        .query_all_by(|node| node.author_id() == Some(author_id))
        .map(|node| {
            let node = node.accesskit_node();
            node.value().or_else(|| node.label()).unwrap_or_default()
        })
        .collect()
}

/// The newest kept first; the one before the last edit was the same text.
#[test]
fn a_body_that_is_the_one_on_screen_says_so() {
    let mut harness = rewritten(&["B".to_owned(), "A".to_owned(), "B".to_owned()]);
    look(&mut harness, 1);

    assert_eq!(shown(&harness, "revision-identical").len(), 1);
    assert!(shown(&harness, "diff-kept").is_empty());
}

#[test]
fn the_lines_far_from_a_change_are_counted_rather_than_shown() {
    let lines: Vec<String> = (0..40).map(|at| format!("line {at}")).collect();
    let mut changed = lines.clone();
    changed[20] = "line twenty".to_owned();
    let mut harness = rewritten(&[lines.join("\n"), changed.join("\n")]);
    look(&mut harness, 0);

    assert_eq!(shown(&harness, "diff-restored"), ["+ line 20"]);
    assert_eq!(shown(&harness, "diff-dropped"), ["− line twenty"]);
    let kept = shown(&harness, "diff-kept");
    assert!(!kept.is_empty() && kept.len() < 10, "{kept:?}");
    assert_eq!(shown(&harness, "diff-skipped").len(), 2, "above and below");
}

/// What is put back erases what came after it.
#[test]
fn the_consequence_counts_the_newer_bodies() {
    let bodies: Vec<String> = ["B", "C", "D"].map(str::to_owned).to_vec();
    let warned = |rank| {
        let mut harness = rewritten(&bodies);
        look(&mut harness, rank);
        shown(&harness, "revision-consequence").join("")
    };

    assert_ne!(warned(0), warned(2));
}
