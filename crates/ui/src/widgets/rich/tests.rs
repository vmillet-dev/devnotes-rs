use egui_kittest::kittest::{NodeT, Queryable};

use richtext::picture::DRAWING_SOURCE;
use text::highlight::Token;

use super::*;

fn shown(markdown: &str) -> egui_kittest::Harness<'static, Option<String>> {
    let document = richtext::read(markdown);
    let mut harness = crate::testing::harness().with_size(vec2(700.0, 900.0)).build_ui_state(
        move |ui, link: &mut Option<String>| {
            if let Some(href) = RichView::new(&document).show(ui).link {
                *link = Some(href);
            }
        },
        None,
    );
    harness.run();
    harness
}

fn says<T>(harness: &egui_kittest::Harness<'_, T>, words: &str) -> bool {
    harness
        .query_all_by(|node| node.label().or_else(|| node.value()).is_some_and(|said| said.contains(words)))
        .next()
        .is_some()
}

/// An accent is one character and two bytes: taken for bytes, the ranges after one slid.
#[test]
fn colours_stay_on_their_words_after_an_accent() {
    let p = &crate::theme::tokens::DARK;
    let tokens = vec![(0..4, Token::String), (5..7, Token::Literal)];
    let mut job = LayoutJob::default();

    append_coloured(&mut job, p, "\"éa\" 12;", Some(&tokens), &FontId::monospace(font::META));

    let drawn: Vec<_> = job
        .sections
        .iter()
        .map(|section| {
            (&job.text[section.byte_range.start.0..section.byte_range.end.0], section.format.color)
        })
        .filter(|(words, _)| !words.is_empty())
        .collect();
    assert_eq!(drawn, [("\"éa\"", p.green), (" ", p.text_0), ("12", p.amber_text), (";", p.text_0)]);
}

#[test]
fn every_sample_note_reads_in_both_languages() {
    let fr = i18n::translate(i18n::Language::Fr, i18n::keys::notes::samples::release::CONTENT, &[]);
    let en = i18n::translate(i18n::Language::En, i18n::keys::notes::samples::release::CONTENT, &[]);
    for content in [fr, en] {
        let document = richtext::read(&content);
        let mut harness = crate::testing::harness().with_size(vec2(700.0, 900.0)).build_ui(move |ui| {
            RichView::new(&document).show(ui);
        });
        harness.run();
        let code = harness.get_by(|node| node.role() == egui::accesskit::Role::Code);
        assert!(code.accesskit_node().label().unwrap_or_default().starts_with("kubectl rollout"));
    }
}

#[test]
fn headings_lists_tasks_quotes_and_tables_are_read() {
    let harness = shown(
        "# Titre\n\n- un\n  - deux\n\n1. premier\n\n- [x] fait\n\n> cité\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n---",
    );
    for words in ["Titre", "un", "deux", "premier", "fait", "cité"] {
        assert!(says(&harness, words), "{words} is read");
    }
}

#[test]
fn a_web_link_is_answered_and_another_scheme_is_not() {
    let mut harness = shown("[le site](https://exemple.fr)");
    harness.get_by_label("le site").click();
    harness.run();
    assert_eq!(harness.state().as_deref(), Some("https://exemple.fr"));

    let mut harness = shown("[un fichier](file:///etc/passwd)");
    harness.get_by_label("un fichier").click();
    harness.run();
    assert!(harness.state().is_none(), "never a file");
}

#[test]
fn a_link_in_a_table_is_read_and_answered() {
    let mut harness = shown("| a | b |\n| --- | --- |\n| un | [le site](https://exemple.fr) |");
    assert!(says(&harness, "un"));
    let at = harness.get_by_label("le site").rect().left_top() + vec2(16.0, 14.0);
    harness.hover_at(at);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run();
    assert_eq!(harness.state().as_deref(), Some("https://exemple.fr"));
}

/// Edited, the click is the caret's: the link wants Ctrl, in a table as elsewhere.
#[test]
fn edited_a_link_is_followed_with_ctrl_alone() {
    for markdown in ["[site](https://exemple.fr)", "| [site](https://exemple.fr) |\n| --- |\n| b |"] {
        for (modifiers, link) in
            [(egui::Modifiers::NONE, None), (egui::Modifiers::COMMAND, Some("https://exemple.fr"))]
        {
            let document = richtext::read(markdown);
            let selection = Selection::default();
            let mut harness = crate::testing::harness().with_size(vec2(700.0, 300.0)).build_ui_state(
                move |ui, painted: &mut Painted| {
                    let now = RichView::new(&document).editing(&selection).show(ui);
                    painted.link = now.link.or(painted.link.take());
                    painted.leaves = now.leaves;
                },
                Painted::default(),
            );
            harness.run();
            let at = harness.state().leaves[0].origin + vec2(12.0, 10.0);
            harness.event(egui::Event::ModifiersChanged(modifiers));
            harness.event(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                });
            }
            harness.run();
            assert_eq!(harness.state().link.as_deref(), link, "{markdown}");
        }
    }
}

// What a run is written with

fn ink() -> &'static Palette {
    palette(&egui::Context::default())
}

fn run(markdown: &str) -> TextFormat {
    let document = richtext::read(markdown);
    let Block::Paragraph(content) = &document.blocks[0] else {
        panic!("a paragraph");
    };
    let (job, _) = job(ink(), content, Style::body(ink(), 14.0), 500.0);
    job.sections[0].format.clone()
}

fn weight(format: &TextFormat) -> f32 {
    let set = format
        .coords
        .as_ref()
        .iter()
        .find(|(tag, _)| *tag == egui::epaint::text::Tag::new(b"wght"));
    set.map_or(0.0, |(_, value)| *value)
}

#[test]
fn a_mark_changes_what_it_says_and_nothing_else() {
    let plain = run("mot");
    assert_eq!(plain.font_id, FontId::proportional(BODY));
    assert_eq!((plain.color, plain.italics), (ink().text_0, false));
    assert!((weight(&plain) - 400.0).abs() < 0.5);

    assert!((weight(&run("**mot**")) - 650.0).abs() < 0.5);
    assert!(run("*mot*").italics);

    let struck = run("~~mot~~");
    assert_eq!((struck.color, struck.strikethrough.width), (ink().text_2, 1.0));
    let code = run("`mot`");
    assert_eq!((code.font_id, code.background), (FontId::monospace(BODY * 0.88), ink().bg_3));
    let link = run("[mot](https://a.fr)");
    assert_eq!((link.color, link.underline.width), (ink().amber_text, 1.0));
    assert!(plain.strikethrough.width == 0.0 && plain.underline.width == 0.0);
}

#[test]
fn a_link_covers_its_own_characters() {
    let document = richtext::read("été [le site](https://a.fr) et [x](https://b.fr)");
    let Block::Paragraph(content) = &document.blocks[0] else {
        panic!("a paragraph");
    };
    let (_, links) = job(ink(), content, Style::body(ink(), 14.0), 500.0);

    assert_eq!(links, [(4..11, "https://a.fr".to_owned()), (15..16, "https://b.fr".to_owned())]);
}

#[test]
fn an_empty_paragraph_keeps_the_height_of_a_line() {
    let (job, links) = job(ink(), &[], Style::body(ink(), 14.0), 500.0);

    assert!(links.is_empty());
    assert_eq!(job.sections.len(), 1);
    assert_eq!(job.sections[0].format.line_height, Some(14.0 * LINE_HEIGHT));
}

#[test]
fn three_levels_of_heading_are_larger_than_the_text() {
    let sizes = [1, 2, 3, 4, 6].map(|level| heading_size(level, 14.0));

    assert_eq!(sizes.map(|size| size.to_string()), ["22", "18", "15", "14", "14"]);
}

#[test]
fn a_heading_larger_than_the_text_stands_further_from_what_is_above() {
    let heading = |level| Block::Heading { level, content: Vec::new() };
    assert!((gap_before(&heading(1), 14.0) - 1.1 * 22.0).abs() < 0.01);
    for block in [heading(4), Block::Rule] {
        assert!((gap_before(&block, 14.0) - GAP * 14.0).abs() < 0.01);
    }
}

#[test]
fn a_fence_names_its_language_by_its_tag_or_by_a_shell_s_name() {
    let shell = syntax_of("sh");
    assert!(shell.is_some());
    for (fence, syntax) in [
        ("bash", shell),
        ("shell", shell),
        ("ZSH", shell),
        ("RS", syntax_of("rs")),
        ("nowhere", None),
        ("", None),
    ] {
        assert_eq!(syntax_of(fence), syntax, "{fence}");
    }
    assert_ne!(syntax_of("rs"), None);
}

#[test]
fn a_web_address_is_one_whatever_its_case() {
    for (href, web) in [
        ("https://a.fr", true),
        ("HTTP://A.FR", true),
        ("file:///etc/passwd", false),
        ("javascript:alert(1)", false),
        ("mailto:a@b.fr", false),
        ("a.fr/http://b.fr", false),
    ] {
        assert_eq!(is_web(href), web, "{href}");
    }
}

// Read

fn painted(markdown: &str) -> Vec<String> {
    crate::testing::painted(&shown(markdown))
}

#[test]
fn an_ordered_list_counts_from_its_start() {
    let words = painted("3. trois\n4. quatre");

    assert!(words.contains(&"3.".to_owned()) && words.contains(&"4.".to_owned()), "{words:?}");
}

#[test]
fn a_task_is_named_by_its_text_or_by_its_place() {
    let harness = shown("- [x] fait\n- [ ] ");
    let tasks: Vec<(String, bool)> = harness
        .query_all_by(|node| node.author_id() == Some("rich-task"))
        .map(|node| {
            let node = node.accesskit_node();
            let checked = node.toggled() == Some(egui::accesskit::Toggled::True);
            (node.label().unwrap_or_default(), checked)
        })
        .collect();

    assert_eq!(tasks, [("fait".to_owned(), true), ("2".to_owned(), false)]);
}

#[test]
fn a_block_of_code_names_its_language_in_its_corner() {
    assert!(painted("```rust\nlet a = 1;\n```").contains(&"rust".to_owned()));
    let bare = painted("```\nlet a = 1;\n```");
    assert_eq!(bare, ["let a = 1;"]);
}

#[test]
fn another_image_than_a_drawing_is_written_as_it_was() {
    assert!(painted("![alt](https://a.fr/b.png)").contains(&"![alt](https://a.fr/b.png)".to_owned()));
    let drawing = painted(&format!("![Le plan]({DRAWING_SOURCE}abc)"));
    assert!(drawing.contains(&"Le plan".to_owned()), "{drawing:?}");
}

// Edited

/// What the frames of an editor answered, over `markdown`.
fn edited(markdown: &str) -> egui_kittest::Harness<'static, Painted> {
    let document = richtext::read(markdown);
    let selection = Selection::default();
    let mut harness = crate::testing::harness().with_size(vec2(700.0, 900.0)).build_ui_state(
        move |ui, painted: &mut Painted| {
            let now = RichView::new(&document).editing(&selection).show(ui);
            painted.ticked = now.ticked.or(painted.ticked.take());
            painted.picked = now.picked.or(painted.picked.take());
            painted.leaves = now.leaves;
            painted.images = now.images;
            painted.wanted = now.wanted;
        },
        Painted::default(),
    );
    harness.run();
    harness
}

fn click_at(harness: &mut egui_kittest::Harness<'_, Painted>, at: Pos2) {
    harness.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run();
}

/// In the document's order, whatever holds them.
#[test]
fn each_leaf_is_answered_with_its_path() {
    let harness =
        edited("# t\n\n- a\n  - b\n\n> c\n>\n> - d\n\n| e | f |\n| --- | --- |\n| g | h |\n\n```\ni\n```");
    let leaves: Vec<(String, Vec<usize>)> = harness
        .state()
        .leaves
        .iter()
        .map(|leaf| (leaf.galley.text().to_owned(), leaf.path.clone()))
        .collect();
    let expected = [
        ("t", vec![0]),
        ("a", vec![1, 0, 0]),
        ("b", vec![1, 0, 1, 0, 0]),
        ("c", vec![2, 0]),
        ("d", vec![2, 1, 0, 0]),
        ("e", vec![3, 0, 0]),
        ("f", vec![3, 0, 1]),
        ("g", vec![3, 1, 0]),
        ("h", vec![3, 1, 1]),
        ("i", vec![4]),
    ];

    assert_eq!(leaves, expected.map(|(text, path)| (text.to_owned(), path)));
}

#[test]
fn a_task_s_box_clicked_says_which_one() {
    let mut harness = edited("texte\n\n- [ ] a\n- [ ] b");
    let boxes: Vec<Rect> = harness
        .query_all_by(|node| node.author_id() == Some("rich-task"))
        .map(|node| node.rect())
        .collect();
    click_at(&mut harness, boxes[1].center());

    assert_eq!(harness.state().ticked, Some((vec![1], 1)));
}

#[test]
fn read_a_task_s_box_does_not_take_the_click() {
    let mut harness = crate::testing::harness().build_ui_state(
        |ui, ticked: &mut bool| {
            let document = richtext::read("- [ ] a");
            *ticked |= RichView::new(&document).show(ui).ticked.is_some();
        },
        false,
    );
    harness.run();
    harness.get_by(|node| node.author_id() == Some("rich-task")).click();
    harness.run();

    assert!(!harness.state());
}

#[test]
fn an_image_clicked_is_picked_and_each_is_answered_where_it_is() {
    let mut harness = edited(&format!("a\n\n![x]({DRAWING_SOURCE}one)\n\n![y]({DRAWING_SOURCE}two)"));
    let paths: Vec<Vec<usize>> = harness.state().images.iter().map(|image| image.path.clone()).collect();
    assert_eq!(paths, [vec![1], vec![2]]);

    let at = harness.state().images[1].rect.center();
    click_at(&mut harness, at);
    assert_eq!(harness.state().picked, Some(vec![2]));
}

// A drawing embedded

/// The drawing `id` in a Note, by the address the application writes.
fn embedded(id: &str) -> String {
    format!("![a]({DRAWING_SOURCE}{id})")
}

/// The drawing as its `pictures` say it, in a room 400 px wide.
fn embedding(markdown: &str, size: [usize; 2]) -> egui_kittest::Harness<'static, Vec<String>> {
    let document = richtext::read(markdown);
    let mut harness = crate::testing::harness().with_size(vec2(800.0, 900.0)).build_ui_state(
        move |ui, wanted: &mut Vec<String>| {
            ui.set_width(400.0);
            let pixels = egui::ColorImage::filled(size, Color32::WHITE);
            let texture = ui.ctx().load_texture("drawing", pixels, egui::TextureOptions::LINEAR);
            let pictures = move |id: &str| match id {
                "shown" => Some(Embedded::Shown(texture.clone())),
                "waiting" => Some(Embedded::Waiting),
                "gone" => Some(Embedded::Missing),
                _ => None,
            };
            let painted = RichView::new(&document).pictures(&pictures, "Dessin introuvable").show(ui);
            *wanted = painted.wanted;
        },
        Vec::new(),
    );
    harness.step();
    harness
}

fn embeds<State>(harness: &egui_kittest::Harness<'_, State>) -> Vec<Rect> {
    harness
        .query_all_by(|node| node.author_id() == Some("rich-embed"))
        .map(|node| node.rect())
        .collect()
}

#[test]
fn a_picture_never_asked_for_is_wanted_and_one_coming_is_not() {
    for (markdown, wanted) in [
        (embedded("new"), vec!["new".to_owned()]),
        (embedded("waiting"), Vec::new()),
        (embedded("shown"), Vec::new()),
        ("![a](https://a.fr/b.png)".to_owned(), Vec::new()),
    ] {
        assert_eq!(*embedding(&markdown, [100, 50]).state(), wanted, "{markdown}");
    }
}

#[test]
fn a_drawing_gone_is_said() {
    let words = crate::testing::painted(&embedding(&embedded("gone"), [100, 50]));

    assert!(words.contains(&"Dessin introuvable".to_owned()), "{words:?}");
}

/// At its own size, never wider than the text; given a width, a part of the text's.
#[test]
fn a_drawing_is_drawn_at_its_width_and_keeps_its_shape() {
    for (markdown, natural, drawn) in [
        (embedded("shown"), [100, 50], vec2(100.0, 50.0)),
        (embedded("shown"), [800, 400], vec2(400.0, 200.0)),
        (embedded("shown?w=50"), [100, 50], vec2(200.0, 100.0)),
    ] {
        let harness = embedding(&markdown, natural);
        let rects = embeds(&harness);
        assert_eq!(rects.len(), 1, "{markdown}");
        assert!((rects[0].size() - drawn).length() < 1.0, "{markdown}: {:?}", rects[0].size());
    }
}

// Where it shows alone

/// One block of each kind, twenty times over.
fn long() -> Document {
    let section = "## Titre\n\nUn texte.\n\n- un\n  - deux\n\n> cité\n\n```rust\nfn a() {}\n```\n\n\
                   | a | b |\n| --- | --- |\n| 1 | 2 |\n\n![alt](https://exemple.fr/i.png)\n\n---\n\n";
    richtext::read(&section.repeat(20))
}

/// The leaves of `document` scrolled down 2 000 points: laid out whole, then where it shows alone.
fn both_ways(document: Document, kept: &'static [usize]) -> (Vec<Laid>, Vec<Laid>) {
    let mut heights = Heights::default();
    let selection = Selection::default();
    let mut harness = crate::testing::harness().with_size(vec2(700.0, 400.0)).build_ui_state(
        move |ui, (whole, alone): &mut (Vec<Laid>, Vec<Laid>)| {
            let room = Rect::from_min_size(pos2(0.0, -2_000.0), vec2(700.0, 9_000.0));
            let page = |salt| egui::UiBuilder::new().id_salt(salt).max_rect(room);
            let view = || RichView::new(&document).editing(&selection);
            *whole = view().show(&mut ui.new_child(page("whole"))).leaves;
            let on_screen = view().on_screen(&mut heights, 0, kept);
            *alone = on_screen.show(&mut ui.new_child(page("alone"))).leaves;
        },
        (Vec::new(), Vec::new()),
    );
    harness.run();
    std::mem::take(harness.state_mut())
}

#[test]
fn a_block_out_of_sight_takes_the_room_it_takes_drawn() {
    let (whole, alone) = both_ways(long(), &[]);

    assert!(!alone.is_empty() && alone.len() < whole.len() / 4, "{} of {}", alone.len(), whole.len());
    for leaf in &alone {
        let same = whole.iter().find(|each| each.path == leaf.path).unwrap();
        assert!(same.origin.distance(leaf.origin) < 0.5, "{:?}", leaf.path);
        assert!(leaf.origin.y < 400.0 && leaf.origin.y + leaf.galley.size().y > -100.0, "{:?}", leaf.path);
    }
}

#[test]
fn a_block_kept_is_laid_out_out_of_sight() {
    let (_, alone) = both_ways(long(), &[0]);

    assert_eq!(alone[0].path, [0]);
    assert!(alone[0].origin.y < -1_900.0);
}

// A slide

fn slide_rects(markdown: &'static str) -> Vec<Laid> {
    let document = richtext::read(markdown);
    let selection = Selection::default();
    let mut harness = crate::testing::harness().with_size(vec2(1_000.0, 900.0)).build_ui_state(
        move |ui, leaves: &mut Vec<Laid>| {
            *leaves = RichView::new(&document).slide(300.0, 2.0).editing(&selection).show(ui).leaves;
        },
        Vec::new(),
    );
    harness.run();
    std::mem::take(harness.state_mut())
}

#[test]
fn a_slide_s_text_is_no_wider_than_it_reads() {
    let leaves = slide_rects("un texte assez long pour faire plus d’une ligne sur la largeur donnée");

    assert!(leaves[0].galley.size().x <= 300.0);
    assert!(leaves[0].galley.rows.len() > 1);
}

#[test]
fn a_slide_s_title_has_its_own_scale() {
    let leaves = slide_rects("# Titre\n\n# Autre");
    let heights: Vec<f32> = leaves.iter().map(|leaf| leaf.galley.size().y).collect();

    assert!(heights[0] > 1.8 * heights[1], "{heights:?}");
}

#[test]
fn a_slide_s_code_is_centred_at_its_own_width() {
    let leaves = slide_rects("```\ncourt\n```");

    assert!(leaves[0].origin.x > 300.0, "{:?}", leaves[0].origin);
}

// The marks under the text

fn filled(found: &'static [Found], selection: &'static Selection) -> Vec<Rect> {
    let document = richtext::read("un deux\n\ntrois");
    let mut harness = crate::testing::harness().with_size(vec2(700.0, 300.0)).build_ui(move |ui| {
        RichView::new(&document).found(found).editing(selection).show(ui);
    });
    harness.run();
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) if rect.fill != Color32::TRANSPARENT && rect.rect.height() < 60.0 => {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_match_is_lit_where_it_is() {
    let none = Box::leak(Box::new(Selection::default()));
    let bare = filled(&[], none).len();
    let found: &'static [Found] = Box::leak(Box::new([(vec![0], 3..7), (vec![1], 0..5), (vec![9], 0..1)]));

    assert_eq!(filled(found, none).len() - bare, 2);
}

/// Over both ends' leaves, and the line end of the first.
#[test]
fn a_selection_across_two_paragraphs_is_lit_in_both() {
    let none = Box::leak(Box::new(Selection::default()));
    let bare = filled(&[], none).len();
    let position = |leaf: usize, offset| richtext::Position { path: vec![leaf], offset };
    let across = Box::leak(Box::new(Selection { anchor: position(1, 2), head: position(0, 3) }));
    let lit = filled(&[], across);

    assert_eq!(lit.len() - bare, 2);
}
