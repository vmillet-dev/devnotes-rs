use super::*;

fn typed(buffer: &mut Buffer, text: &str) {
    for c in text.chars() {
        buffer.insert(&c.to_string());
    }
}

fn at(text: &str, caret: usize) -> Buffer {
    let mut buffer = Buffer::new(text);
    buffer.select(Selection::caret(caret));
    buffer
}

fn over(text: &str, anchor: usize, head: usize) -> Buffer {
    let mut buffer = Buffer::new(text);
    buffer.select(Selection { anchor, head });
    buffer
}

fn query(search: &str, replace: &str) -> Query {
    Query { search: search.into(), replace: replace.into(), ..Query::default() }
}

fn selected(buffer: &Buffer) -> (usize, usize) {
    (buffer.selection().anchor, buffer.selection().head)
}

// ── Undo ──

#[test]
fn a_word_typed_is_undone_in_one_step_and_the_next_word_in_another() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "SELECT 1");

    buffer.undo();
    assert_eq!(buffer.text(), "SELECT");
    buffer.undo();
    assert_eq!(buffer.text(), "");
}

#[test]
fn what_was_undone_is_redone_with_its_selection() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "SELECT 1");
    buffer.undo();
    buffer.undo();

    buffer.redo();
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("SELECT", (6, 6)));
    buffer.redo();
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("SELECT 1", (8, 8)));
    assert!(buffer.redo().is_none());
}

#[test]
fn spaces_typed_in_a_row_are_one_step_with_the_word_they_start() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "a   b");

    buffer.undo();

    assert_eq!(buffer.text(), "a");
}

#[test]
fn a_line_typed_starts_a_step_of_its_own() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "ab\ncd");

    buffer.undo();

    assert_eq!(buffer.text(), "ab");
}

#[test]
fn typing_after_the_caret_moved_starts_a_step_of_its_own() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "ab");
    buffer.move_to(2, false);
    typed(&mut buffer, "x");

    buffer.undo();
    assert_eq!(buffer.text(), "ab");
}

#[test]
fn typing_after_an_undo_starts_a_step_of_its_own() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "a b");
    buffer.undo();
    typed(&mut buffer, "c");

    buffer.undo();
    assert_eq!(buffer.text(), "a");
}

#[test]
fn a_new_edit_drops_what_could_be_redone() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "a");
    buffer.undo();
    typed(&mut buffer, "b");

    assert!(buffer.redo().is_none());
    assert_eq!(buffer.text(), "b");
}

#[test]
fn letters_erased_one_after_the_other_are_one_step_either_way() {
    for (caret, direction) in [(5, Direction::Backward), (0, Direction::Forward)] {
        let mut buffer = at("hello", caret);
        for _ in 0..3 {
            buffer.delete(direction, Unit::Grapheme);
        }
        assert_eq!(buffer.len(), 2);

        buffer.undo();
        assert_eq!((buffer.text().as_str(), selected(&buffer)), ("hello", (caret, caret)));
    }
}

#[test]
fn letters_typed_then_erased_are_two_steps() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "ab");
    buffer.delete(Direction::Backward, Unit::Grapheme);

    buffer.undo();
    assert_eq!(buffer.text(), "ab");
}

#[test]
fn a_paste_is_a_step_of_its_own() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "a");
    buffer.insert("pasted");
    typed(&mut buffer, "b");

    buffer.undo();
    assert_eq!(buffer.text(), "apasted");
    buffer.undo();
    assert_eq!(buffer.text(), "a");
}

#[test]
fn only_so_many_steps_are_kept_the_oldest_going_first() {
    let mut buffer = Buffer::new("");
    for _ in 0..502 {
        buffer.insert("ab");
    }

    let undone = std::iter::from_fn(|| buffer.undo()).count();

    assert_eq!((undone, buffer.text().as_str()), (500, "abab"));
}

#[test]
fn nothing_to_undo_is_no_edit() {
    assert!(Buffer::new("a").undo().is_none());
}

// ── The selection ──

#[test]
fn a_selection_stays_within_the_text() {
    assert_eq!(selected(&over("abc", 9, 1)), (3, 1));
    assert_eq!(over("abc", 9, 1).selected_text(), "bc");
}

#[test]
fn the_caret_moved_keeps_its_anchor_only_when_it_extends() {
    let mut buffer = over("abcdef", 1, 2);

    buffer.move_to(4, true);
    assert_eq!(selected(&buffer), (1, 4));
    buffer.move_to(5, false);
    assert_eq!(selected(&buffer), (5, 5));
    buffer.select_all();
    assert_eq!(selected(&buffer), (0, 6));
}

#[test]
fn what_is_typed_takes_the_place_of_the_selection() {
    let mut buffer = over("abcd", 3, 1);

    buffer.insert("é!");

    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("aé!d", (3, 3)));
    buffer.undo();
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("abcd", (3, 1)));
}

// ── Lines ──

#[test]
fn lines_are_counted_as_an_editor_does() {
    let buffer = Buffer::new("a\r\nbé\n");

    assert_eq!(buffer.line_count(), 3);
    assert_eq!([buffer.line(0), buffer.line(1), buffer.line(2)], ["a", "bé", ""]);
    assert_eq!([0, 1, 2].map(|line| buffer.line_start(line)), [0, 3, 6]);
    assert_eq!([0, 1, 2].map(|line| buffer.line_end(line)), [1, 5, 6]);
    assert_eq!(
        [0, 1, 2].map(|line| buffer.line_len(line)),
        [0, 1, 2].map(|at| buffer.line(at).chars().count())
    );
    assert_eq!([0, 3, 5, 6, 99].map(|at| buffer.line_of(at)), [0, 1, 1, 2, 2]);
    assert!(Buffer::new("").is_empty() && !buffer.is_empty());
}

#[test]
fn an_edit_its_undo_and_its_redo_say_the_first_line_they_touched() {
    let mut buffer = at("a\nb\nc", 4);

    assert_eq!(buffer.insert("!").first_line, 2);
    assert_eq!(buffer.undo().unwrap().first_line, 2);
    assert_eq!(buffer.redo().unwrap().first_line, 2);
    assert_eq!(buffer.replace_all(&query("b", "x")).1.unwrap().first_line, 1);
    assert_eq!(buffer.undo().unwrap().first_line, 1);
}

// ── Moving by a unit ──

/// `é` as `e` and a combining accent, a family of joined emoji, `\r\n`: one each.
#[test]
fn a_step_by_grapheme_never_stops_inside_one() {
    for (text, bounds) in [
        ("ab", vec![0, 1, 2]),
        ("e\u{301}x", vec![0, 2, 3]),
        ("👩‍👩‍👧!", vec![0, 5, 6]),
        ("a\r\nb", vec![0, 1, 3, 4]),
        ("\n\n", vec![0, 1, 2]),
    ] {
        let buffer = Buffer::new(text);
        for pair in bounds.windows(2) {
            assert_eq!(buffer.step(pair[0], Direction::Forward, Unit::Grapheme), pair[1], "{text:?}");
            assert_eq!(buffer.step(pair[1], Direction::Backward, Unit::Grapheme), pair[0], "{text:?}");
        }
        let end = *bounds.last().unwrap();
        assert_eq!(buffer.step(end, Direction::Forward, Unit::Grapheme), end);
        assert_eq!(buffer.step(0, Direction::Backward, Unit::Grapheme), 0);
    }
}

/// Over the spaces, then over one run of word characters or of punctuation.
#[test]
fn a_step_by_word_goes_over_one_run() {
    let text = "let  user_id=(1)";
    let forward = [(0, 3), (3, 12), (12, 14), (14, 15), (15, 16), (16, 16)];
    let backward = [(16, 15), (15, 14), (14, 12), (12, 5), (5, 0), (0, 0)];
    let buffer = Buffer::new(text);

    for (from, to) in forward {
        assert_eq!(buffer.step(from, Direction::Forward, Unit::Word), to, "from {from}");
    }
    for (from, to) in backward {
        assert_eq!(buffer.step(from, Direction::Backward, Unit::Word), to, "from {from}");
    }
}

#[test]
fn a_step_by_word_goes_past_a_line_ending_whole() {
    for ending in ["\n", "\r\n"] {
        let text = format!("ab  {ending}  cd");
        let buffer = Buffer::new(&text);
        let after = 4 + ending.len();

        assert_eq!(buffer.step(2, Direction::Forward, Unit::Word), 4);
        assert_eq!(buffer.step(4, Direction::Forward, Unit::Word), after);
        assert_eq!(buffer.step(after + 2, Direction::Backward, Unit::Word), after);
        assert_eq!(buffer.step(after, Direction::Backward, Unit::Word), 4);
    }
}

#[test]
fn a_step_by_line_goes_to_its_ends() {
    let buffer = Buffer::new("a\nbcd\r\ne");

    assert_eq!(buffer.step(3, Direction::Backward, Unit::Line), 2);
    assert_eq!(buffer.step(3, Direction::Forward, Unit::Line), 5);
}

// ── Deleting ──

#[test]
fn a_deletion_takes_a_grapheme_a_word_or_a_line() {
    for (text, caret, direction, unit, left) in [
        ("cafe\u{301}", 5, Direction::Backward, Unit::Grapheme, "caf"),
        ("a\r\nb", 3, Direction::Backward, Unit::Grapheme, "ab"),
        ("a\r\nb", 1, Direction::Forward, Unit::Grapheme, "ab"),
        ("let user_id = 1", 11, Direction::Backward, Unit::Word, "let  = 1"),
        ("let  x", 3, Direction::Forward, Unit::Word, "let"),
        ("a\nb\nc", 2, Direction::Forward, Unit::Line, "a\nc"),
        ("a\nb\nc", 2, Direction::Backward, Unit::Line, "a\nc"),
        ("a\nb", 3, Direction::Forward, Unit::Line, "a\n"),
    ] {
        let mut buffer = at(text, caret);
        assert!(buffer.delete(direction, unit).is_some());
        assert_eq!(buffer.text(), left, "{text:?}");
    }
}

#[test]
fn a_selection_is_deleted_whole_whatever_the_unit() {
    for unit in [Unit::Grapheme, Unit::Word, Unit::Line] {
        let mut buffer = over("abcd", 3, 1);
        buffer.delete(Direction::Forward, unit);
        assert_eq!((buffer.text().as_str(), selected(&buffer)), ("ad", (1, 1)));
    }
}

#[test]
fn nothing_to_delete_is_no_edit() {
    assert!(at("a", 0).delete(Direction::Backward, Unit::Grapheme).is_none());
    assert!(at("a", 1).delete(Direction::Forward, Unit::Word).is_none());
    assert!(at("", 0).delete(Direction::Forward, Unit::Line).is_none());
}

// ── Moving lines, commenting, indenting ──

#[test]
fn lines_move_up_and_down_with_the_caret() {
    let mut buffer = at("a\nbcd\nc", 3);

    assert_eq!(buffer.move_lines(Direction::Backward).unwrap().first_line, 0);
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("bcd\na\nc", (1, 1)));
    buffer.move_lines(Direction::Forward);
    buffer.move_lines(Direction::Forward);
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("a\nc\nbcd", (5, 5)));
}

#[test]
fn the_first_line_does_not_move_up_nor_the_last_down() {
    assert!(at("a\nb", 0).move_lines(Direction::Backward).is_none());
    assert!(at("a\nb", 3).move_lines(Direction::Forward).is_none());
}

/// A selection ending at the start of a line leaves that line where it is.
#[test]
fn every_line_a_selection_touches_moves() {
    let mut buffer = over("a\nb\nc\nd", 2, 6);

    buffer.move_lines(Direction::Forward);
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("a\nd\nb\nc", (4, 7)));
    buffer.move_lines(Direction::Backward);
    buffer.move_lines(Direction::Backward);
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("b\nc\na\nd", (0, 3)));
}

/// Its line ending selected with it, a line moved onto the last left the selection past the end of
/// the text, and the next letter typed panicked.
#[test]
fn a_line_selected_whole_and_moved_onto_the_last_keeps_its_selection_in_the_text() {
    for (text, line, moved, after) in
        [("a\nbc", 2, "bc\na", (3, 4)), ("a\r\nbc", 3, "bc\r\na", (4, 5)), ("a\n", 2, "\na", (1, 2))]
    {
        let mut buffer = over(text, 0, line);

        buffer.move_lines(Direction::Forward);
        assert_eq!((buffer.text().as_str(), selected(&buffer)), (moved, after));

        buffer.insert("x");
        assert_eq!(buffer.text(), format!("{}x", &moved[..moved.len() - 1]));
        buffer.undo();
        buffer.undo();
        assert_eq!((buffer.text().as_str(), selected(&buffer)), (text, (0, line)));
    }
}

/// Joined with `\n` alone, they left the text with both endings and the caret one character off.
#[test]
fn lines_moved_in_a_crlf_text_keep_their_endings() {
    let mut buffer = at("a\r\nbc\r\nd", 4);

    buffer.move_lines(Direction::Backward);
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("bc\r\na\r\nd", (1, 1)));

    buffer.move_lines(Direction::Forward);
    buffer.move_lines(Direction::Forward);
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("a\r\nd\r\nbc", (7, 7)));
}

fn commented(text: &str, anchor: usize, head: usize) -> (String, (usize, usize)) {
    let mut buffer = over(text, anchor, head);
    buffer.toggle_comment("//");
    (buffer.text(), selected(&buffer))
}

#[test]
fn a_comment_goes_before_every_line_selected_and_not_before_a_blank_one() {
    assert_eq!(commented("a\n  b\n\n \nc", 0, 10), ("// a\n  // b\n\n \n// c".to_string(), (0, 19)));
}

#[test]
fn a_comment_comes_off_only_when_every_line_has_it() {
    assert_eq!(commented("// a\n  //b\n\n// c", 0, 16).0, "a\n  b\n\nc");
    assert_eq!(commented("// a\nb", 0, 6).0, "// // a\n// b");
}

#[test]
fn a_comment_at_a_caret_takes_its_line_and_the_caret_follows_its_text() {
    for (before, at, after, then) in [
        (
            "a
bc
d",
            3,
            "a
// bc
d",
            6,
        ),
        (
            "a
// bc
d",
            6,
            "a
bc
d",
            3,
        ),
        (
            "a
// bc
d",
            7,
            "a
bc
d",
            4,
        ),
        ("// a", 4, "a", 1),
        ("//a", 3, "a", 1),
        ("  ab", 2, "  // ab", 2),
        ("  ab", 1, "  // ab", 1),
        ("  ab", 4, "  // ab", 7),
        ("  // ab", 4, "  ab", 2),
        ("  ", 2, "  ", 2),
    ] {
        let expected = (after.to_string(), (then, then));
        assert_eq!(commented(before, at, at), expected, "{before:?} at {at}");
    }
}

#[test]
fn a_comment_leaves_the_line_a_selection_ends_at_the_start_of() {
    assert_eq!(commented("a\nb\nc", 0, 2), ("// a\nb\nc".to_string(), (0, 4)));
}

#[test]
fn tab_and_shift_tab_are_one_step_each() {
    let mut buffer = Buffer::new("a\nb");
    buffer.select_all();

    buffer.indent("  ");
    assert_eq!(buffer.text(), "  a\n  b");
    assert!(buffer.outdent("  ").is_some());
    assert_eq!(buffer.text(), "a\nb");
    assert!(buffer.outdent("  ").is_none());
    buffer.undo();
    assert_eq!(buffer.text(), "  a\n  b");
}

// ── Searching and replacing ──

#[test]
fn a_search_is_counted_with_the_match_the_selection_is_on() {
    let mut buffer = over("id x id x id", 5, 7);

    let on = buffer.count(&query("id", ""));
    assert_eq!((on.total, on.current, on.capped), (3, Some(2), false));
    buffer.move_to(6, false);
    assert_eq!(buffer.count(&query("id", "")).current, None);
}

#[test]
fn a_count_stops_at_its_cap() {
    let matches = |count: usize| Buffer::new(&"a ".repeat(count)).count(&query("a", ""));

    assert!(!matches(search::COUNT_CAP - 1).capped);
    let capped = matches(search::COUNT_CAP + 5);
    assert_eq!((capped.total, capped.capped), (search::COUNT_CAP, true));
}

#[test]
fn a_seek_selects_the_next_match_that_way_and_wraps_round() {
    use Direction::{Backward, Forward};
    let mut buffer = Buffer::new("id x id x id");
    for (from, direction, found) in [
        (4, Forward, 5..7),
        (5, Forward, 5..7),
        (11, Forward, 0..2),
        (7, Backward, 5..7),
        (6, Backward, 0..2),
        (0, Backward, 10..12),
    ] {
        assert!(buffer.seek(&query("id", ""), from, direction));
        assert_eq!(buffer.selection().range(), found, "from {from}");
    }
}

#[test]
fn a_seek_that_finds_nothing_leaves_the_selection() {
    let mut buffer = over("abc", 1, 2);

    assert!(!buffer.seek(&query("z", ""), 0, Direction::Forward));
    assert_eq!(selected(&buffer), (1, 2));
}

#[test]
fn replacing_one_selects_a_match_first_then_replaces_it_and_selects_the_next() {
    let mut buffer = at("a b a", 0);

    assert!(buffer.replace_one(&query("a", "xyz")).is_none());
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("a b a", (0, 1)));
    assert!(buffer.replace_one(&query("a", "xyz")).is_some());
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("xyz b a", (6, 7)));
}

/// The replacement holds what is searched: it is not replaced again.
#[test]
fn replacing_one_goes_past_what_it_wrote() {
    let mut buffer = over("a a", 0, 1);

    buffer.replace_one(&query("a", "aa"));

    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("aa a", (3, 4)));
}

#[test]
fn replacing_all_is_one_step_of_undo() {
    let mut buffer = at("é a b a", 7);

    let (count, _) = buffer.replace_all(&query("a", "xyz"));
    assert_eq!((count, buffer.text().as_str()), (2, "é xyz b xyz"));
    assert_eq!(selected(&buffer), (7, 7));
    buffer.undo();
    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("é a b a", (7, 7)));
    buffer.redo();
    assert_eq!(buffer.text(), "é xyz b xyz");
}

#[test]
fn replacing_all_keeps_the_caret_within_what_is_left() {
    let mut buffer = at("aaaa", 4);

    buffer.replace_all(&query("a", ""));

    assert_eq!((buffer.text().as_str(), selected(&buffer)), ("", (0, 0)));
}

#[test]
fn replacing_all_of_nothing_is_no_edit() {
    let mut buffer = Buffer::new("a");

    assert_eq!(buffer.replace_all(&query("z", "x")), (0, None));
    assert!(buffer.undo().is_none());
}

#[test]
fn a_regular_expression_s_groups_are_replaced_in_each_match() {
    let swap = Query { regexp: true, ..query(r"(\w+):(\d+)", "$2px $1") };
    let mut buffer = Buffer::new("a:1 b:22");

    buffer.replace_all(&swap);

    assert_eq!(buffer.text(), "1px a 22px b");
}

#[test]
fn a_letter_typed_over_a_selection_is_a_step_of_its_own() {
    let mut buffer = over("abc", 0, 2);
    typed(&mut buffer, "xy");

    buffer.undo();
    assert_eq!(buffer.text(), "xc");
    buffer.undo();
    assert_eq!(buffer.text(), "abc");
}

#[test]
fn a_line_typed_after_a_space_starts_a_step_of_its_own() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "a \nb");

    buffer.undo();
    assert_eq!(buffer.text(), "a ");
}

#[test]
fn what_was_redone_is_undone_again_and_typing_after_it_is_a_step_of_its_own() {
    let mut buffer = Buffer::new("");
    typed(&mut buffer, "a");
    buffer.undo();
    buffer.redo();
    typed(&mut buffer, "b");

    buffer.undo();
    assert_eq!(buffer.text(), "a");
    buffer.undo();
    assert_eq!(buffer.text(), "");
}

/// A carriage return alone is a space like another, for a word.
#[test]
fn a_step_by_word_goes_over_a_carriage_return_alone() {
    assert_eq!(Buffer::new("a\r b").step(1, Direction::Forward, Unit::Word), 4);
}

// ── Random sequences ──

/// Throws that are the same at each run: a sequence that fails, fails again.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % 1_000_003).unwrap() % sides
    }

    fn pick<T: Copy>(&mut self, among: &[T]) -> T {
        among[self.throw(among.len())]
    }
}

/// Whatever is asked, in whatever order, as a person's keys and clicks do: the selection stays in
/// the text, and what was done is undone to the text opened, then done again.
#[test]
fn any_sequence_of_edits_keeps_the_selection_in_the_text_and_undoes_to_its_start() {
    const TYPED: [&str; 10] = ["a", "\n", "\t", "  ", "word", "x y", "{{x}}", "// ", "(", "é"];
    for seed in 1..=4_000 {
        let mut dice = Dice(seed);
        let opened: String = (0..dice.throw(7)).map(|_| dice.pick(&TYPED)).collect();
        let mut buffer = Buffer::new(&opened);
        let mut asked = Vec::new();
        for _ in 0..dice.throw(12) {
            let way = dice.pick(&[Direction::Backward, Direction::Forward]);
            let unit = dice.pick(&[Unit::Grapheme, Unit::Word, Unit::Line]);
            let (anchor, head) = (dice.throw(buffer.len() + 1), dice.throw(buffer.len() + 1));
            let bit = dice.pick(&TYPED);
            let step = dice.throw(10);
            asked.push((step, way, unit, anchor, head, bit));
            match step {
                0 | 1 => drop(buffer.insert(bit)),
                2 => drop(buffer.delete(way, unit)),
                3 | 4 => buffer.select(Selection { anchor, head }),
                5 => drop(buffer.indent("  ")),
                6 => drop(buffer.outdent("  ")),
                7 => drop(buffer.move_lines(way)),
                8 => drop(buffer.toggle_comment("//")),
                _ => drop(buffer.undo()),
            }
            let Selection { anchor, head } = buffer.selection();
            assert!(anchor.max(head) <= buffer.len(), "{opened:?}, then {asked:?}");
        }
        let left = buffer.text();
        let mut steps = 0;
        while buffer.undo().is_some() {
            steps += 1;
        }
        assert_eq!(buffer.text(), opened, "{opened:?}, then {asked:?}, undone");
        for _ in 0..steps {
            buffer.redo();
        }
        assert_eq!(buffer.text(), left, "{opened:?}, then {asked:?}, undone and done again");
    }
}
