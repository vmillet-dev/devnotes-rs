use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use engine::notes::checklist::ChecklistItem;
use engine::notes::drawing::{ByPaper, DrawingPictures, Paper};
use engine::notes::kind::NoteKind;
use engine::notes::model::{NoteDraft, NotePatch};
use engine::notes::priority::Priority;

use crate::backend::Backend;
use crate::notes::canvas::tests::{Bench, canvas};
use crate::testing;

/// A note written through the core, its draft shaped by `shape` from a snippet's.
fn write(backend: &Backend, shape: impl FnOnce(&mut NoteDraft) + Send + 'static) -> String {
    let id = testing::note(backend, "seed").id.clone();
    let mut draft = testing::snippet(String::new(), String::new());
    shape(&mut draft);
    let patch = NotePatch {
        title: Some(draft.title),
        content: Some(draft.content),
        kind: Some(draft.kind),
        tags: Some(draft.tags),
        items: Some(draft.items),
        pinned: Some(draft.pinned),
        ..NotePatch::default()
    };
    let at = id.clone();
    let mut written = backend.db(move |engine| engine::notes::update_note(engine, &at, &patch));
    backend.settle();
    written.poll().unwrap().unwrap();
    id
}

fn node<'a>(harness: &'a Harness<'_, Bench>, author_id: &'a str) -> egui_kittest::Node<'a> {
    harness.get_by(move |node| node.author_id() == Some(author_id))
}

fn label(harness: &Harness<'_, Bench>, author_id: &str) -> String {
    let node = node(harness, author_id);
    let node = node.accesskit_node();
    // egui names a label by its value, every other role by its label.
    node.label().or_else(|| node.value()).unwrap_or_default()
}

#[test]
fn a_snippet_shows_its_first_lines_its_language_and_its_marks() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.title = "psql".into();
        draft.content = "SELECT {{table}};\n-- second line".into();
        draft.tags = vec!["db".into(), "prod".into(), "ops".into()];
        draft.pinned = true;
    });

    let harness = canvas(backend, profile);

    assert_eq!(label(&harness, "note-card-title"), "psql");
    assert_eq!(label(&harness, "kind-icon"), "Snippet");
    assert_eq!(label(&harness, "note-format"), "SQL");
    assert!(label(&harness, "note-card-snippet").starts_with("SELECT {{table}};"));
    assert_eq!(label(&harness, "note-card-pin"), "Pinned note");
    assert_eq!(label(&harness, "note-card-fields"), "1 field to fill");
    assert!(label(&harness, "note-card-when").starts_with("modified"));
    assert!(
        harness.query_by(|node| node.author_id() == Some("note-card-tags")).is_none(),
        "a card shows no tag"
    );
}

/// A title bar, the preview, a status line: stacked, none over another. The icon, a snippet's
/// format and the title share the first; the fields and the date the last.
#[test]
fn a_card_reads_in_three_bands_top_to_bottom() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.title = "psql".into();
        draft.content = "a {{host}}\nb\nc\nd\ne\nf".into();
    });

    let harness = canvas(backend, profile);

    let card = node(&harness, "note-card").rect();
    let rect = |author_id| node(&harness, author_id).rect();
    let (icon, title) = (rect("kind-icon"), rect("note-card-title"));
    let (preview, when) = (rect("note-card-snippet"), rect("note-card-when"));
    assert!((icon.center().y - title.center().y).abs() < 1.0, "{icon:?} {title:?}");
    let format = rect("note-format");
    assert!(icon.right() < format.left() && format.right() < title.left());
    assert!((format.center().y - title.center().y).abs() < 1.0, "{format:?}");
    assert!(title.bottom() <= preview.top() && preview.bottom() <= when.top());
    let fields = rect("note-card-fields");
    assert!((fields.center().y - when.center().y).abs() < 1.0, "{fields:?}");
    assert!(fields.right() <= when.left());
    assert!(card.contains_rect(icon) && card.contains_rect(when));
}

/// A snippet names its format; a Note has none, its icon says what it is.
#[test]
fn only_a_snippet_has_a_format() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Note;
        draft.title = "plan".into();
    });

    let harness = canvas(backend, profile);

    assert_eq!(label(&harness, "kind-icon"), "Note");
    assert!(harness.query_by(|node| node.author_id() == Some("note-format")).is_none());
}

/// Never « Untitled » on the card: the icon stands alone in its title bar.
#[test]
fn an_untitled_card_writes_no_title() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.content = "1\n2\n3".into();
    });

    let harness = canvas(backend, profile);

    assert!(harness.query_by(|node| node.author_id() == Some("note-card-title")).is_none());
    assert_eq!(label(&harness, "note-card-open"), "Untitled");
}

/// 3, 4 or 5 lines: the card is 120, 140 or 160 px, the library's choice.
#[test]
fn the_card_follows_the_librarys_preview_lines() {
    use engine::folders::board::PreviewLines;
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.title = "long".into();
        draft.content = "1\n2\n3\n4\n5\n6\n7".into();
    });
    let mut harness = canvas(backend, profile);

    for (lines, height) in
        [(PreviewLines::Three, 120.0), (PreviewLines::Four, 140.0), (PreviewLines::Five, 160.0)]
    {
        harness.state_mut().state.preview_lines = lines;
        harness.run();
        let card = node(&harness, "note-card").rect().height();
        assert!((card - height).abs() < 0.5, "{lines}: {card}");
        let shown = node(&harness, "note-card-snippet").rect().height();
        #[expect(clippy::cast_precision_loss, reason = "3 to 5 lines")]
        let room = lines.count() as f32 * 16.0;
        assert!(shown >= room, "{lines}: {shown} for {room}");
    }
}

#[test]
fn a_long_title_stays_on_its_one_line() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| draft.title = "word ".repeat(40));

    let harness = canvas(backend, profile);

    let title = node(&harness, "note-card-title");
    assert!(title.rect().height() <= 18.0, "{:?}", title.rect());
}

#[test]
fn a_note_shows_its_outline() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Note;
        draft.content = "# Deploy\n\n- build\n- [x] ship".into();
    });

    let harness = canvas(backend, profile);

    assert_eq!(label(&harness, "note-card-outline"), "Deploy\n• build\n☑ ship");
    assert_eq!(label(&harness, "kind-icon"), "Note");
}

/// A list's progress: a bar in the accent filled to the share done, the figure at its right.
#[test]
fn a_task_lists_card_shows_a_bar_filled_to_its_share_done() {
    let (backend, profile) = testing::unlocked();
    let items: Vec<ChecklistItem> = (0..6)
        .map(|at| ChecklistItem { text: format!("task {at}"), done: at < 5 })
        .collect();
    write(&backend, move |draft| {
        draft.kind = NoteKind::Checklist;
        draft.title = "almost".into();
        draft.items = items;
    });
    let harness = canvas(backend, profile);

    assert_eq!(label(&harness, "note-card-progress"), "5/6");
    assert_eq!(label(&harness, "note-card-more"), "+3 more");
    let figure = node(&harness, "note-card-progress").rect();
    let p = crate::theme::palette(&harness.ctx);
    let bars: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape)
                if (shape.rect.center().y - figure.center().y).abs() < 2.0
                    && shape.rect.right() < figure.left() =>
            {
                Some((shape.fill, shape.rect))
            }
            _ => None,
        })
        .filter(|(fill, _)| *fill == p.bg_3 || *fill == p.amber_fill)
        .map(|(_, rect)| rect)
        .collect();
    let [track, filled] = bars[..] else {
        panic!("a track and its fill: {bars:?}");
    };
    let share = filled.width() / track.width();
    assert!((share - 5.0 / 6.0).abs() < 0.02, "{share}");
}

#[test]
fn an_empty_task_list_draws_no_bar() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Checklist;
        draft.title = "nothing yet".into();
        draft.items = Vec::new();
    });
    let harness = canvas(backend, profile);

    assert!(
        harness
            .query_by(|node| node.author_id() == Some("note-card-progress"))
            .is_none()
    );
}

#[test]
fn an_item_ticked_on_its_card_is_written_and_shown_done() {
    let (backend, profile) = testing::unlocked();
    let items = ["milk", "bread", "eggs"].map(|text| ChecklistItem { text: text.into(), done: false });
    let id = write(&backend, move |draft| {
        draft.kind = NoteKind::Checklist;
        draft.title = "shopping".into();
        draft.items = items.to_vec();
    });
    let mut harness = canvas(backend, profile);
    assert_eq!(label(&harness, "note-card-progress"), "0/3");
    // Four lines: the progress strip, then the three tasks, as many as before the strip.
    let shown = harness.query_all_by(|node| node.author_id() == Some("note-card-item"));
    assert_eq!(shown.count(), 3);
    assert!(harness.query_by(|node| node.author_id() == Some("note-card-more")).is_none());

    harness
        .get_all_by(|node| node.author_id() == Some("note-card-item"))
        .next()
        .unwrap()
        .click();
    testing::settle(&mut harness, |bench| &bench.backend);

    assert_eq!(label(&harness, "note-card-progress"), "1/3");
    let note = engine::db::run_here(harness.state().backend.engine(), move |engine| {
        engine::notes::get_note(engine, &id)
    })
    .unwrap();
    assert!(note.items[0].done);
}

#[test]
fn a_sheet_shows_its_last_results() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Calc;
        draft.content = "loyer = 800 €\ncharges = 120,5 €\ntotal".into();
    });

    let harness = canvas(backend, profile);

    assert!(label(&harness, "note-card-calc").contains("total"));
    assert_eq!(label(&harness, "kind-icon"), "Calc");
}

#[test]
fn a_sheet_with_a_short_date_before_an_accent_is_listed() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Calc;
        draft.content = "RDV le 5/11/24 à 10h\n2 + 2".into();
    });

    let harness = canvas(backend, profile);

    assert!(label(&harness, "note-card-calc").contains("2 + 2"));
}

#[test]
fn a_priority_is_its_bars_in_the_top_band() {
    let (backend, profile) = testing::unlocked();
    let id = write(&backend, |draft| draft.title = "urgent fix".into());
    let mut set = backend.db(move |engine| engine::notes::set_priority(engine, &[id], Priority::Urgent));
    backend.settle();
    set.poll().unwrap().unwrap();

    let harness = canvas(backend, profile);

    assert_eq!(label(&harness, "priority-bars"), "Urgent");
    let bars = node(&harness, "priority-bars").rect();
    assert!(bars.width() > 20.0, "« Urgent » is written beside its bars: {bars:?}");
    let title = node(&harness, "note-card-title").rect();
    assert!((bars.center().y - title.center().y).abs() < 1.0);
    assert!(title.right() <= bars.left());
}

/// A card's box starts its title bar and stays there, ticked or not; once ticked it is filled
/// in the accent, as every box of the application.
#[test]
fn a_cards_box_starts_its_title_bar_and_stays_there_ticked_in_amber() {
    let (backend, profile) = testing::unlocked();
    let id = write(&backend, |draft| {
        draft.title = "pick me".into();
        draft.pinned = true;
    });
    let mut harness = canvas(backend, profile);
    let card = node(&harness, "note-card").rect();
    let tick = node(&harness, "note-card-check").rect();
    let icon = node(&harness, "kind-icon").rect();
    let pin = node(&harness, "note-card-pin").rect();
    assert!(tick.left() - card.left() < 4.0, "{tick:?} in {card:?}");
    assert!(tick.right() <= icon.left());
    assert!((tick.center().y - icon.center().y).abs() < 1.0);

    harness.state_mut().state.selection.toggle(&id);
    harness.run();

    assert_eq!(node(&harness, "note-card-check").rect(), tick);
    assert_eq!(node(&harness, "kind-icon").rect(), icon);
    assert_eq!(node(&harness, "note-card-pin").rect(), pin);
    let amber = crate::theme::palette(&harness.ctx).amber_fill;
    let filled = harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Rect(shape)
            if shape.fill == amber && tick.contains_rect(shape.rect))
    });
    assert!(filled, "the ticked box is filled in the accent");
}

/// A first Delete turns the bottom band into its two keys.
#[test]
fn an_armed_cards_bottom_band_says_both_keys() {
    let (backend, profile) = testing::unlocked();
    let id = write(&backend, |draft| draft.title = "doomed".into());
    let mut harness = canvas(backend, profile);

    harness.state_mut().state.selection.arm(&id);
    harness.run();

    assert_eq!(label(&harness, "note-card-arming"), "Del again · Esc to cancel");
    assert!(harness.query_by(|node| node.author_id() == Some("note-card-when")).is_none());
}

#[test]
fn a_drawing_shows_its_picture_once_decoded() {
    use base64::Engine as _;
    let (backend, profile) = testing::unlocked();
    let id = write(&backend, |draft| {
        draft.kind = NoteKind::Drawing;
        draft.content = String::new();
    });
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 4, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[200; 4 * 2 * 4]).unwrap();
    }
    let uri = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    let patch = NotePatch {
        pictures: Some(ByPaper {
            dark: DrawingPictures { thumbnail: uri.clone(), picture: uri.clone() },
            light: DrawingPictures { thumbnail: uri.clone(), picture: uri },
        }),
        ..NotePatch::default()
    };
    let mut written = backend.db(move |engine| engine::notes::update_note(engine, &id, &patch));
    backend.settle();
    written.poll().unwrap().unwrap();

    let harness = canvas(backend, profile);

    node(&harness, "note-card-drawing");
}

const SCENE: &str =
    r#"{"version":1,"scene":{"objects":[{"type":"Rect","left":60,"top":45,"width":100,"height":50}]}}"#;

fn count(harness: &Harness<'_, Bench>, author_id: &str) -> usize {
    harness.query_all_by(|node| node.author_id() == Some(author_id)).count()
}

/// As an import leaves them: a scene, and no picture taken of it.
#[test]
fn a_drawing_with_no_picture_yet_has_one_taken_once_its_card_is_drawn() {
    let (backend, profile) = testing::unlocked();
    let ids: Vec<String> = (0..40)
        .map(|rank| {
            write(&backend, move |draft| {
                draft.title = format!("imported {rank}");
                draft.kind = NoteKind::Drawing;
                draft.content = SCENE.to_owned();
            })
        })
        .collect();
    let before = stored(&backend, &ids[39]).updated_at;

    let harness = canvas(backend, profile);

    assert!(count(&harness, "note-card-drawing") > 5);
    assert_eq!(count(&harness, "note-card-drawing-empty"), 0);
    let backend = &harness.state().backend;
    let kept = ids.iter().filter(|id| thumbnail(backend, id, Paper::Light).is_some()).count();
    assert_eq!(
        kept,
        count(&harness, "note-card-drawing"),
        "only the cards drawn, each kept for the next time"
    );
    assert_eq!(stored(backend, &ids[39]).updated_at, before);
}

/// The picture's paper, a few pixels into its corner, as the screen shows it.
fn paper_shown(harness: &mut Harness<'_, Bench>) -> egui::Color32 {
    let corner = node(harness, "note-card-drawing").rect().min + egui::vec2(8.0, 8.0);
    let image = harness.render().expect("a software adapter draws the window");
    let scale = harness.ctx.pixels_per_point();
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a pixel on screen")]
    let [r, g, b, _] = image.get_pixel((corner.x * scale) as u32, (corner.y * scale) as u32).0;
    egui::Color32::from_rgb(r, g, b)
}

/// Taken in one theme, shown in the other: each has its own picture (TRV-01).
#[test]
fn a_drawing_s_card_shows_its_picture_on_the_paper_of_the_theme_shown() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Drawing;
        draft.content = SCENE.to_owned();
    });
    let mut harness = canvas(backend, profile);

    for (theme, paper) in [
        (egui::Theme::Light, crate::theme::tokens::LIGHT.bg_1),
        (egui::Theme::Dark, crate::theme::tokens::DARK.bg_1),
    ] {
        harness.ctx.set_theme(theme);
        testing::settle(&mut harness, |bench| &bench.backend);

        assert_eq!(paper_shown(&mut harness), paper, "{theme:?}");
    }
}

#[test]
fn a_drawing_with_nothing_on_it_says_so() {
    for scene in ["", r#"{"version":1,"scene":{"objects":[]}}"#] {
        let (backend, profile) = testing::unlocked();
        write(&backend, move |draft| {
            draft.kind = NoteKind::Drawing;
            draft.content = scene.to_owned();
        });

        let harness = canvas(backend, profile);

        assert_eq!(label(&harness, "note-card-drawing-empty"), "Empty drawing");
    }
}

fn stored(backend: &crate::backend::Backend, id: &str) -> engine::notes::model::DisplayNote {
    let id = id.to_owned();
    engine::db::run_here(backend.engine(), move |engine| engine::notes::get_note(engine, &id)).unwrap()
}

fn thumbnail(backend: &crate::backend::Backend, id: &str, paper: Paper) -> Option<String> {
    let id = id.to_owned();
    engine::db::run_here(backend.engine(), move |engine| engine::notes::drawing_thumbnail(engine, &id, paper))
        .unwrap()
}

/// A card's corner says when, whatever the footer is of.
#[test]
fn the_corner_says_when_the_note_was_created_once_sorted_by_it() {
    use crate::state::notes_query::{Arrangement, natural_order};
    use engine::notes::view::SortKey;

    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| draft.title = "psql".into());
    let mut harness = canvas(backend, profile);
    let said = |harness: &Harness<'_, Bench>| label(harness, "note-card-when");
    assert!(
        said(&harness).starts_with("Modified") || said(&harness).starts_with("modified"),
        "{}",
        said(&harness)
    );
    let bench = harness.state_mut();
    let arrangement =
        Arrangement { order: natural_order(SortKey::Created), ..bench.state.notes_query.arrangement() };
    bench.state.apply(
        crate::action::Action::Notes(crate::notes::Action::Arrange(arrangement)),
        &egui::Context::default(),
        &bench.backend,
    );
    testing::settle(&mut harness, |bench| &bench.backend);

    assert!(said(&harness).to_lowercase().starts_with("created"), "{}", said(&harness));
}

/// The one a search found, what is left to do, then the last done.
#[test]
fn a_list_shows_what_is_left_to_do_first_and_what_was_found_always() {
    use engine::notes::view::{SearchField, SearchHit};

    let (backend, _profile) = testing::unlocked();
    let item = |text: &str, done| ChecklistItem { text: text.to_owned(), done };
    let id = write(&backend, move |draft| {
        draft.kind = NoteKind::Checklist;
        draft.items =
            vec![item("a", true), item("b", false), item("c", true), item("d", false), item("e", true)];
    });
    let mut note =
        engine::db::run_here(backend.engine(), move |engine| engine::notes::get_note(engine, &id)).unwrap();
    for (count, seats) in
        [(1, vec![1]), (2, vec![1, 3]), (3, vec![1, 3, 4]), (4, vec![1, 2, 3, 4]), (9, vec![0, 1, 2, 3, 4])]
    {
        assert_eq!(super::body::seats(&note, count), seats, "{count}");
    }
    let hit = |field, excerpt: &str| Some(SearchHit { field, excerpt: excerpt.to_owned() });
    note.search_hit = hit(SearchField::Item, "a");
    assert_eq!(super::body::seats(&note, 2), [0, 1]);
    note.search_hit = hit(SearchField::Item, "c…");
    assert_eq!(super::body::seats(&note, 1), [2]);
    note.search_hit = hit(SearchField::Body, "a");
    assert_eq!(super::body::seats(&note, 1), [1], "found elsewhere");
}

#[test]
fn a_note_s_lines_are_drawn_with_what_they_are() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Note;
        draft.content =
            "# Titre\n\n- point\n\n1. premier\n\n- [x] fait\n- [ ] reste\n\n```\ncode\n```".into();
    });
    let mut harness = canvas(backend, profile);
    let bench = harness.state_mut();
    bench.state.preview_lines = engine::folders::board::PreviewLines::Five;
    testing::settle(&mut harness, |bench| &bench.backend);
    let outline = label(&harness, "note-card-outline");

    for words in ["Titre", "• point", "1. premier", "☑ fait", "☐ reste"] {
        assert!(outline.contains(words), "{words}: {outline}");
    }
}

#[test]
fn each_line_of_a_sheet_has_its_result() {
    let (backend, profile) = testing::unlocked();
    write(&backend, |draft| {
        draft.kind = NoteKind::Calc;
        draft.content = "a = 10 / 4
b = 4
total"
            .into();
    });
    let harness = canvas(backend, profile);
    let painted = testing::painted(&harness);

    for words in ["a = 10 / 4", "2.5", "4", "total", "6.5"] {
        assert!(painted.contains(&words.to_owned()), "{words}: {painted:?}");
    }
}
