use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use engine::notes::kind::NoteKind;
use engine::notes::language::Language;

use crate::notes::bench::{Bench, click_id, expanded_area, settle};
use crate::testing;

type Harness<'a> = egui_kittest::Harness<'a, Bench>;

/// A Note holding `content`, open in the editor.
fn note(content: &str) -> (Harness<'static>, String) {
    let (backend, profile) = testing::unlocked();
    let content = content.to_owned();
    let space = testing::note(&backend, "seed").space_id.clone();
    let id = engine::db::run_here(backend.engine(), move |engine| {
        let draft = engine::notes::model::NoteDraft {
            kind: NoteKind::Note,
            language: Language::Txt,
            content,
            ..testing::snippet(space, "Standup".to_owned())
        };
        engine::notes::create_note(engine, draft)
    })
    .unwrap()
    .id
    .clone();
    let mut harness = expanded_area(backend, profile);
    harness.get_by(|node| node.author_id() == Some("search-input")).focus();
    harness.step();
    harness
        .get_by(|node| node.author_id() == Some("search-input"))
        .type_text("Standup");
    crate::notes::bench::until(&mut harness, "the Note alone", |harness| {
        crate::notes::bench::cards(harness) == 1
    });
    click_id(&mut harness, "note-card-open");
    (harness, id)
}

fn stored(harness: &Harness<'_>, id: &str) -> String {
    let id = id.to_owned();
    engine::db::run_here(harness.state().backend.engine(), move |engine| engine::notes::get_note(engine, &id))
        .unwrap()
        .content
        .clone()
}

fn surface_text(harness: &Harness<'_>) -> String {
    harness
        .get_by(|node| node.author_id() == Some("editor-rich"))
        .accesskit_node()
        .value()
        .unwrap_or_default()
}

/// A `char` an event, as a keyboard types: the input rules read each one.
fn key_by_key(harness: &mut Harness<'_>, text: &str) {
    for glyph in text.chars() {
        type_in(harness, &glyph.to_string());
    }
}

fn press(harness: &mut Harness<'_>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    settle(harness);
}

fn type_in(harness: &mut Harness<'_>, text: &str) {
    harness.get_by(|node| node.author_id() == Some("editor-rich")).type_text(text);
    settle(harness);
}

/// The caret at the end of the Note.
fn at_end(harness: &mut Harness<'_>) {
    click_id(harness, "editor-rich");
    press(harness, Modifiers::COMMAND, Key::End);
}

#[test]
fn a_note_opened_and_left_keeps_its_markdown_byte_for_byte() {
    let written = "Une note[^1].\n\n- un\n- deux";
    let (mut harness, id) = note(written);
    assert!(surface_text(&harness).contains("deux"));
    click_id(&mut harness, "editor-rich");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), written, "nothing rewritten");
}

#[test]
fn typing_enter_and_bold_are_written_as_markdown() {
    let (mut harness, id) = note("Ship it");
    at_end(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    press(&mut harness, Modifiers::COMMAND, Key::B);
    type_in(&mut harness, "now");
    press(&mut harness, Modifiers::COMMAND, Key::B);
    type_in(&mut harness, " please");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "Ship it\n\n**now** please");
}

#[test]
fn a_list_from_the_toolbar_nests_with_tab_and_a_box_is_ticked() {
    let (mut harness, id) = note("un");
    at_end(&mut harness);
    click_id(&mut harness, "rich-tasks");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::End);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    type_in(&mut harness, "deux");
    press(&mut harness, Modifiers::NONE, Key::Tab);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "- [ ] un\n  - [ ] deux");
}

#[test]
fn undo_takes_a_typed_word_back_in_one_step_and_the_caret_crosses_blocks() {
    let (mut harness, id) = note("ab\n\ncd");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    press(&mut harness, Modifiers::NONE, Key::Home);
    press(&mut harness, Modifiers::NONE, Key::Backspace);
    assert_eq!(surface_text(&harness), "abcd", "joined");
    type_in(&mut harness, "XY");
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(surface_text(&harness), "abcd");
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(surface_text(&harness), "ab\ncd");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "ab\n\ncd");
}

#[test]
fn a_heading_and_a_quote_come_from_the_toolbar() {
    let (mut harness, id) = note("Titre\n\ncité");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    click_id(&mut harness, "rich-h2");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::End);
    click_id(&mut harness, "rich-quote");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "## Titre\n\n> cité");
}

#[test]
fn a_task_s_box_is_ticked_and_written() {
    let (mut harness, id) = note("- [ ] write the notes");
    click_id(&mut harness, "rich-task");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "- [x] write the notes");
}

#[test]
fn an_empty_note_is_typed_into_from_its_first_line() {
    let (mut harness, id) = note("");
    click_id(&mut harness, "editor-rich");
    click_id(&mut harness, "rich-quote");
    type_in(&mut harness, "2 * 3 * 4");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "> 2 * 3 * 4");
}

#[test]
fn the_arrows_select_across_blocks_and_cut_then_paste_moves_the_text() {
    let (mut harness, id) = note("ab\n\ncd\n\nef");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::NONE, Key::ArrowRight);
    press(&mut harness, Modifiers::SHIFT, Key::ArrowDown);
    press(&mut harness, Modifiers::SHIFT, Key::ArrowRight);
    harness.event(egui::Event::Cut);
    settle(&mut harness);
    assert_eq!(surface_text(&harness), "a\nef");
    press(&mut harness, Modifiers::NONE, Key::ArrowDown);
    press(&mut harness, Modifiers::NONE, Key::End);
    press(&mut harness, Modifiers::SHIFT, Key::ArrowLeft);
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    press(&mut harness, Modifiers::NONE, Key::ArrowUp);
    press(&mut harness, Modifiers::NONE, Key::Delete);
    harness.event(egui::Event::Paste("b\ncd".to_owned()));
    settle(&mut harness);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "ab\n\ncdef", "joined by Delete, then pasted");
}

#[test]
fn a_link_is_written_from_its_form_and_undo_and_redo_step_through_it() {
    let (mut harness, id) = note("Voir");
    at_end(&mut harness);
    type_in(&mut harness, " ");
    click_id(&mut harness, "rich-link");
    harness.get_by(|node| node.author_id() == Some("rich-link-text")).focus();
    harness.step();
    harness
        .get_by(|node| node.author_id() == Some("rich-link-text"))
        .type_text("le site");
    harness.get_by(|node| node.author_id() == Some("rich-link-address")).focus();
    harness.step();
    harness
        .get_by(|node| node.author_id() == Some("rich-link-address"))
        .type_text("https://example.org");
    settle(&mut harness);
    click_id(&mut harness, "rich-link-apply");
    assert_eq!(surface_text(&harness), "Voir le site");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(surface_text(&harness), "Voir ");
    press(&mut harness, Modifiers::COMMAND, Key::Y);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "Voir [le site](https://example.org)");
}

#[test]
fn markdown_typed_becomes_formatting_and_the_shortcuts_format() {
    let (mut harness, id) = note("");
    click_id(&mut harness, "editor-rich");
    key_by_key(&mut harness, "## Plan");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    key_by_key(&mut harness, "- du **gras** ici");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    press(&mut harness, Modifiers::NONE, Key::Enter);
    type_in(&mut harness, "fin");
    press(&mut harness, Modifiers::COMMAND | Modifiers::ALT, Key::Num3);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "## Plan\n\n- du **gras** ici\n\n### fin");
}

#[test]
fn a_code_block_takes_its_language_and_tab_indents_in_it() {
    let (mut harness, id) = note("");
    click_id(&mut harness, "editor-rich");
    click_id(&mut harness, "rich-codeBlock");
    click_id(&mut harness, "rich-code-language");
    harness.get_by_label("PY").click();
    settle(&mut harness);
    key_by_key(&mut harness, "if a:");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    press(&mut harness, Modifiers::NONE, Key::Tab);
    key_by_key(&mut harness, "b");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "```py\nif a:\n    b\n```");
}

#[test]
fn a_table_is_inserted_walked_with_tab_and_edited_from_its_tools() {
    let (mut harness, id) = note("");
    click_id(&mut harness, "editor-rich");
    click_id(&mut harness, "rich-table");
    for word in ["a", "b", "c"] {
        type_in(&mut harness, word);
        press(&mut harness, Modifiers::NONE, Key::Tab);
    }
    type_in(&mut harness, "1");
    click_id(&mut harness, "rich-columnAfter");
    click_id(&mut harness, "rich-deleteColumn");
    click_id(&mut harness, "rich-rowAfter");
    click_id(&mut harness, "rich-deleteRow");
    click_id(&mut harness, "editor-close");
    assert_eq!(
        stored(&harness, &id),
        "| a   | b   | c   |\n| --- | --- | --- |\n| 1   |     |     |\n|     |     |     |"
    );

    let (mut harness, id) = note("| a |\n| --- |\n| 1 |\n\nfin");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    click_id(&mut harness, "rich-deleteTable");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "fin");
}

/// What a page or an editor left on the clipboard besides the text.
struct Clipboard(Option<String>);

impl platform::clipboard::Clipboard for Clipboard {
    fn text(&self) -> Option<String> {
        None
    }

    fn html(&self) -> Option<String> {
        self.0.clone()
    }
}

fn paste(harness: &mut Harness<'_>, text: &str, html: Option<&str>) {
    harness.state_mut().state.clipboard = std::sync::Arc::new(Clipboard(html.map(str::to_owned)));
    harness.event(egui::Event::Paste(text.to_owned()));
    settle(harness);
}

#[test]
fn a_page_pasted_keeps_its_bold_and_its_link() {
    let (mut harness, id) = note("");
    click_id(&mut harness, "editor-rich");
    paste(
        &mut harness,
        "Voir zqcopie et là",
        Some("<p>Voir <strong>zqcopie</strong> et <a href=\"https://example.org\">là</a></p>"),
    );
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "Voir **zqcopie** et [là](https://example.org)");
}

#[test]
fn code_pasted_into_an_empty_note_makes_it_a_snippet_and_text_pastes_as_text() {
    let (mut harness, id) = note("");
    click_id(&mut harness, "editor-rich");
    paste(&mut harness, "{\n  \"id\": 42\n}", Some("<pre><code>{}</code></pre>"));
    crate::notes::bench::until(&mut harness, "a JSON snippet", |harness| {
        let id = id.clone();
        let note = engine::db::run_here(harness.state().backend.engine(), move |engine| {
            engine::notes::get_note(engine, &id)
        })
        .unwrap();
        note.kind == NoteKind::Snippet && note.language == Language::Json
    });

    let (mut harness, id) = note("Voir");
    at_end(&mut harness);
    paste(&mut harness, " {\"a\": 1}", None);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "Voir {\"a\": 1}", "a Note with words stays a Note");
}

fn search_count(harness: &Harness<'_>) -> String {
    harness
        .get_by(|node| node.author_id() == Some("search-count"))
        .accesskit_node()
        .label()
        .or_else(|| {
            harness
                .get_by(|node| node.author_id() == Some("search-count"))
                .accesskit_node()
                .value()
        })
        .unwrap_or_default()
}

#[test]
fn the_find_bar_counts_in_the_text_read_and_replaces_keeping_the_marks() {
    let (mut harness, id) = note("**Ship** it, ship it\n\nship");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::H);
    harness
        .get_by(|node| node.author_id() == Some("search-field"))
        .type_text("ship");
    settle(&mut harness);
    assert_eq!(search_count(&harness), "1 / 3");
    press(&mut harness, Modifiers::NONE, Key::Enter);
    assert_eq!(search_count(&harness), "2 / 3");
    click_id(&mut harness, "search-replace-field");
    harness
        .get_by(|node| node.author_id() == Some("search-replace-field"))
        .type_text("go");
    settle(&mut harness);
    click_id(&mut harness, "search-replace-all");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "**go** it, go it\n\ngo");
}

/// A PNG of `side` pixels square, as the core keeps a picture.
fn png_uri(side: u32) -> String {
    use base64::Engine as _;
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, side, side);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    let pixels = vec![200u8; usize::try_from(side * side * 4).unwrap()];
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// A Note of `content`, `{source}` a drawing's address and `{}` its id, open once the drawing's
/// picture is read.
fn embedding(content: &str) -> (Harness<'static>, String) {
    let (backend, profile) = testing::unlocked();
    let seed = testing::note(&backend, "seed");
    let space = seed.space_id.clone();
    let drawing = engine::db::run_here(backend.engine(), move |engine| {
        let draft = engine::notes::model::NoteDraft {
            kind: NoteKind::Drawing,
            content: String::new(),
            ..testing::snippet(space, "Archi".to_owned())
        };
        let id = engine::notes::create_note(engine, draft)?.id.clone();
        let both = engine::notes::drawing::DrawingPictures { thumbnail: png_uri(4), picture: png_uri(40) };
        let pictures = engine::notes::drawing::ByPaper { dark: both.clone(), light: both };
        let patch = engine::notes::model::NotePatch {
            pictures: Some(pictures),
            ..engine::notes::model::NotePatch::default()
        };
        engine::notes::update_note(engine, &id, &patch)?;
        Ok::<_, engine::error::AppError>(id)
    })
    .unwrap();
    let space = seed.space_id.clone();
    let content = content
        .replace("{source}", richtext::picture::DRAWING_SOURCE)
        .replace("{}", &drawing);
    let id = engine::db::run_here(backend.engine(), move |engine| {
        let draft = engine::notes::model::NoteDraft {
            kind: NoteKind::Note,
            language: Language::Txt,
            content,
            ..testing::snippet(space, "Standup".to_owned())
        };
        engine::notes::create_note(engine, draft)
    })
    .unwrap()
    .id
    .clone();
    let mut harness = expanded_area(backend, profile);
    harness.get_by(|node| node.author_id() == Some("search-input")).focus();
    harness.step();
    harness
        .get_by(|node| node.author_id() == Some("search-input"))
        .type_text("Standup");
    crate::notes::bench::until(&mut harness, "the Note alone", |harness| {
        crate::notes::bench::cards(harness) == 1
    });
    click_id(&mut harness, "note-card-open");
    crate::notes::bench::until(&mut harness, "the drawing's picture", |harness| {
        said(harness).first().is_some_and(|said| said == "le schéma")
    });
    settle(&mut harness);
    (harness, id)
}

/// What the images of the Note say.
fn said(harness: &Harness<'_>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("rich-embed"))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

#[test]
fn an_embedded_drawing_shows_its_picture_and_a_lost_one_says_so() {
    let (mut harness, _) = embedding("![le schéma]({source}{})\n\n![perdu]({source}nope)");
    crate::notes::bench::until(&mut harness, "both read", |harness| {
        said(harness) == ["le schéma", "Drawing not found"]
    });
}

const EMBEDDING: &str = "avant\n\n![le schéma]({source}{})\n\naprès";

fn drawn(harness: &Harness<'_>) -> egui::Rect {
    harness
        .query_all_by(|node| node.author_id() == Some("rich-embed"))
        .next()
        .unwrap()
        .rect()
}

fn present(harness: &Harness<'_>, author_id: &str) -> bool {
    harness.query_by(|node| node.author_id() == Some(author_id)).is_some()
}

/// The Note saved, its drawing's reference.
fn reference(harness: &mut Harness<'_>, id: &str) -> String {
    click_id(harness, "editor-close");
    settle(harness);
    let content = stored(harness, id);
    let (_, reference) = content.split_once(richtext::picture::DRAWING_SOURCE).unwrap();
    reference.split_once(')').unwrap().0.to_owned()
}

#[test]
fn a_drawing_picked_takes_the_size_chosen_and_the_note_keeps_it() {
    let (mut harness, id) = embedding(EMBEDDING);
    assert!((drawn(&harness).width() - 40.0).abs() < 1.0, "its own size");
    assert!(!present(&harness, "rich-embed-size-own"));

    click_id(&mut harness, "rich-embed");
    assert!(present(&harness, "rich-embed-resize"));
    click_id(&mut harness, "rich-embed-size-50");
    let half = drawn(&harness);
    assert!((half.width() - half.height()).abs() < 1.0, "a square still");
    click_id(&mut harness, "rich-embed-size-100");
    let whole = drawn(&harness);
    assert!((whole.width() - 2.0 * half.width()).abs() < 1.0);

    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert!((drawn(&harness).width() - half.width()).abs() < 1.0);
    assert!(reference(&mut harness, &id).ends_with("?w=50"));
}

#[test]
fn a_corner_dragged_keeps_the_ratio_and_stops_on_a_quarter() {
    let (mut harness, id) = embedding(EMBEDDING);
    click_id(&mut harness, "rich-embed");
    click_id(&mut harness, "rich-embed-size-100");
    let whole = drawn(&harness);
    let corner = harness
        .get_by(|node| node.author_id() == Some("rich-embed-resize-top"))
        .rect()
        .center();
    let to = egui::pos2(whole.left() + 0.51 * whole.width(), corner.y);
    harness.drag_at(corner);
    harness.run_steps(2);
    harness.hover_at(to);
    harness.run_steps(2);
    harness.drop_at(to);
    settle(&mut harness);
    assert!((drawn(&harness).width() - 0.5 * whole.width()).abs() < 1.0);

    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert!((drawn(&harness).width() - whole.width()).abs() < 1.0, "the drag is one step");
    press(&mut harness, Modifiers::COMMAND, Key::Y);
    assert!(reference(&mut harness, &id).ends_with("?w=50"));
}

#[test]
fn the_arrows_reach_the_drawing_resize_it_with_alt_and_delete_takes_it_away() {
    let (mut harness, id) = embedding(EMBEDDING);
    harness.get_by(|node| node.author_id() == Some("editor-rich")).focus();
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::NONE, Key::End);
    press(&mut harness, Modifiers::NONE, Key::ArrowRight);
    assert!(present(&harness, "rich-embed-resize"), "the drawing is picked");
    press(&mut harness, Modifiers::NONE, Key::ArrowRight);
    assert!(!present(&harness, "rich-embed-resize"));
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    click_id(&mut harness, "rich-embed-size-25");
    press(&mut harness, Modifiers::ALT, Key::ArrowRight);
    press(&mut harness, Modifiers::ALT, Key::ArrowRight);
    press(&mut harness, Modifiers::ALT, Key::ArrowLeft);
    assert!(reference(&mut harness, &id).ends_with("?w=30"));

    let (mut harness, id) = embedding(EMBEDDING);
    click_id(&mut harness, "rich-embed");
    press(&mut harness, Modifiers::NONE, Key::Delete);
    key_by_key(&mut harness, "!");
    click_id(&mut harness, "editor-close");
    settle(&mut harness);
    assert_eq!(stored(&harness, &id), "avant!\n\naprès");
}

#[test]
fn what_is_typed_while_a_drawing_is_picked_goes_after_it() {
    let (mut harness, id) = embedding(EMBEDDING);
    click_id(&mut harness, "rich-embed");
    type_in(&mut harness, "et ");
    click_id(&mut harness, "editor-close");
    settle(&mut harness);
    assert!(stored(&harness, &id).ends_with("\n\net après"));
}

/// A Note that shows its image « la capture », names one it no longer has, and keeps another
/// file beside its text.
fn with_images() -> (Harness<'static>, String) {
    let (backend, profile) = testing::unlocked();
    let space = testing::note(&backend, "seed").space_id.clone();
    let id = engine::db::run_here(backend.engine(), move |engine| {
        let draft = engine::notes::model::NoteDraft {
            kind: NoteKind::Note,
            language: Language::Txt,
            content: "avant".to_owned(),
            ..testing::snippet(space, "Standup".to_owned())
        };
        let id = engine::notes::create_note(engine, draft)?.id.clone();
        let shown = engine::attachments::attach_image(engine, id.clone(), "capture", (40, 20), &[255; 3200])?;
        engine::attachments::attach_image(engine, id.clone(), "beside", (2, 2), &[0; 16])?;
        let source = richtext::picture::ATTACHMENT_SOURCE;
        let content = format!("avant\n\n![la capture]({source}{})\n\n![perdue]({source}nope)", shown.id);
        let patch = engine::notes::model::NotePatch {
            content: Some(content),
            ..engine::notes::model::NotePatch::default()
        };
        engine::notes::update_note(engine, &id, &patch)?;
        Ok::<_, engine::error::AppError>(id)
    })
    .unwrap();
    let mut harness = expanded_area(backend, profile);
    harness.get_by(|node| node.author_id() == Some("search-input")).focus();
    harness.step();
    harness
        .get_by(|node| node.author_id() == Some("search-input"))
        .type_text("Standup");
    crate::notes::bench::until(&mut harness, "the Note alone", |harness| {
        crate::notes::bench::cards(harness) == 1
    });
    click_id(&mut harness, "note-card-open");
    crate::notes::bench::until(&mut harness, "both images read", |harness| {
        said(harness) == ["la capture", "Image not found"]
    });
    settle(&mut harness);
    (harness, id)
}

#[test]
fn an_attached_image_is_drawn_in_the_text_and_left_out_of_the_strip() {
    let (harness, _) = with_images();

    assert!((drawn(&harness).width() - 40.0).abs() < 1.0, "at its own size");
    let strip: Vec<String> = harness
        .query_all_by(|node| node.author_id() == Some("attachment-open"))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(strip, ["Open beside.png"]);
}

#[test]
fn an_attached_image_double_clicked_is_seen_at_its_size_and_takes_a_width() {
    let (mut harness, id) = with_images();
    let at = drawn(&harness).center();
    clicks(&mut harness, at, 2, Modifiers::NONE);
    assert!(present(&harness, "lightbox-image"));
    assert!(harness.query_by_label("capture.png").is_some());
    press(&mut harness, Modifiers::NONE, Key::Escape);
    assert!(!present(&harness, "lightbox-image"));

    let image = harness
        .query_all_by(|node| node.author_id() == Some("rich-embed"))
        .next()
        .unwrap();
    image.click();
    settle(&mut harness);
    click_id(&mut harness, "rich-embed-size-50");
    click_id(&mut harness, "editor-close");
    settle(&mut harness);
    assert!(stored(&harness, &id).contains("?w=50)\n\n![perdue]"));
}

/// The rectangles painted in `fill`, inside the shapes that group them.
fn filled(shape: &egui::Shape, fill: egui::Color32, found: &mut Vec<egui::Rect>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| filled(shape, fill, found)),
        egui::Shape::Rect(rect) if rect.fill == fill => found.push(rect.rect),
        _ => {}
    }
}

#[test]
fn the_sizes_and_words_of_a_picked_image_stand_on_a_surface_over_the_text_under_it() {
    let (mut harness, _) = with_images();
    harness
        .query_all_by(|node| node.author_id() == Some("rich-embed"))
        .next()
        .unwrap()
        .click();
    settle(&mut harness);

    let sizes = harness.get_by(|node| node.author_id() == Some("rich-embed-size-own")).rect();
    let words = harness.get_by(|node| node.author_id() == Some("rich-embed-alt")).rect();
    let controls = sizes.union(words);
    let text = harness.get_by(|node| node.author_id() == Some("editor-rich")).rect();
    let mut surfaces = Vec::new();
    for clipped in &harness.output().shapes {
        filled(&clipped.shape, crate::theme::palette(&harness.ctx).bg_2, &mut surfaces);
    }
    assert!(
        surfaces
            .iter()
            .any(|surface| surface.contains_rect(controls) && surface.width() < text.width() / 2.0),
        "{controls:?} on none of {surfaces:?}"
    );
}

fn attached(harness: &Harness<'_>, id: &str) -> Vec<engine::attachments::model::Attachment> {
    let id = id.to_owned();
    engine::db::run_here(harness.state().backend.engine(), move |engine| {
        engine::attachments::list_attachments(engine, &id)
    })
    .unwrap()
}

fn strip(harness: &Harness<'_>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("attachment-open"))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

/// A 40 × 20 picture in `folder`.
fn picture_file(folder: &std::path::Path) -> std::path::PathBuf {
    let path = folder.join("schema.png");
    image::RgbaImage::from_pixel(40, 20, image::Rgba([40, 160, 240, 255]))
        .save(&path)
        .unwrap();
    path
}

fn paste_picture(harness: &mut Harness<'_>) {
    let image = egui::ColorImage::filled([40, 20], egui::Color32::RED);
    harness.event(egui::Event::PasteImage(std::sync::Arc::new(image)));
    settle(harness);
}

/// Once the image is drawn in the text: how the Note names it.
fn put_in(harness: &mut Harness<'_>, id: &str) -> String {
    crate::notes::bench::until(harness, "the image drawn in the text", |harness| {
        present(harness, "rich-embed") && (drawn(harness).width() - 40.0).abs() < 1.0
    });
    let image = attached(harness, id)
        .into_iter()
        .find(|file| file.mime_type == "image/png")
        .unwrap();
    format!("![]({}{})", richtext::picture::ATTACHMENT_SOURCE, image.id)
}

#[test]
fn an_image_pasted_into_a_note_is_drawn_at_the_caret_and_the_text_goes_on_past_it() {
    let (mut harness, id) = note("avant");
    at_end(&mut harness);

    paste_picture(&mut harness);
    let image = put_in(&mut harness, &id);
    type_in(&mut harness, "après");

    assert!(strip(&harness).is_empty(), "drawn in the text, not in the strip");
    assert!(!present(&harness, "attachment-zoom"));
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), format!("avant\n\n{image}\n\naprès"));
}

#[test]
fn a_picture_dropped_on_a_note_goes_in_its_text_and_another_file_in_the_strip() {
    let (mut harness, id) = note("avant");
    at_end(&mut harness);
    let folder = tempfile::tempdir().unwrap();
    let runbook = folder.path().join("runbook.txt");
    std::fs::write(&runbook, "step one\n").unwrap();

    crate::notes::bench::drop_file(&mut harness, &runbook);
    crate::notes::bench::drop_file(&mut harness, &picture_file(folder.path()));
    let image = put_in(&mut harness, &id);

    assert_eq!(strip(&harness), ["Open runbook.txt"]);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), format!("avant\n\n{image}"));
}

#[test]
fn the_toolbar_s_image_asks_for_a_picture_and_puts_it_where_the_caret_is() {
    let (mut harness, id) = note("avant\n\naprès");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::NONE, Key::End);
    let folder = tempfile::tempdir().unwrap();
    let dialog = platform::dialog::Fixed(picture_file(folder.path()));
    harness.state_mut().state.dialog = std::sync::Arc::new(dialog);

    click_id(&mut harness, "rich-image");
    let image = put_in(&mut harness, &id);

    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), format!("avant\n\n{image}\n\naprès"));
}

#[test]
fn an_image_put_in_the_text_is_given_words_under_it() {
    let (mut harness, id) = note("avant");
    at_end(&mut harness);
    paste_picture(&mut harness);
    let image = put_in(&mut harness, &id);

    click_id(&mut harness, "rich-embed-alt");
    harness
        .get_by(|node| node.author_id() == Some("rich-embed-alt"))
        .type_text("le schéma");
    settle(&mut harness);

    assert_eq!(said(&harness), ["le schéma"]);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), format!("avant\n\n{}", image.replace("![]", "![le schéma]")));
}

#[test]
fn an_image_picked_and_deleted_leaves_the_text_and_its_file_shows_in_the_strip() {
    let (mut harness, id) = note("avant");
    at_end(&mut harness);
    paste_picture(&mut harness);
    put_in(&mut harness, &id);
    assert!(strip(&harness).is_empty());

    harness
        .query_all_by(|node| node.author_id() == Some("rich-embed"))
        .next()
        .unwrap()
        .click();
    settle(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::Delete);

    assert!(!present(&harness, "rich-embed"));
    let listed = strip(&harness);
    assert!(listed.len() == 1 && listed[0].starts_with("Open capture-"), "{listed:?}");
    click_id(&mut harness, "editor-close");
    assert!(!stored(&harness, &id).contains(richtext::picture::ATTACHMENT_SOURCE));
}

/// A Note long enough to scroll: an intro, three sections and a sub-section.
fn long_note() -> String {
    let lines = |what: &str| (0..24).map(|n| format!("{what} {n}")).collect::<Vec<_>>().join("\n\n");
    format!(
        "Intro\n\n## Build\n\n{}\n\n### Cache\n\nsccache\n\n## Tests\n\n{}\n\n## Release\n\ntag it",
        lines("build step"),
        lines("test step")
    )
}

fn outline_rows(harness: &Harness<'_>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("rich-outline-heading"))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn outline_lit(harness: &Harness<'_>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id() == Some("rich-outline-heading"))
        .filter(|node| node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect()
}

fn outline_row<'h>(harness: &'h Harness<'_>, name: &str) -> egui_kittest::Node<'h> {
    harness
        .query_all_by(|node| node.author_id() == Some("rich-outline-heading"))
        .find(|node| node.accesskit_node().label().as_deref() == Some(name))
        .unwrap()
}

fn wheel(harness: &mut Harness<'_>, over: egui::Pos2, by: f32) {
    harness.event(egui::Event::PointerMoved(over));
    for _ in 0..6 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, by),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    settle(harness);
}

#[test]
fn the_outline_lists_the_headings_and_lights_the_one_the_text_is_at_as_it_scrolls() {
    let (mut harness, _) = note(&long_note());
    click_id(&mut harness, "rich-outline");
    settle(&mut harness);

    assert_eq!(outline_rows(&harness), ["Build", "Cache", "Tests", "Release"]);
    assert_eq!(outline_lit(&harness), ["Build"]);
    let text = harness.get_by(|node| node.author_id() == Some("editor-rich")).rect();
    assert!(outline_row(&harness, "Build").rect().left() >= text.right() - 1.0, "beside the text");
    assert!(outline_row(&harness, "Cache").rect().left() > outline_row(&harness, "Build").rect().left());

    wheel(&mut harness, text.center(), -2_000.0);
    assert_eq!(outline_lit(&harness), ["Release"]);
    click_id(&mut harness, "rich-outline");
    assert!(outline_rows(&harness).is_empty(), "closed from the toolbar");
}

#[test]
fn a_heading_clicked_in_the_outline_brings_its_section_to_the_top_of_the_text() {
    let (mut harness, _) = note(&long_note());
    click_id(&mut harness, "rich-outline");
    settle(&mut harness);
    let text = harness.get_by(|node| node.author_id() == Some("editor-rich")).rect();

    outline_row(&harness, "Tests").click();
    crate::notes::bench::until(&mut harness, "the text scrolled to Tests", |harness| {
        outline_lit(harness) == ["Tests"]
    });

    let heading = point_in(&harness, "Tests", 0);
    assert!(
        heading.y > text.top() && heading.y < text.top() + text.height() / 4.0,
        "{heading:?} in {text:?}"
    );
    type_in(&mut harness, "Unit ");
    assert_eq!(outline_rows(&harness), ["Build", "Cache", "Unit Tests", "Release"]);
}

#[test]
fn alt_arrows_on_a_heading_of_the_outline_move_its_section_and_ctrl_z_takes_it_back() {
    let (mut harness, id) = note("Intro\n\n## Build\n\nb\n\n### Cache\n\nc\n\n## Tests\n\nt");
    click_id(&mut harness, "rich-outline");
    settle(&mut harness);
    outline_row(&harness, "Tests").focus();
    settle(&mut harness);

    press(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(outline_rows(&harness), ["Tests", "Build", "Cache"]);
    press(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(outline_rows(&harness), ["Tests", "Build", "Cache"], "the first stays");
    press(&mut harness, Modifiers::ALT, Key::ArrowDown);
    press(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(outline_rows(&harness), ["Tests", "Build", "Cache"], "the keys follow the heading moved");

    press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert_eq!(outline_rows(&harness), ["Build", "Cache", "Tests"], "the heading's Ctrl+Z, each move a step");
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    press(&mut harness, Modifiers::COMMAND, Key::Z);
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "Intro\n\n## Build\n\nb\n\n### Cache\n\nc\n\n## Tests\n\nt");
}

#[test]
fn a_heading_dragged_in_the_outline_takes_the_place_of_one_of_its_level() {
    let (mut harness, id) =
        note("Intro\n\n## Build\n\nb\n\n### Cache\n\nc\n\n## Tests\n\nt\n\n## Release\n\nr");
    click_id(&mut harness, "rich-outline");
    settle(&mut harness);
    let from = outline_row(&harness, "Release").rect().center();
    let to = outline_row(&harness, "Build").rect().center();

    harness.drag_at(from);
    harness.step();
    for step in [0.25, 0.5, 0.75, 1.0] {
        harness.event(egui::Event::PointerMoved(from + (to - from) * step));
        harness.step();
    }
    harness.drop_at(to);
    settle(&mut harness);

    assert_eq!(outline_rows(&harness), ["Release", "Build", "Cache", "Tests"]);
    click_id(&mut harness, "editor-close");
    assert_eq!(
        stored(&harness, &id),
        "Intro\n\n## Release\n\nr\n\n## Build\n\nb\n\n### Cache\n\nc\n\n## Tests\n\nt"
    );
}

#[test]
fn a_fence_in_a_language_the_editor_does_not_know_stays_code_and_keeps_its_word() {
    let written = "Avant\n\n```mermaid\ngraph TD\n  A-->B\n```";
    let (mut harness, id) = note(written);

    assert!(surface_text(&harness).contains("graph TD\n  A-->B"));
    click_id(&mut harness, "editor-rich");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), written, "nothing rewritten");
}

/// A Note holding a long code block, scrolled: no line of it is painted above the body, over
/// the toolbar and the header.
#[test]
fn a_long_code_block_scrolled_down_paints_nothing_above_the_body() {
    let code = (0..80).map(|n| format!("let line_{n} = {n};")).collect::<Vec<_>>().join("\n");
    let (mut harness, _) = note(&format!("# Notes\n\nIntro.\n\n```rust\n{code}\n```\n"));
    let body = harness.get_by(|node| node.author_id() == Some("editor-rich")).rect();
    harness.event(egui::Event::PointerMoved(body.center()));
    for _ in 0..6 {
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
        harness.step();
    }
    settle(&mut harness);

    let over: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text().contains("let line_") => {
                let drawn = egui::Rect::from_min_size(text.pos, text.galley.size());
                Some(drawn.intersect(clipped.clip_rect))
            }
            _ => None,
        })
        .filter(|seen| seen.is_positive() && seen.top() < body.top() - 0.5)
        .collect();
    assert!(over.is_empty(), "code painted above {body:?}: {over:?}");
}

#[test]
fn the_down_arrow_on_the_last_line_of_a_final_code_block_opens_a_paragraph() {
    let (mut harness, id) = note("```rust\nlet x = 1;\nlet y = 2;\n```");
    let surface = harness.get_by(|node| node.author_id() == Some("editor-rich")).rect();
    harness.drag_at(surface.left_top() + egui::vec2(60.0, 20.0));
    harness.drop_at(surface.left_top() + egui::vec2(60.0, 20.0));
    settle(&mut harness);

    for _ in 0..3 {
        harness.key_press(Key::ArrowDown);
        settle(&mut harness);
    }
    harness
        .get_by(|node| node.author_id() == Some("editor-rich"))
        .type_text("Après");
    settle(&mut harness);
    click_id(&mut harness, "editor-close");

    assert_eq!(stored(&harness, &id), "```rust\nlet x = 1;\nlet y = 2;\n```\n\nAprès");
}

/// Where the painted `words` show their char at `offset`, in the window.
fn point_in(harness: &Harness<'_>, words: &str, offset: usize) -> egui::Pos2 {
    let shapes = &harness.output().shapes;
    let found = shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) if text.galley.text() == words => {
            let at = text.galley.pos_from_cursor(egui::text::CCursor::new(offset));
            Some(text.pos + at.center().to_vec2())
        }
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{words:?} is painted"))
}

/// `count` clicks at `at`. The bench gives each release a frame of its own, a quarter of a
/// second: egui's delay between two clicks is stretched to count them as one gesture.
fn clicks(harness: &mut Harness<'_>, at: egui::Pos2, count: usize, modifiers: Modifiers) {
    harness
        .ctx
        .options_mut(|options| options.input_options.max_double_click_delay = 0.7);
    // A second of frames first: no click before this gesture counts in it.
    for _ in 0..4 {
        harness.step();
    }
    harness.event(egui::Event::PointerMoved(at));
    harness.event(egui::Event::ModifiersChanged(modifiers));
    harness.step();
    for _ in 0..count {
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            });
        }
    }
    settle(harness);
    harness.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    harness.step();
}

#[test]
fn a_double_click_takes_the_word_and_a_triple_the_paragraph() {
    let (mut harness, id) = note("hello world\n\nsecond line");
    let world = point_in(&harness, "hello world", 8);
    clicks(&mut harness, world, 2, Modifiers::NONE);
    type_in(&mut harness, "there");
    assert_eq!(surface_text(&harness), "hello there\nsecond line");

    let second = point_in(&harness, "second line", 2);
    clicks(&mut harness, second, 3, Modifiers::NONE);
    type_in(&mut harness, "third");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "hello there\n\nthird");
}

#[test]
fn shift_and_a_double_click_stretch_the_selection_to_the_word() {
    let (mut harness, _) = note("alpha beta gamma");
    let alpha = point_in(&harness, "alpha beta gamma", 0);
    clicks(&mut harness, alpha, 1, Modifiers::NONE);
    let beta = point_in(&harness, "alpha beta gamma", 8);
    clicks(&mut harness, beta, 2, Modifiers::SHIFT);
    type_in(&mut harness, "Z");
    assert_eq!(surface_text(&harness), "Z gamma");
}

/// What the last frames put on the clipboard.
fn clipboard(harness: &mut Harness<'_>) -> Option<String> {
    let mut copied = None;
    for _ in 0..5 {
        harness.step();
        copied = copied.or_else(|| {
            let commands = &harness.output().platform_output.commands;
            commands.iter().find_map(|command| match command {
                egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
        });
    }
    copied
}

#[test]
fn a_copied_list_keeps_its_markers_and_drops_the_inline_marks() {
    let (mut harness, _) = note("- one **bold**\n- two\n\n1. first\n2. second");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    harness.event(egui::Event::Copy);
    assert_eq!(clipboard(&mut harness).as_deref(), Some("- one bold\n- two\n1. first\n2. second"));
}

/// Clicked, the frame left to `clipboard`: its copy is read there.
fn menu_entry(harness: &Harness<'_>, author_id: &str) {
    harness.get_by(|node| node.author_id() == Some(author_id)).click();
}

#[test]
fn ctrl_shift_c_and_the_menu_copy_the_selection_as_markdown() {
    let (mut harness, _) = note("- one **bold**\n- two");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    // Pressed alone: kittest gives a release a pass of its own, whose output would be the frame's.
    let held = Modifiers::COMMAND | Modifiers::SHIFT;
    harness.event(egui::Event::ModifiersChanged(held));
    harness.event(egui::Event::Key {
        key: Key::C,
        physical_key: Some(Key::C),
        pressed: true,
        repeat: false,
        modifiers: held,
    });
    assert_eq!(clipboard(&mut harness).as_deref(), Some("- one **bold**\n- two"));
    harness.event(egui::Event::ModifiersChanged(Modifiers::NONE));

    harness.get_by(|node| node.author_id() == Some("editor-rich")).click_secondary();
    settle(&mut harness);
    menu_entry(&harness, "rich-menu-copy-markdown");
    assert_eq!(clipboard(&mut harness).as_deref(), Some("- one **bold**\n- two"));
    harness.get_by(|node| node.author_id() == Some("editor-rich")).click_secondary();
    settle(&mut harness);
    menu_entry(&harness, "rich-menu-copy");
    assert_eq!(clipboard(&mut harness).as_deref(), Some("- one bold\n- two"));
}

#[test]
fn select_all_lights_every_row_of_a_wrapped_item() {
    let long = "a sentence long enough to wrap ".repeat(12);
    let (mut harness, _) = note(&format!("- {}\n- short", long.trim_end()));
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::A);

    let shapes = &harness.output().shapes;
    let item = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text().starts_with("a sentence") => {
                Some(text.galley.rows.iter().map(|row| row.rect().translate(text.pos.to_vec2())))
            }
            _ => None,
        })
        .expect("the item is painted")
        .collect::<Vec<_>>();
    assert!(item.len() >= 3, "wrapped on {} rows", item.len());
    let lit = crate::theme::palette(&harness.ctx).amber_fill.gamma_multiply(0.3);
    for row in &item {
        let covered = shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Rect(shape)
                if shape.fill == lit
                    && (shape.rect.center().y - row.center().y).abs() < 1.0
                    && shape.rect.width() > row.width() * 0.9)
        });
        assert!(covered, "row {row:?} is lit");
    }
}

/// The caret where it was in the line, for what is typed next.
#[test]
fn shift_tab_takes_a_nested_item_back_from_the_middle_of_its_line() {
    let (mut harness, id) = note("- one\n  - two");
    at_end(&mut harness);
    press(&mut harness, Modifiers::NONE, Key::ArrowLeft);
    press(&mut harness, Modifiers::SHIFT, Key::Tab);
    type_in(&mut harness, "-");
    click_id(&mut harness, "editor-close");
    assert_eq!(stored(&harness, &id), "- one\n- tw-o");
}

/// A drag is known as one once the pointer left where it pressed: fast, some words further.
#[test]
fn a_drag_selects_from_where_it_was_pressed() {
    let (mut harness, _) = note("hello world");
    let from = point_in(&harness, "hello world", 0);
    let to = point_in(&harness, "hello world", 5);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.event(egui::Event::PointerMoved(from));
    harness.event(button(from, true));
    harness.step();
    for part in 1..=4_u8 {
        harness.event(egui::Event::PointerMoved(from.lerp(to, f32::from(part) / 4.0)));
        harness.step();
    }
    harness.event(button(to, false));
    settle(&mut harness);
    type_in(&mut harness, "bye");

    assert_eq!(surface_text(&harness), "bye world");
}

/// The text with `|` where the keys leave the caret.
fn after(content: &str, keys: &[(Modifiers, Key)]) -> String {
    let (mut harness, _) = note(content);
    at_end(&mut harness);
    for (modifiers, key) in keys {
        press(&mut harness, *modifiers, *key);
    }
    type_in(&mut harness, "|");
    surface_text(&harness)
}

#[test]
fn ctrl_moves_and_deletes_by_word() {
    let word = Modifiers::COMMAND;
    let select = Modifiers::COMMAND | Modifiers::SHIFT;
    for (keys, text) in [
        (
            vec![(word, Key::ArrowLeft)],
            "Un mot ici
|fin"
                .to_owned(),
        ),
        (
            vec![(word, Key::ArrowLeft), (word, Key::ArrowLeft)],
            "Un mot ici|
fin"
            .to_owned(),
        ),
        (
            vec![(word, Key::Home), (word, Key::ArrowRight)],
            "Un| mot ici
fin"
            .to_owned(),
        ),
        (
            vec![(word, Key::Backspace)],
            "Un mot ici
|"
            .to_owned(),
        ),
        (
            vec![(word, Key::Home), (word, Key::Delete)],
            "| mot ici
fin"
            .to_owned(),
        ),
        (
            vec![(select, Key::ArrowLeft)],
            "Un mot ici
|"
            .to_owned(),
        ),
    ] {
        assert_eq!(
            after(
                "Un mot ici

fin",
                &keys
            ),
            text,
            "{keys:?}"
        );
    }
}

/// A family is one character to whoever reads it, three and their joiners to the text.
#[test]
fn a_character_of_several_is_walked_and_deleted_whole() {
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    let content = format!("a{family}b");
    let left = (Modifiers::NONE, Key::ArrowLeft);

    assert_eq!(after(&content, &[left, left]), format!("a|{family}b"));
    assert_eq!(after(&content, &[left, (Modifiers::NONE, Key::Backspace)]), "a|b");
    assert_eq!(after(&content, &[left, left, (Modifiers::NONE, Key::Delete)]), "a|b");
}

/// From where End put it, not from where the caret once was.
#[test]
fn the_column_is_the_one_home_or_end_left() {
    let down = (Modifiers::NONE, Key::ArrowDown);
    let keys = [(Modifiers::COMMAND, Key::Home), down, (Modifiers::NONE, Key::End), down];

    assert_eq!(
        after(
            "ab

abcd

abcdef",
            &keys
        ),
        "ab
abcd
abcd|ef"
    );
}

/// The whole of `content` selected, then the keys; what is stored.
fn formatted(content: &str, modifiers: Modifiers, key: Key) -> String {
    let (mut harness, id) = note(content);
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::A);
    press(&mut harness, modifiers, key);
    click_id(&mut harness, "editor-close");
    stored(&harness, &id)
}

#[test]
fn each_shortcut_formats_what_is_selected() {
    let (ctrl, shift, alt) = (Modifiers::COMMAND, Modifiers::SHIFT, Modifiers::ALT);
    for (modifiers, key, markdown) in [
        (ctrl, Key::B, "**mot**"),
        (ctrl, Key::I, "*mot*"),
        (ctrl | shift, Key::S, "~~mot~~"),
        (ctrl, Key::E, "`mot`"),
        (ctrl | alt, Key::Num1, "# mot"),
        (ctrl | alt, Key::Num6, "###### mot"),
        (ctrl | shift, Key::Num7, "1. mot"),
        (ctrl | shift, Key::Num8, "- mot"),
        (ctrl | shift, Key::Num9, "- [ ] mot"),
        (ctrl | shift, Key::B, "> mot"),
        (ctrl | alt, Key::C, "```\nmot\n```"),
    ] {
        assert_eq!(formatted("mot", modifiers, key), markdown, "{modifiers:?} {key:?}");
    }
    assert_eq!(formatted("## mot", ctrl | alt, Key::Num0), "mot");
}

/// Nothing selected, it is what is typed next that takes the mark.
#[test]
fn a_mark_asked_with_nothing_selected_is_the_next_word_s() {
    for (key, shift, markdown) in
        [(Key::I, false, "un *x*"), (Key::S, true, "un ~~x~~"), (Key::E, false, "un `x`")]
    {
        let (mut harness, id) = note("un ");
        at_end(&mut harness);
        let modifiers = if shift { Modifiers::COMMAND | Modifiers::SHIFT } else { Modifiers::COMMAND };
        key_by_key(&mut harness, " ");
        press(&mut harness, modifiers, key);
        type_in(&mut harness, "x");
        click_id(&mut harness, "editor-close");
        assert_eq!(stored(&harness, &id), markdown, "{key:?}");
    }
}

#[test]
fn a_line_broken_stays_in_its_paragraph() {
    for modifiers in [Modifiers::SHIFT, Modifiers::COMMAND] {
        let (mut harness, _) = note("un");
        at_end(&mut harness);
        press(&mut harness, modifiers, Key::Enter);
        type_in(&mut harness, "deux");
        assert_eq!(surface_text(&harness), "un\ndeux", "{modifiers:?}");
        click_id(&mut harness, "editor-close");
    }
}

/// Its own undo, whatever runs after.
#[test]
fn redo_puts_back_what_undo_took() {
    for (modifiers, key) in [(Modifiers::COMMAND, Key::Y), (Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)] {
        let (mut harness, _) = note("un");
        at_end(&mut harness);
        type_in(&mut harness, " deux");
        press(&mut harness, Modifiers::COMMAND, Key::Z);
        assert_eq!(surface_text(&harness), "un");
        press(&mut harness, modifiers, key);
        assert_eq!(surface_text(&harness), "un deux", "{key:?}");
    }
}

#[test]
fn a_tab_outside_a_list_is_text_and_shift_tab_takes_it_back() {
    let (mut harness, _) = note("mot");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::NONE, Key::Tab);
    assert_eq!(surface_text(&harness), "\tmot");
    press(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(surface_text(&harness), "mot");
    press(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(surface_text(&harness), "mot", "nothing more to take");
    type_in(&mut harness, "|");
    assert_eq!(surface_text(&harness), "|mot", "the caret stayed");
}

#[test]
fn shift_tab_takes_a_level_off_a_line_of_code() {
    let (mut harness, _) = note("```rs\n    let a = 1;\n```");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::End);
    press(&mut harness, Modifiers::SHIFT, Key::Tab);

    assert_eq!(surface_text(&harness), "let a = 1;");
}

#[test]
fn the_menu_cuts_what_is_selected_and_asks_for_what_to_paste() {
    let (mut harness, _) = note("hello world");
    click_id(&mut harness, "editor-rich");
    press(&mut harness, Modifiers::COMMAND, Key::Home);
    press(&mut harness, Modifiers::SHIFT | Modifiers::COMMAND, Key::ArrowRight);
    let menu = |harness: &mut Harness<'_>| {
        harness.get_by(|node| node.author_id() == Some("editor-rich")).click_secondary();
        settle(harness);
    };
    menu(&mut harness);
    menu_entry(&harness, "rich-menu-cut");
    assert_eq!(clipboard(&mut harness).as_deref(), Some("hello"));
    assert_eq!(surface_text(&harness), " world");

    menu(&mut harness);
    menu_entry(&harness, "rich-menu-paste");
    let mut asked = false;
    for _ in 0..4 {
        harness.step();
        asked |= harness
            .output()
            .viewport_output
            .values()
            .any(|viewport| viewport.commands.contains(&egui::ViewportCommand::RequestPaste));
    }
    assert!(asked);

    menu(&mut harness);
    menu_entry(&harness, "rich-menu-select-all");
    settle(&mut harness);
    type_in(&mut harness, "x");
    assert_eq!(surface_text(&harness), "x");
}

/// Beside the cards, at the panel's narrowest: what the caret is in shows its tools too.
#[test]
fn at_the_panels_narrowest_every_tool_is_inside_it_and_the_text_starts_under_them() {
    let table =
        ["rich-rowAfter", "rich-columnAfter", "rich-deleteRow", "rich-deleteColumn", "rich-deleteTable"];
    let code = ["rich-code-language"];
    for (content, shown) in
        [("| a | b |\n|---|---|\n| c | d |", &table[..]), ("```rs\nlet x = 1;\n```", &code)]
    {
        let (mut harness, _) = note(content);
        harness.state_mut().state.settings.editor_fullscreen = false;
        harness.set_size(egui::vec2(1_220.0, 900.0));
        settle(&mut harness);

        let tools: Vec<(String, egui::Rect)> = harness
            .query_all_by(|node| node.author_id().is_some_and(|id| id.starts_with("rich-")))
            .map(|node| (node.accesskit_node().author_id().unwrap_or_default().to_owned(), node.rect()))
            .collect();
        // The sixteen tools, « Insert a drawing », and those of the block.
        assert_eq!(tools.len(), 17 + shown.len(), "{tools:?}");
        assert!(shown.iter().all(|id| tools.iter().any(|(tool, _)| tool == id)));
        let panel = rect_of(&harness, "editor-panel-edge").center().x;
        let text = rect_of(&harness, "editor-rich");
        for (at, (tool, place)) in tools.iter().enumerate() {
            assert!(place.left() >= panel && place.right() <= 1_220.0, "{tool} at {place:?}");
            assert!(place.bottom() <= text.top(), "{tool} over the text");
            for (other, beside) in &tools[at + 1..] {
                assert!(!place.intersects(*beside), "{tool} over {other}");
            }
        }
    }
}

#[test]
fn at_the_panels_narrowest_the_link_form_and_its_apply_are_inside_it() {
    let (mut harness, _) = note("Ship it");
    harness.state_mut().state.settings.editor_fullscreen = false;
    harness.set_size(egui::vec2(1_220.0, 900.0));
    settle(&mut harness);

    click_id(&mut harness, "rich-link");

    let panel = rect_of(&harness, "editor-panel-edge").center().x;
    let parts =
        ["rich-link-text", "rich-link-address", "rich-link-apply"].map(|id| (id, rect_of(&harness, id)));
    for (at, (part, place)) in parts.iter().enumerate() {
        assert!(place.left() >= panel && place.right() <= 1_220.0, "{part} at {place:?}");
        for (other, beside) in &parts[at + 1..] {
            assert!(!place.intersects(*beside), "{part} over {other}");
        }
    }
}

fn rect_of(harness: &Harness<'_>, id: &str) -> egui::Rect {
    harness.get_by(|node| node.author_id() == Some(id)).rect()
}
