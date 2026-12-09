//! The bench runs with reduced motion: its spinner then rests, and every test settles.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::*;
use crate::theme::icons::Icon;

/// Every widget of the kit once, in a state a test can change.
#[derive(Default)]
struct Bench {
    clicks: u32,
    armed: bool,
    checked: bool,
    density: u8,
    typed: String,
    searched: String,
}

fn bench() -> Harness<'static, Bench> {
    crate::testing::harness().build_ui_state(
        |ui, bench: &mut Bench| {
            crate::theme::motion::set_reduced(ui.ctx(), true);
            if Button::new("Enregistrer", "save").kind(Kind::Filled).show(ui).clicked() {
                bench.clicks += 1;
            }
            Button::new("Supprimer", "delete")
                .kind(Kind::Destructive)
                .armed(bench.armed)
                .show(ui);
            Button::new("Plus tard", "later").enabled(false).show(ui);
            IconButton::new(Icon::Trash, "Corbeille", "trash").keys("Suppr").show(ui);
            SplitButton::new(("Exporter", "export"), ("Autres formats", "export-more"), SplitKind::Neutral)
                .show(ui);
            SquareButton::new(Icon::Sidebar, "Masquer le rail", "rail-toggle")
                .pressed(true)
                .show(ui);
            Chip::new("psql", "tag-chip", true).show(ui);
            Checkbox::new(&mut bench.checked, "Fait", "item-done").show(ui);
            Segmented::new(&[(0, "Confortable"), (1, "Compacte")], "density").show(ui, &mut bench.density);
            TextField::new(&mut bench.typed, "Nom", "name-field")
                .hint("Nom de la bibliothèque")
                .show(ui);
            SearchField::new(&mut bench.searched, "Rechercher", "search")
                .key("Ctrl K")
                .show(ui);
            hue_badge(ui, "sql", crate::theme::palette(ui.ctx()).blue);
            priority_dot(ui, engine::notes::priority::Priority::High);
            Kbd("Ctrl").show(ui);
            spinner(ui, 16.0, "Chargement");
        },
        Bench::default(),
    )
}

#[test]
fn every_control_is_named_and_addressed() {
    let mut harness = bench();
    harness.run();

    for (author_id, role, name) in [
        ("save", Role::Button, "Enregistrer"),
        ("delete", Role::Button, "Supprimer"),
        ("trash", Role::Button, "Corbeille"),
        ("export", Role::Button, "Exporter"),
        ("export-more", Role::Button, "Autres formats"),
        ("rail-toggle", Role::Button, "Masquer le rail"),
        ("tag-chip", Role::CheckBox, "psql"),
        ("item-done", Role::CheckBox, "Fait"),
        ("density-0", Role::RadioButton, "Confortable"),
        ("name-field", Role::TextInput, "Nom"),
        ("search", Role::TextInput, "Rechercher"),
    ] {
        let node = harness.get_by(|node| node.author_id() == Some(author_id));
        assert_eq!(node.accesskit_node().role(), role, "{author_id}");
        assert_eq!(node.accesskit_node().label().as_deref(), Some(name), "{author_id}");
    }
}

#[test]
fn no_interactive_control_is_under_24_pixels() {
    let mut harness = bench();
    harness.run();

    for role in [Role::Button, Role::CheckBox, Role::RadioButton] {
        for node in harness.query_all_by_role(role) {
            let size = node.rect().size();
            assert!(
                size.x >= MIN_TARGET && size.y >= MIN_TARGET,
                "{:?} is {size:?}",
                node.accesskit_node().label()
            );
        }
    }
}

#[test]
fn a_click_acts_and_a_disabled_button_does_not() {
    let mut harness = bench();
    harness.run();

    harness.get_by(|node| node.author_id() == Some("save")).click();
    harness.get_by(|node| node.author_id() == Some("later")).click();
    harness.run();

    assert_eq!(harness.state().clicks, 1);
    let later = harness.get_by(|node| node.author_id() == Some("later"));
    assert!(later.accesskit_node().is_disabled());
}

#[test]
fn a_checkbox_and_a_segment_change_their_value() {
    let mut harness = bench();
    harness.run();

    harness.get_by(|node| node.author_id() == Some("item-done")).click();
    harness.get_by(|node| node.author_id() == Some("density-1")).click();
    harness.run();

    assert!(harness.state().checked);
    assert_eq!(harness.state().density, 1);
    let on = harness.get_by(|node| node.author_id() == Some("density-1"));
    assert_eq!(on.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
}

#[test]
fn a_field_takes_what_is_typed() {
    let mut harness = bench();
    harness.run();

    harness.get_by(|node| node.author_id() == Some("name-field")).click();
    harness.run();
    harness
        .get_by(|node| node.author_id() == Some("name-field"))
        .type_text("Travail");
    harness.run();

    assert_eq!(harness.state().typed, "Travail");
}

/// Not an assertion: the bench drawn in both themes, for a look by eye
/// (`DEVNOTES_LOOK=<directory> cargo test -p ui widgets::tests::look`).
#[test]
fn look() {
    let Some(directory) = std::env::var_os("DEVNOTES_LOOK") else {
        return;
    };
    for (name, theme) in
        [("dark", crate::theme::Appearance::Dark), ("light", crate::theme::Appearance::Light)]
    {
        let mut harness = bench();
        crate::theme::apply(&harness.ctx, theme, crate::theme::Density::Comfortable);
        harness.set_size(egui::vec2(420.0, 620.0));
        harness.run();
        let image = harness.render().unwrap();
        image
            .save(std::path::Path::new(&directory).join(format!("widgets-{name}.png")))
            .unwrap();
    }
}

/// What a tooltip says, wherever the window draws it.
fn says(harness: &Harness<'_, Bench>, words: &str) -> bool {
    harness
        .query_all_by(|_| true)
        .filter_map(|node| node.accesskit_node().label().or(node.accesskit_node().value()))
        .any(|said| said == words)
}

#[test]
fn an_icon_alone_says_its_name_and_its_keys_on_hover() {
    let mut harness = bench();
    harness.ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
    harness.run();
    assert!(!says(&harness, "Corbeille · Suppr"));

    harness.get_by(|node| node.author_id() == Some("trash")).hover();
    for _ in 0..10 {
        harness.step();
    }
    assert!(says(&harness, "Corbeille · Suppr"));

    harness.get_by(|node| node.author_id() == Some("rail-toggle")).hover();
    for _ in 0..10 {
        harness.step();
    }
    assert!(says(&harness, "Masquer le rail"));
}

// One control at a time

/// What `draw` paints, as circles and filled rectangles.
fn colours(draw: impl Fn(&mut egui::Ui) + 'static) -> Vec<Color32> {
    let mut harness = crate::testing::harness().build_ui(move |ui| draw(ui));
    harness.run();
    let shapes = &harness.output().shapes;
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(circle) => Some(circle.fill),
            egui::Shape::Rect(rect) => Some(rect.fill),
            _ => None,
        })
        .collect()
}

#[test]
fn each_priority_has_its_dot_s_colour() {
    use engine::notes::priority::Priority;
    let p = crate::theme::palette(&egui::Context::default());
    for (priority, colour) in [
        (Priority::None, p.line_no),
        (Priority::Low, p.text_2),
        (Priority::Medium, p.blue),
        (Priority::High, p.amber_text),
        (Priority::Urgent, p.red),
    ] {
        let drawn = colours(move |ui| {
            priority_dot(ui, priority);
        });
        assert!(drawn.contains(&colour), "{priority:?}");
    }
}

#[test]
fn a_segment_keyed_wears_its_value_and_one_unkeyed_its_place() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Side {
        Left,
        Right,
    }
    let mut harness = crate::testing::harness().build_ui_state(
        |ui, chosen: &mut Side| {
            Segmented::new(&[(Side::Left, "Gauche"), (Side::Right, "Droite")], "keyed")
                .keyed(variant)
                .show(ui, chosen);
            Segmented::new(&[(0, "Un"), (1, "Deux")], "placed").show(ui, &mut 0);
        },
        Side::Left,
    );
    harness.run();
    let ids: Vec<String> = harness
        .query_all_by(|node| {
            node.author_id()
                .is_some_and(|id| id.starts_with("keyed-") || id.starts_with("placed-"))
        })
        .filter_map(|node| node.accesskit_node().author_id().map(str::to_owned))
        .collect();
    assert_eq!(ids, ["keyed-left", "keyed-right", "placed-0", "placed-1"]);
    harness.get_by(|node| node.author_id() == Some("keyed-right")).click();
    harness.run();
    assert_eq!(*harness.state(), Side::Right);
}

#[test]
fn a_segment_taken_elsewhere_cannot_be_chosen() {
    let mut harness = crate::testing::harness().build_ui_state(
        |ui, chosen: &mut u8| {
            Segmented::new(&[(0, "A"), (1, "B"), (2, "C")], "side")
                .taken(1)
                .show(ui, chosen);
        },
        0,
    );
    harness.run();
    harness.get_by_label("B").click();
    harness.run();
    assert_eq!(*harness.state(), 0);
    harness.get_by_label("C").click();
    harness.run();
    assert_eq!(*harness.state(), 2);
}

#[test]
fn a_question_asked_in_place_answers_what_was_pressed() {
    let mut harness = crate::testing::harness().build_ui_state(
        |ui, (asked, pressed): &mut (bool, Option<InPlace>)| {
            let question = asked.then_some("Supprimer 3 notes ?");
            let words = ("Supprimer", "Annuler");
            if let Some(now) = ask_in_place(ui, words, question, true, "delete") {
                *pressed = Some(now);
                *asked = now == InPlace::Ask;
            }
        },
        (false, None),
    );
    harness.run();
    for (control, pressed) in [
        ("delete", InPlace::Ask),
        ("delete-cancel", InPlace::Cancel),
        ("delete", InPlace::Ask),
        ("delete-confirm", InPlace::Confirm),
    ] {
        harness.get_by(|node| node.author_id() == Some(control)).click();
        harness.run();
        assert_eq!(harness.state().1, Some(pressed), "{control}");
    }
}

/// In the middle of its room, or near the top of one that has no end.
#[test]
fn an_empty_place_says_so_and_offers_its_actions() {
    for (height, within) in [(400.0, 150.0..250.0), (f32::INFINITY, 20.0..120.0)] {
        let mut harness = crate::testing::harness().with_size(egui::vec2(600.0, 500.0)).build_ui_state(
            move |ui, clicked: &mut Option<usize>| {
                let room = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, height));
                let actions = [
                    EmptyAction { label: "Créer", author_id: "create", primary: true },
                    EmptyAction { label: "Importer", author_id: "import", primary: false },
                ];
                if let Some(rank) = empty_state(ui, room, ("Rien ici", "empty"), &actions) {
                    *clicked = Some(rank);
                }
            },
            None,
        );
        harness.run();
        let top = harness.get_by(|node| node.author_id() == Some("empty")).rect().top();
        assert!(within.contains(&top), "{height}: {top}");

        harness.get_by(|node| node.author_id() == Some("import")).click();
        harness.run();
        assert_eq!(*harness.state(), Some(1));
    }
}

/// The header reads what does not narrow off the width drawn: a search wider than asked would
/// hand it back the room it took, and the key would come and go at every frame.
#[test]
fn a_search_field_is_as_wide_as_asked_its_key_shown_or_not() {
    let mut harness = crate::testing::harness().build_ui_state(
        |ui, (searched, asked, drawn): &mut (String, f32, f32)| {
            ui.vertical(|ui| {
                SearchField::new(searched, "Rechercher", "search")
                    .key("Ctrl+K")
                    .width(*asked)
                    .show(ui);
                *drawn = ui.min_rect().width();
            });
        },
        (String::new(), 200.0, 0.0),
    );
    for asked in 200..=360 {
        harness.state_mut().1 = f32::from(u16::try_from(asked).unwrap());
        harness.run();
        let (_, asked, drawn) = *harness.state();
        assert!((drawn - asked).abs() < 0.01, "asked {asked} px, drawn {drawn} px");
    }
}
