use crate::theme::tokens::font;
use egui::{Event, ImeEvent, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::*;

struct Screen {
    editor: Editor,
    changed: Vec<usize>,
    wrap: bool,
    comment: Option<&'static str>,
    /// The keys the text left to the rest of the window.
    left: Vec<Key>,
}

fn screen(text: &str) -> Harness<'static, Screen> {
    let state = Screen {
        editor: Editor::new(text),
        changed: Vec::new(),
        wrap: false,
        comment: Some("#"),
        left: Vec::new(),
    };
    crate::testing::harness().with_size(egui::vec2(600.0, 300.0)).build_ui_state(
        |ui, screen: &mut Screen| {
            let output = EditorView::new(&mut screen.editor, "Code", "code")
                .indent_unit("    ")
                .comment(screen.comment)
                .wrap(screen.wrap)
                .show(ui);
            screen.changed.extend(output.changed);
            let left = ui.input(|input| input.events.clone());
            screen.left.extend(left.iter().filter_map(|event| match event {
                Event::Key { key, pressed: true, .. } => Some(*key),
                _ => None,
            }));
        },
        state,
    )
}

fn focus(harness: &mut Harness<'_, Screen>) {
    harness.get_by(|node| node.author_id() == Some("code")).click();
    harness.run();
}

fn text(harness: &Harness<'_, Screen>) -> String {
    harness.state().editor.text()
}

fn press(harness: &mut Harness<'_, Screen>, modifiers: Modifiers, key: Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

fn caret(harness: &Harness<'_, Screen>) -> usize {
    harness.state().editor.buffer.selection().head
}

#[test]
fn typing_goes_into_the_text_and_says_from_which_line() {
    let mut harness = screen("a\nb");
    focus(&mut harness);
    harness.state_mut().editor.buffer.move_to(3, false);
    harness.get_by(|node| node.author_id() == Some("code")).type_text("c");
    harness.run();

    assert_eq!(text(&harness), "a\nbc");
    assert_eq!(harness.state().changed, [1]);
    let value = harness
        .get_by(|node| node.author_id() == Some("code"))
        .accesskit_node()
        .value()
        .unwrap_or_default();
    assert_eq!(value, "a\nbc");
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CTRL: Modifiers = Modifiers::COMMAND;

fn select(harness: &mut Harness<'_, Screen>, anchor: usize, head: usize) {
    let selection = text::Selection { anchor, head };
    harness.state_mut().editor.buffer.select(selection);
}

/// The text of `before` with `|` at the caret, `[` and `]` around what is selected.
fn marked(before: &str) -> (String, usize, usize) {
    let mut plain = String::new();
    let (mut anchor, mut head) = (None, None);
    for c in before.chars() {
        match c {
            '[' => anchor = Some(plain.chars().count()),
            ']' | '|' => head = Some(plain.chars().count()),
            c => plain.push(c),
        }
    }
    let head = head.unwrap_or_default();
    (plain, anchor.unwrap_or(head), head)
}

fn opened_at(before: &str) -> Harness<'static, Screen> {
    let (plain, anchor, head) = marked(before);
    let mut harness = screen(&plain);
    focus(&mut harness);
    select(&mut harness, anchor, head);
    harness
}

fn assert_shows(harness: &Harness<'_, Screen>, after: &str, why: &str) {
    let (plain, anchor, head) = marked(after);
    let selection = harness.state().editor.buffer.selection();
    let found = (text(harness), selection.anchor, selection.head);
    assert_eq!(found, (plain, anchor, head), "{why}");
}

// The keys

#[test]
fn the_keys_move_the_caret() {
    for (modifiers, key, before, after) in [
        (NONE, Key::ArrowLeft, "ab|c", "a|bc"),
        (NONE, Key::ArrowRight, "a|bc", "ab|c"),
        (NONE, Key::ArrowLeft, "a[bc]d", "a|bcd"),
        (NONE, Key::ArrowRight, "a[bc]d", "abc|d"),
        (CTRL, Key::ArrowLeft, "one two|", "one |two"),
        (CTRL, Key::ArrowRight, "|one two", "one| two"),
        (NONE, Key::ArrowUp, "abc\nab|c", "ab|c\nabc"),
        (NONE, Key::ArrowDown, "ab|c\nabc", "abc\nab|c"),
        (NONE, Key::ArrowUp, "ab|c\nabc", "|abc\nabc"),
        (NONE, Key::ArrowDown, "abc\na|bc", "abc\nabc|"),
        (NONE, Key::Home, "  ab|c", "  |abc"),
        (NONE, Key::Home, "  |abc", "|  abc"),
        (NONE, Key::Home, "|  abc", "  |abc"),
        (NONE, Key::End, "a|bc\nd", "abc|\nd"),
        (CTRL, Key::Home, "abc\nd|e", "|abc\nde"),
        (CTRL, Key::End, "a|bc\nde", "abc\nde|"),
        (CTRL, Key::A, "a|b\nc", "[ab\nc]"),
    ] {
        let mut harness = opened_at(before);
        press(&mut harness, modifiers, key);
        assert_shows(&harness, after, &format!("{key:?} in {before:?}"));
        assert!(harness.state().changed.is_empty(), "{key:?} changed nothing");
    }
}

#[test]
fn shift_stretches_the_selection_to_where_the_key_goes() {
    for (modifiers, key, before, after) in [
        (SHIFT, Key::ArrowRight, "a|bc", "a[b]c"),
        (SHIFT, Key::ArrowRight, "a[b]c", "a[bc]"),
        (SHIFT, Key::ArrowDown, "a|bc\nabc", "a[bc\na]bc"),
        (SHIFT, Key::End, "a|bc", "a[bc]"),
        (SHIFT | CTRL, Key::ArrowRight, "|one two", "[one] two"),
        (SHIFT | CTRL, Key::End, "a|b\nc", "a[b\nc]"),
    ] {
        let mut harness = opened_at(before);
        press(&mut harness, modifiers, key);
        assert_shows(&harness, after, &format!("{key:?} in {before:?}"));
    }
}

#[test]
fn the_keys_edit_the_text() {
    for (modifiers, key, before, after) in [
        (NONE, Key::Backspace, "ab|c", "a|c"),
        (NONE, Key::Delete, "a|bc", "a|c"),
        (NONE, Key::Backspace, "a[bc]d", "a|d"),
        (CTRL, Key::Backspace, "one two|", "one |"),
        (CTRL, Key::Delete, "|one two", "| two"),
        (CTRL | SHIFT, Key::K, "one\nt|wo\nthree", "one\n|three"),
        (NONE, Key::Enter, "  if x:|", "  if x:\n  |"),
        (NONE, Key::Enter, " |  x", " \n |  x"),
        (NONE, Key::Tab, "|x", "    |x"),
        (SHIFT, Key::Tab, "    |x", "|x"),
        (ALT, Key::ArrowUp, "a\nb|", "b|\na"),
        (ALT, Key::ArrowDown, "|a\nb", "b\n|a"),
        (CTRL, Key::Slash, "a|b", "# a|b"),
    ] {
        let mut harness = opened_at(before);
        press(&mut harness, modifiers, key);
        assert_shows(&harness, after, &format!("{key:?} in {before:?}"));
        assert!(!harness.state().changed.is_empty(), "{key:?} said the change");
    }
}

#[test]
fn what_is_undone_is_redone_by_either_key() {
    for (modifiers, key) in [(CTRL, Key::Y), (CTRL | SHIFT, Key::Z)] {
        let mut harness = opened_at("ab|");
        press(&mut harness, NONE, Key::Backspace);
        press(&mut harness, CTRL, Key::Z);
        assert_eq!(text(&harness), "ab");
        press(&mut harness, modifiers, key);
        assert_eq!(text(&harness), "a", "{key:?}");
    }
}

#[test]
fn up_and_down_keep_the_column_across_a_short_line() {
    let mut harness = opened_at("abcde|f\nab\nabcdef");
    press(&mut harness, NONE, Key::ArrowDown);
    assert_shows(&harness, "abcdef\nab|\nabcdef", "the short line's end");
    press(&mut harness, NONE, Key::ArrowDown);
    assert_shows(&harness, "abcdef\nab\nabcde|f", "back to its column");
}

/// The column is where the last move or the last edit left the caret, not where it once was.
#[test]
fn a_move_or_an_edit_between_two_lines_forgets_the_column() {
    for (key, lands) in [(Key::ArrowLeft, 8), (Key::End, 9), (Key::Backspace, 8)] {
        let mut harness = opened_at("abcde|f\nab\nabcdef");
        press(&mut harness, NONE, Key::ArrowDown);
        press(&mut harness, NONE, key);
        assert_eq!(caret(&harness), lands, "{key:?}");
        press(&mut harness, NONE, Key::ArrowDown);
        let line = harness.state().editor.buffer.line_start(2);
        let column = lands - 7;
        assert_eq!(caret(&harness) - line, column, "{key:?}");
    }
}

#[test]
fn a_page_goes_as_far_as_the_text_shown() {
    let lines: Vec<String> = (0..200).map(|n| format!("line {n}")).collect();
    let mut harness = opened_at(&format!("|{}", lines.join("\n")));
    let page = harness.state().editor.visible_lines().len();
    let line = |harness: &Harness<'_, Screen>| harness.state().editor.buffer.line_of(caret(harness));
    press(&mut harness, NONE, Key::PageDown);
    let down = line(&harness);
    assert!(down + 3 > page && down <= page, "{down} of {page}");

    press(&mut harness, NONE, Key::PageUp);
    assert_eq!(line(&harness), 0);
    press(&mut harness, SHIFT, Key::PageDown);
    assert!(!harness.state().editor.buffer.selection().is_empty());
}

/// Keys that one frame hands over, as a slow one does.
fn pressed_together(harness: &mut Harness<'_, Screen>, keys: [Key; 2]) {
    let events =
        keys.map(|key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: NONE });
    harness.input_mut().events.extend(events);
    harness.run();
}

/// An arrow reads the lines as the key before it left them.
#[test]
fn an_arrow_follows_an_edit_of_the_same_frame() {
    for (before, edit, arrow, after) in [
        ("a\nb\n|c", Key::Backspace, Key::ArrowDown, "a\nbc|"),
        ("[a\nb\nc]", Key::Delete, Key::PageDown, "|"),
        ("ab|c", Key::Enter, Key::ArrowUp, "|ab\nc"),
    ] {
        let mut harness = opened_at(before);
        pressed_together(&mut harness, [edit, arrow]);
        assert_shows(&harness, after, "both keys, in their order");
    }
}

/// Cut short, a long line has fewer stretches than the last frame drew.
#[test]
fn a_page_down_follows_a_long_line_cut_short_in_the_same_frame() {
    let mut harness = screen(&one_line(9_000));
    harness.state_mut().wrap = true;
    focus(&mut harness);
    select(&mut harness, 100, 9_000);
    pressed_together(&mut harness, [Key::Delete, Key::PageDown]);
    assert_eq!(caret(&harness), 100);
}

/// Ctrl+Z is the text's and Ctrl+S the window's (D14).
#[test]
fn a_key_the_text_takes_is_not_left_to_the_window() {
    let mut harness = opened_at("ab|");
    for (modifiers, key, left) in [
        (CTRL, Key::Z, false),
        (NONE, Key::ArrowLeft, false),
        (NONE, Key::Tab, false),
        (CTRL, Key::Slash, false),
        (CTRL, Key::S, true),
        (CTRL, Key::Enter, true),
        (CTRL, Key::ArrowDown, true),
        (ALT, Key::ArrowLeft, true),
        (CTRL, Key::K, true),
    ] {
        harness.state_mut().left.clear();
        press(&mut harness, modifiers, key);
        assert_eq!(harness.state().left.contains(&key), left, "{modifiers:?} {key:?}");
    }
}

#[test]
fn with_no_comment_to_put_ctrl_slash_is_left_to_the_window() {
    let mut harness = opened_at("ab|");
    harness.state_mut().comment = None;
    press(&mut harness, CTRL, Key::Slash);

    assert_eq!(text(&harness), "ab");
    assert!(harness.state().left.contains(&Key::Slash));
}

/// Not the next control: the focus stays in the text.
#[test]
fn tab_keeps_the_focus_in_the_text() {
    let mut harness = opened_at("|x");
    press(&mut harness, NONE, Key::Tab);

    let code = harness.get_by(|node| node.author_id() == Some("code"));
    assert!(code.is_focused());
}

#[test]
fn what_is_not_focused_takes_no_key() {
    let mut harness = screen("abc");
    harness.event(Event::Text("x".into()));
    press(&mut harness, NONE, Key::Delete);

    assert_eq!(text(&harness), "abc");
}

// The clipboard

/// What the frames of `event` put on the clipboard.
fn copied(harness: &mut Harness<'_, Screen>, event: Event) -> Option<String> {
    harness.event(event);
    harness.step();
    let commands = &harness.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

#[test]
fn a_copy_takes_what_is_selected_and_leaves_it() {
    let mut harness = opened_at("a[bc]d");
    assert_eq!(copied(&mut harness, Event::Copy).as_deref(), Some("bc"));
    assert_shows(&harness, "a[bc]d", "left");
}

#[test]
fn a_cut_takes_what_is_selected_out() {
    let mut harness = opened_at("x\na[bc]d");
    assert_eq!(copied(&mut harness, Event::Cut).as_deref(), Some("bc"));
    harness.run();
    assert_shows(&harness, "x\na|d", "out");
    assert_eq!(harness.state().changed, [1]);
}

/// The clipboard keeps what it holds.
#[test]
fn with_nothing_selected_there_is_nothing_to_copy_or_cut() {
    for event in [Event::Copy, Event::Cut] {
        let mut harness = opened_at("ab|c");
        assert_eq!(copied(&mut harness, event.clone()), None, "{event:?}");
        assert_eq!(text(&harness), "abc", "{event:?}");
    }
}

#[test]
fn a_paste_replaces_what_is_selected() {
    let mut harness = opened_at("a[bc]d");
    harness.event(Event::Paste("X\nY".into()));
    harness.run();

    assert_shows(&harness, "aX\nY|d", "pasted");
}

// The input method

fn ime(harness: &mut Harness<'_, Screen>, event: ImeEvent) {
    harness.event(Event::Ime(event));
    harness.run();
}

fn preedit(words: &str) -> ImeEvent {
    ImeEvent::Preedit { text: words.into(), active_range_chars: None }
}

#[test]
fn a_composition_is_drawn_and_only_its_commit_is_typed() {
    let mut harness = opened_at("|");
    ime(&mut harness, preedit("e"));
    assert_eq!(text(&harness), "");
    assert!(crate::testing::painted(&harness).contains(&"e".to_owned()));

    ime(&mut harness, ImeEvent::Commit("ê".into()));
    assert_eq!(text(&harness), "ê");
    assert!(harness.state().editor.preedit.is_empty());
}

#[test]
fn a_composition_given_up_types_nothing() {
    let mut harness = opened_at("|");
    ime(&mut harness, preedit("e"));
    ime(&mut harness, preedit(""));
    assert!(harness.state().editor.preedit.is_empty());

    ime(&mut harness, ImeEvent::Commit(String::new()));
    assert!(text(&harness).is_empty() && harness.state().changed.is_empty());
}

#[test]
fn the_input_method_takes_out_what_is_around_the_caret() {
    for (before_chars, after_chars, after) in [(1, 0, "a|cd"), (0, 1, "ab|d"), (2, 1, "|d"), (9, 9, "|")] {
        let mut harness = opened_at("ab|cd");
        ime(&mut harness, ImeEvent::DeleteSurrounding { before_chars, after_chars });
        assert_shows(&harness, after, &format!("{before_chars} and {after_chars}"));
    }
}

// The pointer

fn pointer(harness: &mut Harness<'_, Screen>, at: egui::Pos2, pressed: bool, modifiers: Modifiers) {
    harness.event(Event::PointerMoved(at));
    harness.event(Event::ModifiersChanged(modifiers));
    harness.event(Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers });
    harness.run();
}

fn click(harness: &mut Harness<'_, Screen>, at: egui::Pos2, modifiers: Modifiers) {
    pointer(harness, at, true, modifiers);
    pointer(harness, at, false, modifiers);
    harness.event(Event::ModifiersChanged(NONE));
}

#[test]
fn a_press_puts_the_caret_on_the_nearer_side_of_the_character() {
    for (part, at) in [(0.2, 2), (0.8, 3)] {
        let mut harness = screen("abcdef");
        harness.run();
        let pointed = point(&harness, "abcdef", 2, part);
        click(&mut harness, pointed, NONE);
        assert_eq!(caret(&harness), at, "{part}");
        assert!(harness.state().editor.buffer.selection().is_empty());
    }
}

/// Pressed and let go in one frame, as a touchpad's tap comes.
#[test]
fn a_tap_puts_the_caret_and_gives_the_text_the_keys() {
    let mut harness = screen("abc\ndef");
    harness.run();
    let at = point(&harness, "def", 2, 0.1);
    harness.event(Event::PointerMoved(at));
    harness.run();
    let button = egui::PointerButton::Primary;
    let tap = [true, false].map(|pressed| Event::PointerButton { pos: at, button, pressed, modifiers: NONE });
    harness.input_mut().events.extend(tap);
    harness.run();
    harness.input_mut().events.push(Event::Text("x".to_owned()));
    harness.run();

    assert_shows(&harness, "abc\ndex|f", "typed where it was tapped");
}

#[test]
fn a_press_with_shift_stretches_the_selection_to_it() {
    let mut harness = opened_at("a|bcdef");
    let pointed = point(&harness, "abcdef", 4, 0.1);
    click(&mut harness, pointed, SHIFT);

    assert_shows(&harness, "a[bcd]ef", "stretched");
}

#[test]
fn a_drag_selects_from_where_it_was_pressed() {
    let mut harness = screen("abcdef\nsecond");
    harness.run();
    let from = point(&harness, "abcdef", 1, 0.1);
    let to = point(&harness, "second", 3, 0.1);
    pointer(&mut harness, from, true, NONE);
    harness.event(Event::PointerMoved(to));
    harness.run();
    pointer(&mut harness, to, false, NONE);

    assert_shows(&harness, "a[bcdef\nsec]ond", "dragged");
}

/// Below the last line is the end of it, above the text its start.
#[test]
fn a_press_under_the_text_is_on_its_last_line() {
    let mut harness = screen("abc\ndef");
    harness.run();
    click(&mut harness, egui::pos2(300.0, 250.0), NONE);

    assert_eq!(caret(&harness), 7);
}

// The menu

fn menu_of(harness: &mut Harness<'_, Screen>) {
    let code = harness.get_by(|node| node.author_id() == Some("code"));
    code.click_secondary();
    harness.run();
}

fn choose(harness: &mut Harness<'_, Screen>, entry: &str) {
    harness.get_by(|node| node.author_id() == Some(entry)).click();
    harness.step();
    harness.step();
}

fn offered(harness: &Harness<'_, Screen>) -> Vec<String> {
    harness
        .query_all_by(|node| node.author_id().is_some_and(|id| id.starts_with("editor-menu-")))
        .filter_map(|node| node.accesskit_node().author_id().map(str::to_owned))
        .collect()
}

#[test]
fn the_menu_offers_what_the_text_takes() {
    let mut harness = screen("abc");
    menu_of(&mut harness);
    assert_eq!(
        offered(&harness),
        ["editor-menu-cut", "editor-menu-copy", "editor-menu-paste", "editor-menu-select-all"]
    );
}

#[test]
fn the_menu_copies_and_cuts_what_is_selected() {
    for (entry, after) in [("editor-menu-copy", "a[bc]d"), ("editor-menu-cut", "a|d")] {
        let mut harness = opened_at("a[bc]d");
        menu_of(&mut harness);
        choose(&mut harness, entry);
        harness.run();
        assert_shows(&harness, after, entry);
    }
}

#[test]
fn the_menu_asks_the_window_for_what_to_paste() {
    let mut harness = opened_at("ab|");
    menu_of(&mut harness);
    harness.get_by(|node| node.author_id() == Some("editor-menu-paste")).click();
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
}

#[test]
fn the_menu_selects_the_whole_text_and_gives_it_the_keys_back() {
    let mut harness = screen("one two");
    menu_of(&mut harness);
    choose(&mut harness, "editor-menu-select-all");
    harness.run();

    assert_eq!(harness.state().editor.buffer.selected_text(), "one two");
    let code = harness.get_by(|node| node.author_id() == Some("code"));
    assert!(code.is_focused());
}

#[test]
fn a_focused_editor_asks_for_the_input_method_at_its_caret() {
    let mut harness = screen("abc");
    focus(&mut harness);
    let ime = harness.output().platform_output.ime;
    assert!(ime.is_some());
}

#[test]
fn a_long_text_lays_out_only_what_is_on_screen() {
    let lines: Vec<String> = (0..20_000).map(|n| format!("line {n} = {n};")).collect();
    let mut harness = screen(&lines.join("\n"));
    focus(&mut harness);
    press(&mut harness, Modifiers::COMMAND, Key::End);
    harness.get_by(|node| node.author_id() == Some("code")).type_text("!");
    harness.run();
    assert!(text(&harness).ends_with("line 19999 = 19999;!"));
    assert_eq!(harness.state().changed, [19_999]);
}

/// The digits, over and over on one line: each `char` says where it stands.
fn one_line(length: usize) -> String {
    "0123456789".repeat(length / 10)
}

/// How many `char`s of the text were laid out.
fn painted(harness: &Harness<'_, Screen>) -> usize {
    let shapes = harness.output().shapes.iter();
    let texts = shapes.filter_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) => Some(text.galley.text().chars().count()),
        _ => None,
    });
    texts.sum()
}

/// A minified file is one line: whole, it was laid out again at each frame.
#[test]
fn a_very_long_line_is_laid_out_where_it_shows_alone() {
    for wrap in [false, true] {
        let mut harness = screen(&one_line(100_000));
        harness.state_mut().wrap = wrap;
        focus(&mut harness);
        assert!(painted(&harness) < 40_000, "wrap {wrap}: {}", painted(&harness));

        press(&mut harness, CTRL, Key::End);
        harness.get_by(|node| node.author_id() == Some("code")).type_text("!");
        harness.run();

        assert!(text(&harness).ends_with("89!"));
        assert_eq!(caret(&harness), 100_001);
        assert!(painted(&harness) < 40_000, "wrap {wrap}, at the end: {}", painted(&harness));
    }
}

/// Where the line is cut, and on either side of it: a press on the caret leaves it there, and a
/// key goes on from it as anywhere else.
#[test]
fn the_caret_crosses_a_cut_in_a_long_line_as_any_two_characters() {
    for wrap in [false, true] {
        let mut harness = screen(&one_line(5_000));
        harness.state_mut().wrap = wrap;
        focus(&mut harness);
        for at in [1_999, 2_000, 2_001, 3_999, 4_000, 5_000] {
            harness.state_mut().editor.select(at..at);
            harness.run();
            let drawn = harness.output().platform_output.ime.unwrap().cursor_rect;
            click(&mut harness, drawn.center(), NONE);
            assert_eq!(caret(&harness), at, "wrap {wrap}");
        }
        select(&mut harness, 2_001, 2_001);
        for (key, at) in [(Key::ArrowLeft, 2_000), (Key::ArrowLeft, 1_999), (Key::ArrowRight, 2_000)] {
            press(&mut harness, NONE, key);
            assert_eq!(caret(&harness), at, "wrap {wrap}, {key:?}");
        }
        select(&mut harness, 2_003, 2_003);
        press(&mut harness, NONE, Key::ArrowUp);
        assert!(caret(&harness) < 2_000);
        press(&mut harness, NONE, Key::ArrowDown);
        assert_eq!(caret(&harness), 2_003, "wrap {wrap}: down again, at the same place");
    }
}

/// A line's own end alone is lit past its last character.
#[test]
fn a_long_line_selected_whole_is_lit_on_each_of_its_stretches() {
    let mut harness = screen(&format!("{}\nend", one_line(4_000)));
    focus(&mut harness);
    press(&mut harness, CTRL, Key::A);
    let fill = harness.ctx.global_style().visuals.selection.bg_fill;
    let lit = |harness: &Harness<'_, Screen>| -> Vec<f32> {
        let shapes = harness.output().shapes.iter();
        let rects = shapes.filter_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) if rect.fill == fill => Some(rect.rect.width()),
            _ => None,
        });
        rects.collect()
    };
    let widths = lit(&harness);

    assert_eq!(widths.len(), 3, "two stretches, and the last line");
    assert!(widths[1] > widths[0], "{widths:?}");
}

#[test]
fn wrapped_rows_hang_under_their_line_s_indent() {
    let long = format!("    {}", "word ".repeat(60));
    let mut harness = screen(&long);
    harness.state_mut().wrap = true;
    harness.run();
    let ctx = harness.ctx.clone();
    let frame = geometry::Frame {
        font: FontId::new(font::READING, FontFamily::Monospace),
        row_height: 16.0,
        char_width: 8.0,
        wrap: Some(300.0),
        text_left: 0.0,
        top: 0.0,
    };
    let mut galley = None;
    let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
        galley = Some(geometry::galley(ui, &harness.state().editor.buffer, (0, 0), &frame, None));
    });
    let galley = galley.unwrap();
    assert!(galley.rows.len() > 1);
    let first = galley.rows[0].pos.x;
    assert!((galley.rows[1].pos.x - first - 6.0 * 8.0).abs() < 0.5);
}

/// The budgets, measured by hand: `cargo test -p ui --release budgets -- --ignored
/// --nocapture`. A frame is egui's pass, without painting.
#[test]
#[ignore = "a measure, not a check"]
fn budgets() {
    let source: String = (0..)
        .map(|n| format!("export function f{n}(a: number, b: string) {{ return a + b.length; }}\n"))
        .take(14_000)
        .collect();
    for size in [100 * 1024, 1024 * 1024] {
        let mut text = source.repeat(size / source.len() + 1);
        text.truncate(size);
        let opened = std::time::Instant::now();
        let mut harness = screen(&text);
        harness.run();
        println!("{size} bytes: opened in {:?}", opened.elapsed());
        focus(&mut harness);
        harness.state_mut().editor.buffer.move_to(text.len() / 2, false);
        harness.run();
        let mut frames = Vec::new();
        for _ in 0..50 {
            harness.event(Event::Text("x".into()));
            let started = std::time::Instant::now();
            harness.step();
            frames.push(started.elapsed());
        }
        frames.sort();
        println!("{size} bytes: typing p50 {:?}, p95 {:?}", frames[25], frames[47]);
    }
}

#[test]
fn a_wrapped_line_selected_whole_is_lit_on_each_of_its_rows() {
    let text = "one two three four five six seven eight nine ten eleven twelve".to_owned();
    let length = text.chars().count();
    let ctx = egui::Context::default();
    let mut laid = None;
    let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
        let body = egui::FontId::proportional(font::BODY);
        let galley = ctx.fonts_mut(|fonts| fonts.layout(text.clone(), body, egui::Color32::WHITE, 120.0));
        laid = Some(galley);
    });
    output.textures_delta.clear();
    let galley = laid.unwrap();
    assert!(galley.rows.len() >= 3, "wrapped: {} rows", galley.rows.len());

    let rects = selection_rects(&galley, 0..length, false, 4.0);

    assert_eq!(rects.len(), galley.rows.len());
    for (row, rect) in galley.rows.iter().zip(&rects) {
        assert!(rect.width() > 1.0, "{rect:?}");
        assert!((rect.left() - row.rect().left()).abs() < 0.5, "from its own start: {rect:?}");
        assert!((rect.center().y - row.rect().center().y).abs() < 0.5);
    }
}

/// Where the character at `at` of a line is drawn, `part` of its width along.
fn point(harness: &Harness<'_, Screen>, line: &str, at: usize, part: f32) -> egui::Pos2 {
    let found = harness.output().shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(text) if text.galley.text() == line => {
            let side = |at| text.galley.pos_from_cursor(CCursor::new(at)).center();
            let across = side(at).lerp(side(at + 1), part);
            Some(text.pos + across.to_vec2())
        }
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{line:?} is painted"))
}

/// The bench gives each release a frame of its own, a quarter of a second: egui's delay between
/// two clicks is stretched to count them as one gesture.
fn clicks(harness: &mut Harness<'_, Screen>, at: egui::Pos2, count: usize) {
    harness
        .ctx
        .options_mut(|options| options.input_options.max_double_click_delay = 0.7);
    // A second of frames first: no click before this gesture counts in it.
    for _ in 0..4 {
        harness.step();
    }
    harness.event(Event::PointerMoved(at));
    harness.step();
    for _ in 0..count {
        for pressed in [true, false] {
            harness.event(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
    }
    harness.run();
}

#[test]
fn a_double_click_takes_the_word_under_the_pointer() {
    for (at, part, word) in [
        (5, 0.5, "beta"),
        (4, 0.2, "beta"),
        (4, 0.8, "beta"),
        (7, 0.8, "beta"),
        (0, 0.2, "foo"),
        (3, 0.5, " "),
        (8, 0.5, "+="),
        (10, 0.8, "1"),
    ] {
        let mut harness = screen("line\nfoo beta+=1");
        harness.run();
        let pointed = point(&harness, "foo beta+=1", at, part);
        clicks(&mut harness, pointed, 2);
        assert_eq!(harness.state().editor.buffer.selected_text(), word, "{at} {part}");
    }
}

#[test]
fn a_triple_click_takes_the_line() {
    for (line, taken) in [("one", "one\n"), ("two", "two")] {
        let mut harness = screen("one\ntwo");
        harness.run();
        let pointed = point(&harness, line, 1, 0.5);
        clicks(&mut harness, pointed, 3);
        assert_eq!(harness.state().editor.buffer.selected_text(), taken);
    }
}
