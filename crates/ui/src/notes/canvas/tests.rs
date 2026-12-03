use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::*;
use crate::backend::Backend;
use crate::testing;

pub(super) struct Bench {
    pub(super) backend: Backend,
    pub(super) state: AppState,
    pub(super) actions: Actions,
    pub(super) canvas: CanvasView,
    _profile: tempfile::TempDir,
}

/// The canvas alone over a real core, the view asked as the application asks it.
pub(super) fn canvas(backend: Backend, profile: tempfile::TempDir) -> Harness<'static, Bench> {
    let mut state = AppState::new(crate::services::preferences::Preferences::default(), true);
    state.language = i18n::Language::En;
    let mut harness = testing::harness()
        .with_size(vec2(1_100.0, 700.0))
        .build_ui_state(
            |ui, bench: &mut Bench| {
                crate::theme::motion::set_reduced(ui.ctx(), true);
                let now = chrono::Utc::now();
                let state = &mut bench.state;
                state.notes.update(&mut state.revision, &mut state.errors);
                state.caches.thumbnails.update(ui.ctx(), &bench.backend);
                state.notes_query.update(
                    ui.ctx(),
                    &bench.backend,
                    now,
                    (None, None),
                    state.revision,
                );
                show(ui, &bench.state, &mut bench.canvas, &mut bench.actions);
                let ctx = ui.ctx().clone();
                for action in bench.actions.drain().collect::<Vec<_>>() {
                    bench.state.apply(action, &ctx, &bench.backend);
                }
            },
            Bench {
                backend,
                state,
                actions: Actions::default(),
                canvas: CanvasView::default(),
                _profile: profile,
            },
        );
    testing::settle(&mut harness, |bench| &bench.backend);
    harness
}

fn cards(harness: &Harness<'_, Bench>) -> usize {
    harness
        .query_all_by(|node| node.author_id() == Some("note-card"))
        .count()
}

#[test]
fn the_notes_of_today_are_one_section_of_cards() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "psql prod");
    testing::note(&backend, "curl health");
    let harness = canvas(backend, profile);

    assert_eq!(cards(&harness), 2);
    let titles: Vec<_> = harness
        .query_all_by(|node| node.author_id() == Some("note-card"))
        .map(|card| card.accesskit_node().label())
        .collect();
    assert!(
        titles.contains(&Some("psql prod".to_string())),
        "{titles:?}"
    );
    let headings: Vec<_> = harness
        .query_all_by(|node| node.author_id() == Some("note-section"))
        .map(|heading| heading.accesskit_node().label().unwrap_or_default())
        .collect();
    // Exhaustive: an empty section is still a heading.
    assert_eq!(headings, ["TODAY · 2", "THIS WEEK · 0"]);
}

#[test]
fn of_thirty_thousand_notes_only_the_rows_in_view_are_drawn() {
    let (backend, profile) = testing::unlocked();
    testing::corpus(&backend, 30_000);
    let mut harness = canvas(backend, profile);
    let first = cards(&harness);

    harness
        .get_by(|node| node.author_id() == Some("canvas"))
        .scroll_down();
    testing::settle(&mut harness, |bench| &bench.backend);

    // Four columns at this width, four rows and a part in 700 px.
    assert!((4..=24).contains(&first), "{first} cards drawn");
    assert!(cards(&harness) <= 24);
    assert_eq!(
        harness.state().state.notes_query.view().unwrap().matched,
        30_000
    );
}

#[test]
fn a_library_without_notes_offers_the_card_to_create_one() {
    let (backend, profile) = testing::unlocked();

    let harness = canvas(backend, profile);

    assert_eq!(cards(&harness), 0);
    harness.get_by(|node| node.author_id() == Some("create-ghost"));
    assert!(
        harness
            .query_by(|node| node.author_id() == Some("canvas-no-results"))
            .is_none()
    );
}

#[test]
fn a_view_that_failed_offers_to_retry() {
    let (backend, profile) = testing::backend();

    let mut harness = canvas(backend, profile);
    harness.get_by(|node| node.author_id() == Some("canvas-error"));
    let before = harness.state().state.revision;
    harness
        .get_by(|node| node.author_id() == Some("canvas-retry"))
        .click();
    harness.run();

    assert_ne!(harness.state().state.revision, before);
}

#[test]
fn an_empty_folder_offers_the_card_a_note_is_created_from() {
    let (backend, profile) = testing::unlocked();
    testing::note(&backend, "loose");
    let spaces = crate::notes::bench::spaces_of_backend(&backend);
    let runbooks = crate::notes::bench::folder(&backend, &spaces[0], None, "Runbooks");
    let mut harness = crate::notes::bench::area(backend, profile);

    crate::notes::bench::click(&mut harness, "folder-option", "Runbooks");

    let present = |author_id: &str| {
        harness
            .query_by(|node| node.author_id() == Some(author_id))
            .is_some()
    };
    assert!(!present("canvas-no-results"), "nothing was searched");
    assert!(present("create-ghost"));
    crate::notes::bench::click_id(&mut harness, "create-ghost");
    let opened = harness.state().state.editor.opened();
    let draft = opened
        .and_then(|opened| opened.note())
        .expect("a draft opens");
    assert_eq!(draft.folder_id.as_deref(), Some(runbooks.id.as_str()));
}

fn headings(harness: &Harness<'_, Bench>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("note-section"))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

/// A snippet in SQL, urgent; a todo list with no level.
fn grouped(grouping: engine::notes::view::Grouping) -> Vec<String> {
    use engine::notes::kind::NoteKind;
    use engine::notes::language::Language;
    use engine::notes::model::NotePatch;

    let (backend, profile) = testing::unlocked();
    for (title, patch) in [
        (
            "sql",
            NotePatch {
                language: Some(Language::Sql),
                ..NotePatch::default()
            },
        ),
        (
            "list",
            NotePatch {
                kind: Some(NoteKind::Checklist),
                ..NotePatch::default()
            },
        ),
    ] {
        let id = testing::note(&backend, title).id.clone();
        engine::db::run_here(backend.engine(), move |engine| {
            engine::notes::update_note(engine, &id, &patch)?;
            if title == "sql" {
                let urgent = engine::notes::priority::Priority::Urgent;
                engine::notes::set_priority(engine, &[id], urgent)?;
            }
            Ok::<_, engine::error::AppError>(())
        })
        .unwrap();
    }
    let mut harness = canvas(backend, profile);
    let bench = harness.state_mut();
    let arrangement = crate::state::notes_query::Arrangement {
        grouping,
        ..bench.state.notes_query.arrangement()
    };
    bench.state.apply(
        Action::Notes(crate::notes::Action::Arrange(arrangement)),
        &egui::Context::default(),
        &bench.backend,
    );
    testing::settle(&mut harness, |bench| &bench.backend);
    headings(&harness)
}

#[test]
fn a_section_is_named_by_what_it_gathers() {
    use engine::notes::view::Grouping;

    for (grouping, named) in [
        (Grouping::Format, "SQL"),
        (Grouping::Format, "TASKS"),
        (Grouping::Priority, "URGENT"),
    ] {
        let headings = grouped(grouping);
        assert!(
            headings.iter().any(|heading| heading.contains(named)),
            "{grouping:?}: {headings:?}"
        );
    }
}

#[test]
fn a_priority_s_section_wears_its_dot() {
    let urgent = palette(&egui::Context::default()).red;
    let dotted = |grouping| {
        let (backend, profile) = testing::unlocked();
        let id = testing::note(&backend, "sql").id.clone();
        engine::db::run_here(backend.engine(), move |engine| {
            engine::notes::set_priority(engine, &[id], engine::notes::priority::Priority::Urgent)
        })
        .unwrap();
        let mut harness = canvas(backend, profile);
        let bench = harness.state_mut();
        let arrangement = crate::state::notes_query::Arrangement {
            grouping,
            ..bench.state.notes_query.arrangement()
        };
        bench.state.apply(
            Action::Notes(crate::notes::Action::Arrange(arrangement)),
            &egui::Context::default(),
            &bench.backend,
        );
        testing::settle(&mut harness, |bench| &bench.backend);
        let top = harness
            .query_all_by(|node| node.author_id() == Some("note-section"))
            .next()
            .unwrap()
            .rect();
        harness.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Circle(circle)
                if circle.fill == urgent && circle.center.y < top.bottom() && circle.center.y > top.top())
        })
    };

    assert!(dotted(engine::notes::view::Grouping::Priority));
    assert!(!dotted(engine::notes::view::Grouping::None));
}

/// What is offered is what gives the cards back.
#[test]
fn nothing_found_offers_the_way_back_from_what_filters() {
    use crate::notes::Action as Notes;

    for (facet, label) in [
        (false, keys::notes::CLEAR_SEARCH),
        (true, keys::notes::CLEAR_FILTERS),
    ] {
        let (backend, profile) = testing::unlocked();
        testing::note(&backend, "psql");
        let mut harness = canvas(backend, profile);
        let bench = harness.state_mut();
        let (ctx, backend) = (egui::Context::default(), &bench.backend);
        if facet {
            let kind =
                crate::state::notes_query::Facet::Kind(engine::notes::kind::NoteKind::Drawing);
            bench
                .state
                .apply(Action::Notes(Notes::Facet(kind)), &ctx, backend);
        } else {
            bench.state.apply(
                Action::Notes(Notes::Search("nowhere".to_owned())),
                &ctx,
                backend,
            );
        }
        for _ in 0..40 {
            harness.step();
        }
        testing::settle(&mut harness, |bench| &bench.backend);
        let button = harness.get_by(|node| node.author_id() == Some("canvas-clear-filters"));
        let said = button.accesskit_node().label().unwrap_or_default();
        assert_eq!(said, i18n::translate(i18n::Language::En, label, &[]));
        button.click();
        for _ in 0..40 {
            harness.step();
        }
        testing::settle(&mut harness, |bench| &bench.backend);
        assert_eq!(cards(&harness), 1);
    }
}
