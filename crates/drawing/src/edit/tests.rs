use super::*;
use crate::scene::PathCommand;
use crate::text::tests::fonts;

fn editor() -> Editor {
    Editor::open("", Arc::new(fonts()))
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn drag(editor: &mut Editor, from: Point, to: Point) {
    editor.press(from, false);
    editor.drag(to);
    editor.release(to);
}

/// A rectangle from (100, 100) to (200, 160).
fn with_a_rectangle() -> Editor {
    let mut editor = editor();
    editor.set_tool(Tool::Rectangle);
    drag(&mut editor, at(100.0, 100.0), at(200.0, 160.0));
    editor
}

fn object(editor: &Editor, index: usize) -> &Object {
    &editor.drawing().objects[index]
}

#[test]
fn a_shape_covers_the_drag_is_selected_and_the_tool_goes_back() {
    let editor = with_a_rectangle();
    let shape = object(&editor, 0);

    assert_eq!(shape.kind(), Kind::Rect);
    assert_eq!(shape.centre(), at(150.0, 130.0));
    assert_eq!((shape.width(), shape.height()), (100.0, 60.0));
    assert_eq!(shape.corner_radius(), 6.0);
    assert_eq!(editor.tool(), Tool::Select);
    assert_eq!(editor.selected, [0]);
    assert!(shape.id().is_some());
}

#[test]
fn a_click_with_a_shape_tool_gives_the_size_a_click_gives() {
    let mut editor = editor();
    editor.set_tool(Tool::Ellipse);
    drag(&mut editor, at(10.0, 10.0), at(12.0, 11.0));
    let shape = object(&editor, 0);

    assert_eq!(shape.kind(), Kind::Ellipse);
    assert_eq!((shape.width(), shape.height()), (140.0, 80.0));
    assert_eq!(shape.centre(), at(80.0, 50.0));
}

#[test]
fn a_diamond_has_its_corners_mid_side() {
    let mut editor = editor();
    editor.set_tool(Tool::Diamond);
    drag(&mut editor, at(0.0, 0.0), at(40.0, 20.0));

    assert_eq!(object(&editor, 0).kind(), Kind::Polygon);
    assert_eq!(object(&editor, 0).points()[1], at(40.0, 10.0));
}

#[test]
fn a_new_drawing_is_written_as_a_scene_read_back() {
    let editor = with_a_rectangle();

    let read = Drawing::read(&editor.body()).unwrap();

    assert_eq!(read.objects.len(), 1);
    assert!(editor.body().starts_with(r#"{"version":1,"scene":{"version":"7.4.0""#));
}

#[test]
fn an_arrow_started_and_ended_on_shapes_stays_on_their_edges() {
    let mut editor = with_a_rectangle();
    editor.set_tool(Tool::Ellipse);
    drag(&mut editor, at(400.0, 100.0), at(500.0, 160.0));
    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(150.0, 130.0), at(450.0, 130.0));
    let arrow = object(&editor, 2);

    assert_eq!(arrow.from(), object(&editor, 0).id());
    assert_eq!(arrow.to(), object(&editor, 1).id());
    assert_eq!(arrow.ends(), Some([201.0, 130.0, 399.0, 130.0]));
    assert_eq!(arrow.path().last(), Some(&PathCommand::Close));
}

#[test]
fn an_arrow_follows_a_shape_moved_at_either_of_its_ends() {
    for (pressed, moved) in [(50.0, 1), (350.0, 3)] {
        let mut editor = joined();
        drag(&mut editor, at(pressed, 10.0), at(pressed, 210.0));
        assert!(ends(&editor)[moved] > 150.0, "{:?}", ends(&editor));
    }
}

#[test]
fn an_arrow_follows_while_its_shape_is_still_held() {
    let mut editor = joined();
    editor.press(at(350.0, 10.0), false);
    editor.drag(at(350.0, 110.0));

    assert!(ends(&editor)[3] > 100.0, "{:?}", ends(&editor));
}

#[test]
fn an_arrow_on_nothing_ends_where_it_was_let_go() {
    let mut editor = editor();
    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(0.0, 0.0), at(100.0, 0.0));
    let arrow = object(&editor, 0);

    assert_eq!(arrow.from(), None);
    assert_eq!(arrow.to(), None);
    assert_eq!(arrow.ends(), Some([0.0, 0.0, 100.0, 0.0]));
    assert_eq!(arrow.centre(), at(50.0, 0.0));
}

#[test]
fn an_arrow_cannot_end_on_the_shape_it_started_on() {
    let mut editor = with_a_rectangle();
    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(120.0, 130.0), at(180.0, 130.0));

    assert_eq!(object(&editor, 1).from(), object(&editor, 0).id());
    assert_eq!(object(&editor, 1).to(), None);
}

#[test]
fn a_text_an_arrow_and_a_shape_without_a_name_hold_no_arrow() {
    let body = r#"{"scene":{"objects":[
        {"type":"Textbox","id":"a","left":100,"top":100,"width":100,"height":40,"text":"words"},
        {"type":"Path","id":"b","ends":[0,0,20,0],"left":300,"top":100,"width":100,"height":40,"path":[["M",0,0],["L",20,0]]},
        {"type":"Rect","left":500,"top":100,"width":100,"height":40}
    ]}}"#;
    for x in [100.0, 300.0, 500.0] {
        let mut editor = Editor::open(body, Arc::new(fonts()));
        editor.set_tool(Tool::Arrow);
        drag(&mut editor, at(0.0, 400.0), at(x, 100.0));
        assert_eq!(object(&editor, 3).to(), None, "{x}");
    }
}

#[test]
fn a_shape_removed_lets_its_arrows_go() {
    for (pressed, kept) in [(50.0, 300.0), (350.0, 0.0)] {
        let mut editor = joined();
        drag(&mut editor, at(pressed, 10.0), at(pressed, 10.0));
        let drawn = ends(&editor);

        assert!(editor.remove_selection());

        let arrow = object(&editor, 1);
        assert_eq!(editor.shapes(), 2);
        assert_eq!([arrow.from(), arrow.to()].into_iter().flatten().count(), 1);
        assert_eq!(object(&editor, 0).centre().x, kept + 50.0);
        assert_eq!(arrow.ends(), Some(drawn), "it stays where it was");
    }
}

#[test]
fn several_removed_at_once_are_one_step_of_the_history() {
    let mut editor = joined();
    editor.press(at(50.0, 10.0), true);
    editor.release(at(50.0, 10.0));
    assert_eq!(editor.selected, [2, 0]);

    assert!(editor.remove_selection());
    assert_eq!(object(&editor, 0).centre(), at(350.0, 30.0));
    assert_eq!((editor.shapes(), editor.selected.len()), (1, 0));
    editor.undo();
    assert_eq!(editor.shapes(), 3);
}

#[test]
fn with_nothing_selected_or_a_text_typed_into_nothing_is_removed() {
    let mut editor = with_a_rectangle();
    editor.deselect();
    assert!(!editor.remove_selection());

    editor.set_tool(Tool::Text);
    editor.press(at(300.0, 300.0), false);
    assert!(!editor.remove_selection());
    assert_eq!(editor.shapes(), 2);
}

fn with_the_pen(points: &[Point]) -> Editor {
    let mut editor = editor();
    editor.set_tool(Tool::Pen);
    editor.press(points[0], false);
    for point in &points[1..] {
        editor.drag(*point);
    }
    editor.release(points[points.len() - 1]);
    editor
}

#[test]
fn the_pen_leaves_a_smoothed_line_round_and_unfilled() {
    let points: Vec<Point> = (0..10)
        .map(|step| at(f64::from(step) * 5.0, f64::from(step % 2) * 4.0))
        .collect();
    let editor = with_the_pen(&points);
    let line = object(&editor, 0);

    assert_eq!(line.kind(), Kind::Path);
    assert_eq!((line.line_cap(), line.line_join()), ("round", "round"));
    assert_eq!(line.stroke_width(), 2.5);
    assert!(matches!(line.path()[1], PathCommand::Quad(..)));
    assert!(editor.body().contains(r#""fill":null"#));
}

#[test]
fn the_pen_stays_in_hand_and_each_line_is_a_step_of_the_history() {
    let mut editor = with_the_pen(&[at(0.0, 0.0), at(30.0, 0.0), at(60.0, 20.0)]);

    assert_eq!(editor.tool(), Tool::Pen);
    assert!(editor.can_undo() && editor.take_unsaved());
}

#[test]
fn a_click_of_the_pen_leaves_nothing() {
    let mut editor = with_the_pen(&[at(9.0, 9.0), at(9.0, 9.0)]);

    assert_eq!(editor.shapes(), 0);
    assert!(!editor.take_unsaved());
}

#[test]
fn the_pen_s_line_is_shown_while_it_is_drawn() {
    let mut editor = editor();
    assert_eq!(editor.pen_line(), None);
    editor.set_tool(Tool::Pen);
    editor.press(at(0.0, 0.0), false);
    editor.drag(at(5.0, 0.0));

    assert_eq!(editor.pen_line(), Some(&[at(0.0, 0.0), at(5.0, 0.0)][..]));
    editor.release(at(5.0, 0.0));
    assert_eq!(editor.pen_line(), None);
}

#[test]
fn a_text_is_typed_where_clicked_its_left_edge_there() {
    let mut editor = editor();
    editor.set_tool(Tool::Text);
    editor.press(at(10.0, 20.0), false);
    let text = object(&editor, 0);

    assert_eq!(editor.tool(), Tool::Select);
    assert_eq!(text.centre(), at(100.0, 20.0));
    assert_eq!((text.text(), text.font_size(), text.stroke_width()), (Some(""), 18.0, 0.0));
    assert_eq!(text.font_family(), "Inter Variable, sans-serif");
    assert!(editor.editing().is_some_and(|(index, _)| index == 0));
    assert_eq!(editor.frame(), None, "typed into, it has no handles");
}

#[test]
fn a_text_left_empty_goes_and_the_history_never_knew_it() {
    for typed in ["", "  \n"] {
        let mut editor = editor();
        editor.set_tool(Tool::Text);
        editor.press(at(10.0, 20.0), false);
        editor.set_text(typed);

        editor.leave_text();
        assert_eq!((editor.shapes(), editor.selected.len()), (0, 0));
        assert!(!editor.can_undo() && !editor.take_unsaved());
    }
}

#[test]
fn a_text_emptied_is_saved_and_undone_like_a_deletion() {
    let mut editor = editor();
    editor.set_tool(Tool::Text);
    editor.press(at(10.0, 20.0), false);
    editor.set_text("words");
    editor.leave_text();
    editor.take_unsaved();
    let inside = object(&editor, 0).centre();
    drag(&mut editor, inside, inside);
    editor.set_text(" ");

    editor.leave_text();
    assert_eq!(editor.shapes(), 0);
    assert!(editor.take_unsaved());

    editor.undo();
    assert_eq!(object(&editor, 0).text(), Some("words"));
}

fn with_a_text(text: &str) -> Editor {
    let mut editor = editor();
    editor.set_tool(Tool::Text);
    editor.press(at(10.0, 20.0), false);
    editor.set_text(text);
    editor.leave_text();
    editor
}

#[test]
fn a_text_grows_with_its_lines() {
    assert_eq!(object(&with_a_text("one"), 0).height(), 20.34);
    assert_eq!(object(&with_a_text("one\ntwo"), 0).height(), 43.93);
}

#[test]
fn a_text_left_is_a_step_of_the_history() {
    let mut editor = with_a_text("one");

    assert!(editor.editing().is_none());
    assert!(editor.can_undo() && editor.take_unsaved());
}

#[test]
fn a_click_on_a_text_already_selected_types_in_it() {
    let mut editor = with_a_text("one");
    let inside = object(&editor, 0).centre();

    editor.deselect();
    drag(&mut editor, inside, inside);
    assert!(editor.editing().is_none(), "the first click selects it");
    drag(&mut editor, inside, inside);
    assert!(editor.editing().is_some());
}

#[test]
fn a_click_on_a_shape_selected_types_nothing() {
    let mut editor = with_a_rectangle();
    drag(&mut editor, at(150.0, 130.0), at(150.0, 130.0));

    assert!(editor.editing().is_none());
}

#[test]
fn nothing_is_typed_out_of_a_text() {
    let mut editor = with_a_text("one");
    editor.set_text("two");
    editor.leave_text();

    assert_eq!(object(&editor, 0).text(), Some("one"));
}

#[test]
fn a_click_selects_the_topmost_and_on_the_paper_drops_the_selection() {
    let mut editor = with_a_rectangle();
    editor.set_tool(Tool::Rectangle);
    drag(&mut editor, at(120.0, 120.0), at(220.0, 180.0));

    drag(&mut editor, at(150.0, 140.0), at(150.0, 140.0));
    assert_eq!(editor.selected, [1]);

    drag(&mut editor, at(105.0, 105.0), at(105.0, 105.0));
    assert_eq!(editor.selected, [0]);

    drag(&mut editor, at(600.0, 600.0), at(600.0, 600.0));
    assert!(editor.selected.is_empty());
}

fn with_two_rectangles() -> Editor {
    let mut editor = with_a_rectangle();
    editor.set_tool(Tool::Rectangle);
    drag(&mut editor, at(300.0, 100.0), at(400.0, 160.0));
    editor.deselect();
    editor
}

fn shift_click(editor: &mut Editor, on: Point) {
    editor.press(on, true);
    editor.release(on);
}

#[test]
fn a_click_with_shift_adds_to_the_selection_and_takes_away() {
    let mut editor = with_two_rectangles();
    shift_click(&mut editor, at(150.0, 130.0));
    shift_click(&mut editor, at(350.0, 130.0));
    assert_eq!(editor.selected, [0, 1]);

    shift_click(&mut editor, at(150.0, 130.0));
    assert_eq!(editor.selected, [1]);
    shift_click(&mut editor, at(600.0, 600.0));
    assert_eq!(editor.selected, [1], "the paper takes nothing away");
}

/// With Shift, a handle is what is under it.
#[test]
fn a_click_with_shift_on_a_handle_is_on_the_object() {
    let mut editor = with_a_rectangle();
    shift_click(&mut editor, at(199.0, 130.0));

    assert!(editor.selected.is_empty());
}

#[test]
fn a_marquee_selects_what_it_touches() {
    for (from, to, selected) in [
        (at(50.0, 50.0), at(120.0, 120.0), vec![0]),
        (at(120.0, 120.0), at(50.0, 50.0), vec![0]),
        (at(50.0, 50.0), at(320.0, 120.0), vec![0, 1]),
        (at(210.0, 100.0), at(290.0, 160.0), vec![]),
        (at(250.0, 130.0), at(310.0, 130.0), vec![1]),
        (at(350.0, 50.0), at(350.0, 110.0), vec![1]),
        (at(50.0, 50.0), at(99.0, 99.0), vec![]),
        (at(202.0, 162.0), at(298.0, 300.0), vec![]),
    ] {
        let mut editor = with_two_rectangles();
        editor.press(from, false);
        editor.drag(to);
        editor.release(to);
        assert_eq!(editor.selected, selected, "{from:?} {to:?}");
    }
}

#[test]
fn a_marquee_is_shown_while_it_is_dragged() {
    let mut editor = with_two_rectangles();
    assert_eq!(editor.marquee(), None);
    editor.press(at(120.0, 250.0), false);
    editor.drag(at(50.0, 300.0));

    let shown = editor.marquee().unwrap();
    assert_eq!((shown.left, shown.top, shown.width, shown.height), (50.0, 250.0, 70.0, 50.0));
    editor.release(at(50.0, 300.0));
    assert_eq!(editor.marquee(), None);
}

#[test]
fn a_marquee_with_shift_adds_to_the_selection_once_each() {
    let mut editor = with_two_rectangles();
    shift_click(&mut editor, at(350.0, 130.0));
    editor.press(at(50.0, 50.0), true);
    editor.drag(at(320.0, 120.0));
    editor.release(at(320.0, 120.0));

    assert_eq!(editor.selected, [1, 0]);
}

#[test]
fn what_is_selected_moves_together() {
    let mut editor = with_two_rectangles();
    shift_click(&mut editor, at(150.0, 130.0));
    shift_click(&mut editor, at(350.0, 130.0));

    drag(&mut editor, at(150.0, 130.0), at(170.0, 140.0));

    assert_eq!(object(&editor, 0).centre(), at(170.0, 140.0));
    assert_eq!(object(&editor, 1).centre(), at(370.0, 140.0));
    editor.undo();
    assert_eq!(object(&editor, 1).centre(), at(350.0, 130.0), "in one step");
}

#[test]
fn a_press_on_what_is_not_selected_moves_it_alone() {
    let mut editor = with_two_rectangles();
    shift_click(&mut editor, at(150.0, 130.0));

    drag(&mut editor, at(350.0, 130.0), at(350.0, 140.0));

    assert_eq!(editor.selected, [1]);
    assert_eq!(object(&editor, 0).centre(), at(150.0, 130.0));
}

#[test]
fn an_arrow_moved_takes_its_ends_along() {
    let mut editor = editor();
    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(0.0, 0.0), at(100.0, 40.0));
    drag(&mut editor, at(50.0, 20.0), at(60.0, 25.0));

    assert_eq!(object(&editor, 0).ends(), Some([10.0, 5.0, 110.0, 45.0]));
}

#[test]
fn a_corner_keeps_the_proportions_from_the_opposite_corner() {
    let mut editor = with_a_rectangle();
    let frame = editor.frame().unwrap();
    let corner = frame.grip(Grip::BottomRight);
    let anchor = frame.grip(Grip::TopLeft);

    drag(&mut editor, corner, at(anchor.x + frame.width * 2.0, anchor.y + frame.height * 2.0));

    let shape = object(&editor, 0);
    assert_eq!((shape.scale_x(), shape.scale_y()), (2.0, 2.0));
    let moved = editor.frame().unwrap().grip(Grip::TopLeft);
    assert!((moved.x - anchor.x).abs() < 2.0 && (moved.y - anchor.y).abs() < 2.0);
}

#[test]
fn a_side_scales_one_way() {
    for (grip, (dx, dy), scale) in [
        (Grip::Right, (102.0, 0.0), (2.0, 1.0)),
        (Grip::Left, (-102.0, 0.0), (2.0, 1.0)),
        (Grip::Bottom, (0.0, 62.0), (1.0, 2.0)),
        (Grip::Top, (0.0, -62.0), (1.0, 2.0)),
        (Grip::TopLeft, (-102.0, -10.0), (2.0, 2.0)),
        (Grip::BottomRight, (10.0, 62.0), (2.0, 2.0)),
    ] {
        let mut editor = with_a_rectangle();
        let from = editor.frame().unwrap().grip(grip);
        drag(&mut editor, from, at(from.x + dx, from.y + dy));
        let shape = object(&editor, 0);
        assert_eq!((shape.scale_x(), shape.scale_y()), scale, "{grip:?}");
    }
}

#[test]
fn the_side_opposite_the_handle_stays_where_it_is() {
    let mut editor = with_a_rectangle();
    let before = editor.frame().unwrap();

    drag(&mut editor, before.grip(Grip::Right), at(301.0, 130.0));

    let after = editor.frame().unwrap();
    assert!((after.grip(Grip::Left).x - before.grip(Grip::Left).x).abs() < 1.5);
}

/// Scaled to nothing, it could not be taken again.
#[test]
fn a_handle_dragged_past_the_opposite_side_leaves_a_sliver() {
    let mut editor = with_a_rectangle();
    let side = editor.frame().unwrap().grip(Grip::Right);

    drag(&mut editor, side, at(-500.0, 130.0));

    assert_eq!(object(&editor, 0).scale_x(), 0.01);
}

#[test]
fn several_objects_scale_from_the_side_opposite_the_handle() {
    let mut editor = with_two_rectangles();
    shift_click(&mut editor, at(150.0, 130.0));
    shift_click(&mut editor, at(350.0, 130.0));
    let frame = editor.frame().unwrap();
    let side = frame.grip(Grip::Right);

    drag(&mut editor, side, at(side.x + frame.width, side.y));

    assert_eq!(object(&editor, 1).scale_x(), 2.0);
    assert!((object(&editor, 0).centre().x - 201.0).abs() < 0.01);
    assert!((object(&editor, 1).centre().x - 601.0).abs() < 0.01);
}

#[test]
fn a_text_gets_wider_or_narrower_by_its_sides_and_wraps_anew() {
    let mut editor = with_a_text("words enough to wrap across two lines at least");
    let height = object(&editor, 0).height();
    let side = editor.frame().unwrap().grip(Grip::Right);

    drag(&mut editor, side, at(side.x - 90.0, side.y));

    let text = object(&editor, 0);
    assert_eq!((text.scale_x(), text.scale_y()), (1.0, 1.0));
    assert!(text.width() < 100.0 && text.height() > height);
}

#[test]
fn a_text_is_never_narrower_than_a_few_letters() {
    let mut editor = with_a_text("words");
    let side = editor.frame().unwrap().grip(Grip::Right);

    drag(&mut editor, side, at(side.x - 400.0, side.y));

    assert_eq!(object(&editor, 0).width(), 20.0);
}

#[test]
fn a_text_is_scaled_by_its_corners() {
    let mut editor = with_a_text("words");
    let frame = editor.frame().unwrap();
    let corner = frame.grip(Grip::BottomRight);

    drag(&mut editor, corner, at(corner.x + frame.width, corner.y + frame.height));

    assert_eq!(object(&editor, 0).scale_x(), 2.0);
    assert_eq!(object(&editor, 0).width(), 180.0);
}

#[test]
fn the_rotation_handle_turns_around_the_centre() {
    let mut editor = with_a_rectangle();
    let frame = editor.frame().unwrap();

    drag(&mut editor, frame.grip(Grip::Rotate), at(frame.centre.x + 100.0, frame.centre.y));

    assert_eq!(object(&editor, 0).angle(), 90.0);
    assert_eq!(object(&editor, 0).centre(), frame.centre);
}

#[test]
fn several_objects_turn_around_their_frame() {
    let mut editor = with_a_rectangle();
    editor.set_tool(Tool::Rectangle);
    drag(&mut editor, at(300.0, 100.0), at(400.0, 160.0));
    editor.press(at(150.0, 130.0), true);
    editor.release(at(150.0, 130.0));
    let frame = editor.frame().unwrap();

    drag(&mut editor, frame.grip(Grip::Rotate), at(frame.centre.x, frame.centre.y + 100.0));

    assert_eq!(object(&editor, 0).angle(), 180.0);
    assert!(object(&editor, 0).centre().x > object(&editor, 1).centre().x);
}

#[test]
fn a_hue_is_for_what_is_drawn_next() {
    let mut editor = editor();
    editor.set_hue(Hue::Blue);
    editor.set_tool(Tool::Rectangle);
    drag(&mut editor, at(300.0, 300.0), at(340.0, 340.0));

    assert_eq!(editor.hue(), Hue::Blue);
    assert_eq!(object(&editor, 0).hue(), Hue::Blue);
}

#[test]
fn a_hue_is_for_what_is_selected_now_a_step_of_the_history() {
    let mut editor = with_a_rectangle();
    editor.set_hue(Hue::Red);
    assert_eq!(object(&editor, 0).hue(), Hue::Red);

    editor.undo();
    assert_eq!(object(&editor, 0).hue(), Hue::Ink);
}

#[test]
fn with_nothing_selected_a_hue_changes_nothing_drawn() {
    let mut editor = with_a_rectangle();
    editor.deselect();
    editor.take_unsaved();
    editor.set_hue(Hue::Red);

    assert_eq!(object(&editor, 0).hue(), Hue::Ink);
    assert!(!editor.take_unsaved());
}

#[test]
fn undo_and_redo_walk_the_history() {
    let mut editor = with_a_rectangle();
    drag(&mut editor, at(150.0, 130.0), at(250.0, 130.0));

    editor.undo();
    assert_eq!(object(&editor, 0).centre(), at(150.0, 130.0));
    editor.redo();
    assert_eq!(object(&editor, 0).centre(), at(250.0, 130.0));
    assert!(!editor.can_redo());
    editor.undo();
    editor.undo();
    assert_eq!(editor.shapes(), 0);
    assert!(!editor.can_undo());
}

#[test]
fn past_either_end_of_the_history_nothing_changes() {
    let mut editor = with_a_rectangle();
    editor.take_unsaved();
    editor.redo();
    assert_eq!(editor.shapes(), 1);
    assert!(!editor.take_unsaved());

    let mut empty = self::editor();
    empty.undo();
    assert!(!empty.take_unsaved());
}

#[test]
fn what_is_undone_is_to_save_and_drops_the_selection() {
    let mut editor = with_a_rectangle();
    editor.take_unsaved();
    let shown = editor.revision();

    editor.undo();
    assert!(editor.selected.is_empty());
    assert!(editor.take_unsaved());
    assert!(editor.revision() > shown);
}

#[test]
fn what_is_undone_while_a_text_is_typed_into_leaves_it() {
    let mut editor = with_a_text("one");
    let inside = object(&editor, 0).centre();
    drag(&mut editor, inside, inside);
    assert!(editor.editing().is_some());

    editor.undo();
    assert!(editor.editing().is_none());
}

/// Pressed, dragged, and not let go.
fn hold(editor: &mut Editor, from: Point, to: Point) {
    editor.press(from, false);
    editor.drag(to);
}

/// The first shape of `joined()`, clicked, then held by one of its handles.
fn hold_by(editor: &mut Editor, grip: Grip, to: Point) {
    drag(editor, at(10.0, 10.0), at(10.0, 10.0));
    let from = editor.frame().unwrap().grip(grip);
    hold(editor, from, to);
}

/// Every gesture that holds an object, on `joined()`, whose arrow is selected.
const HOLDS: [fn(&mut Editor); 4] = [
    |editor| hold(editor, at(350.0, 10.0), at(350.0, 110.0)),
    |editor| hold(editor, at(299.0, 30.0), at(250.0, 200.0)),
    |editor| hold_by(editor, Grip::BottomRight, at(200.0, 200.0)),
    |editor| hold_by(editor, Grip::Rotate, at(200.0, 30.0)),
];

/// The scene is `before` again, and what is left of the gesture changes nothing.
fn assert_undone_alone(editor: &mut Editor, before: &str) {
    editor.undo();
    assert_eq!(editor.body(), before);

    editor.drag(at(20.0, 20.0));
    editor.release(at(20.0, 20.0));
    assert_eq!(editor.body(), before);
    assert!(!editor.can_redo());
}

/// It held places in the list the undo had replaced: the next move panicked.
#[test]
fn a_shape_held_is_put_back_by_an_undo_and_nothing_before_it() {
    for holds in HOLDS {
        let mut editor = joined();
        let before = editor.body();

        holds(&mut editor);

        assert_undone_alone(&mut editor, &before);
    }
}

#[test]
fn what_a_tool_was_doing_is_undone_and_nothing_before_it() {
    for tool in [Tool::Rectangle, Tool::Arrow, Tool::Pen, Tool::Eraser] {
        let mut editor = joined();
        let before = editor.body();

        editor.set_tool(tool);
        hold(&mut editor, at(350.0, 10.0), at(500.0, 40.0));

        assert_undone_alone(&mut editor, &before);
    }
}

#[test]
fn what_is_redone_ends_the_gesture_under_way() {
    let mut editor = with_a_rectangle();
    drag(&mut editor, at(150.0, 130.0), at(250.0, 130.0));
    editor.undo();

    hold(&mut editor, at(150.0, 130.0), at(150.0, 230.0));
    editor.redo();
    editor.drag(at(0.0, 0.0));
    editor.release(at(0.0, 0.0));

    assert_eq!(object(&editor, 0).centre(), at(250.0, 130.0));
}

#[test]
fn what_is_removed_while_it_is_held_leaves_nothing_to_move_and_comes_back_where_it_stood() {
    for holds in HOLDS {
        let mut editor = joined();
        let before = editor.body();

        holds(&mut editor);
        assert!(editor.remove_selection());
        editor.drag(at(20.0, 20.0));
        editor.release(at(20.0, 20.0));
        assert_eq!(editor.shapes(), 2);

        editor.undo();
        assert_eq!(editor.body(), before);
    }
}

/// Let go with the eraser in hand, the marquee selected a shape the next click took away: its
/// handles were still asked for.
#[test]
fn a_tool_taken_while_a_marquee_is_drawn_leaves_nothing_selected() {
    let mut editor = with_a_rectangle();
    hold(&mut editor, at(0.0, 0.0), at(300.0, 300.0));

    editor.set_tool(Tool::Eraser);
    assert!(editor.marquee().is_none());
    editor.release(at(300.0, 300.0));
    assert!(editor.selected.is_empty());

    drag(&mut editor, at(150.0, 130.0), at(150.0, 130.0));
    assert_eq!(editor.shapes(), 0);
    assert!(editor.arrow_ends().is_none() && editor.frame().is_none());
}

#[test]
fn a_change_drops_what_was_undone() {
    let mut editor = with_a_rectangle();
    drag(&mut editor, at(150.0, 130.0), at(250.0, 130.0));
    editor.undo();
    assert!(editor.can_redo());

    editor.set_tool(Tool::Ellipse);
    drag(&mut editor, at(0.0, 0.0), at(40.0, 40.0));
    assert!(!editor.can_redo());
    editor.undo();
    assert_eq!(object(&editor, 0).centre(), at(150.0, 130.0));
}

#[test]
fn the_history_keeps_sixty_states() {
    let mut editor = with_a_rectangle();
    for step in 0..70 {
        let from = object(&editor, 0).centre();
        drag(&mut editor, from, at(from.x + 1.0, from.y + f64::from(step % 2)));
    }

    let mut back = 0;
    while editor.can_undo() {
        editor.undo();
        back += 1;
    }

    assert_eq!(back, 59);
}

#[test]
fn a_click_that_moves_nothing_is_no_state() {
    let mut editor = with_a_rectangle();
    editor.undo();
    editor.redo();
    let _ = editor.take_unsaved();

    drag(&mut editor, at(150.0, 130.0), at(150.0, 130.0));

    assert!(!editor.take_unsaved());
    assert!(!editor.can_redo());
}

#[test]
fn a_click_leaves_an_arrow_where_it_stands_until_its_shape_moves() {
    let body = r#"{"scene":{"objects":[
        {"type":"Rect","id":"a","left":100,"top":100,"width":100,"height":100},
        {"type":"Path","id":"b","from":"a","ends":[300,100,400,100],"path":[["M",300,100],["L",400,100]]}
    ]}}"#;
    let mut editor = Editor::open(body, Arc::new(fonts()));

    drag(&mut editor, at(100.0, 100.0), at(100.0, 100.0));
    assert_eq!(object(&editor, 1).ends(), Some([300.0, 100.0, 400.0, 100.0]));

    drag(&mut editor, at(100.0, 100.0), at(100.0, 110.0));
    assert_ne!(object(&editor, 1).ends().unwrap()[0], 300.0);
}

#[test]
fn escape_gives_back_the_selection_a_tool_took_over() {
    let mut editor = with_a_rectangle();
    editor.set_tool(Tool::Arrow);
    assert!(editor.selected.is_empty());
    editor.set_tool(Tool::Pen);

    editor.back_to_selection();
    assert_eq!(editor.tool(), Tool::Select);
    assert_eq!(editor.selected, [0]);
}

#[test]
fn the_selection_kept_goes_with_what_is_drawn_erased_or_undone_since() {
    let draws = |editor: &mut Editor| {
        editor.set_tool(Tool::Ellipse);
        drag(editor, at(400.0, 0.0), at(440.0, 40.0));
        editor.deselect();
    };
    let erases = |editor: &mut Editor| {
        editor.set_tool(Tool::Eraser);
        drag(editor, at(150.0, 130.0), at(150.0, 130.0));
    };
    let undoes = |editor: &mut Editor| {
        editor.set_tool(Tool::Pen);
        editor.undo();
    };
    let types = |editor: &mut Editor| {
        editor.set_tool(Tool::Text);
        editor.press(at(400.0, 0.0), false);
        editor.leave_text();
    };
    for since in [draws as fn(&mut Editor), erases, undoes, types] {
        let mut editor = with_a_rectangle();
        since(&mut editor);
        editor.back_to_selection();
        assert!(editor.selected.is_empty());
    }
}

#[test]
fn a_selection_dropped_is_told_once() {
    let mut editor = with_a_rectangle();

    assert!(editor.deselect());
    assert!(!editor.deselect());
}

#[test]
fn what_it_opened_comes_back_unchanged_until_it_is_touched() {
    let body = r#"{"version":1,"scene":{"objects":[{"type":"Rect","left":60,"top":45,"width":100,"height":50,"later":true}]}}"#;
    let mut editor = Editor::open(body, Arc::new(fonts()));

    assert_eq!(editor.body(), body);
    assert_eq!(editor.shapes(), 1);
    assert!(!editor.take_unsaved());

    drag(&mut editor, at(60.0, 45.0), at(70.0, 45.0));

    assert!(editor.take_unsaved());
    assert!(editor.body().contains(r#""later":true"#));
    assert!(editor.body().contains(r#""left":70"#));
}

/// Three rectangles side by side, 60 wide and 40 apart, from (0, 0).
fn three_rectangles() -> Editor {
    let mut editor = editor();
    for rank in 0..3 {
        editor.set_tool(Tool::Rectangle);
        let left = f64::from(rank) * 100.0;
        drag(&mut editor, at(left, 0.0), at(left + 60.0, 60.0));
    }
    editor.set_tool(Tool::Eraser);
    editor
}

#[test]
fn three_clicks_of_the_eraser_remove_three_shapes_an_undo_each() {
    let mut editor = three_rectangles();
    for (rank, left) in [0.0, 100.0, 200.0].into_iter().enumerate() {
        let on = at(left + 30.0, 30.0);
        assert!(editor.erasable(on).is_some());
        drag(&mut editor, on, on);
        assert_eq!(editor.shapes(), 2 - rank);
        assert_eq!(editor.tool(), Tool::Eraser, "it stays in hand");
    }
    assert!(editor.erasable(at(30.0, 30.0)).is_none());
    for left in 1..=3 {
        editor.undo();
        assert_eq!(editor.shapes(), left);
    }
}

#[test]
fn a_drag_of_the_eraser_across_three_shapes_is_one_step_of_the_history() {
    let mut editor = three_rectangles();
    // Fast: one move over the whole row.
    drag(&mut editor, at(-20.0, 30.0), at(300.0, 30.0));
    assert_eq!(editor.shapes(), 0);

    editor.undo();
    assert_eq!(editor.shapes(), 3);
}

#[test]
fn the_eraser_takes_the_topmost_and_a_shake_leaves_what_was_under_it() {
    let mut editor = editor();
    for _ in 0..2 {
        editor.set_tool(Tool::Rectangle);
        drag(&mut editor, at(0.0, 0.0), at(100.0, 100.0));
    }
    editor.set_tool(Tool::Eraser);
    drag(&mut editor, at(50.0, 50.0), at(53.0, 51.0));
    assert_eq!(editor.shapes(), 1);
}

#[test]
fn the_eraser_on_the_paper_changes_nothing() {
    let mut editor = three_rectangles();
    editor.take_unsaved();
    drag(&mut editor, at(500.0, 500.0), at(520.0, 500.0));
    assert_eq!(editor.shapes(), 3);
    assert!(!editor.take_unsaved());
}

#[test]
fn an_arrow_keeps_its_other_end_when_the_eraser_takes_the_shape_it_starts_on() {
    let mut editor = three_rectangles();
    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(30.0, 30.0), at(130.0, 30.0));
    assert!(object(&editor, 3).from().is_some());

    editor.set_tool(Tool::Eraser);
    drag(&mut editor, at(10.0, 50.0), at(10.0, 50.0));

    let arrow = object(&editor, 2);
    assert!(arrow.from().is_none() && arrow.to().is_some());
}

/// Two rectangles, (0, 0)–(100, 60) and (300, 0)–(400, 60), an arrow from the first to the second.
fn joined() -> Editor {
    let mut editor = editor();
    for left in [0.0, 300.0] {
        editor.set_tool(Tool::Rectangle);
        drag(&mut editor, at(left, 0.0), at(left + 100.0, 60.0));
    }
    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(50.0, 30.0), at(350.0, 30.0));
    editor
}

fn ends(editor: &Editor) -> Ends {
    object(editor, 2).ends().unwrap()
}

#[test]
fn an_arrow_selected_alone_shows_its_two_ends_and_no_frame() {
    let editor = joined();
    assert_eq!(editor.selected, [2]);
    assert!(editor.frame().is_none());
    let [(_, from), (_, to)] = editor.arrow_ends().unwrap();
    assert_eq!((from, to), (at(101.0, 30.0), at(299.0, 30.0)));
}

#[test]
fn an_end_dragged_to_the_paper_lets_its_shape_go_and_back_on_a_shape_holds_it_again() {
    let mut editor = joined();
    drag(&mut editor, at(299.0, 30.0), at(250.0, 200.0));
    assert_eq!(object(&editor, 2).to(), None);
    assert_eq!(object(&editor, 2).from(), object(&editor, 0).id());
    assert_eq!(ends(&editor)[2..], [250.0, 200.0]);
    editor.undo();
    assert_eq!(object(&editor, 2).to(), object(&editor, 1).id());

    let mut editor = joined();
    drag(&mut editor, at(299.0, 30.0), at(250.0, 200.0));
    drag(&mut editor, at(250.0, 200.0), at(350.0, 40.0));
    assert_eq!(object(&editor, 2).to(), object(&editor, 1).id());
    assert_eq!(ends(&editor)[2..], [299.0, 30.0]);
}

#[test]
fn a_click_on_an_end_moves_nothing() {
    let mut editor = joined();
    let before = editor.body();
    drag(&mut editor, at(299.0, 30.0), at(299.0, 30.0));
    assert_eq!(editor.body(), before);
}

#[test]
fn an_end_takes_another_shape_but_not_the_one_the_other_end_is_on() {
    let mut editor = joined();
    editor.set_tool(Tool::Ellipse);
    drag(&mut editor, at(0.0, 300.0), at(100.0, 400.0));
    let third = object(&editor, 3).id().map(str::to_owned);

    drag(&mut editor, at(200.0, 30.0), at(200.0, 30.0));
    drag(&mut editor, at(299.0, 30.0), at(50.0, 350.0));
    assert_eq!(object(&editor, 2).to(), third.as_deref());
    let end = at(ends(&editor)[2], ends(&editor)[3]);
    drag(&mut editor, end, at(20.0, 20.0));
    assert_eq!(object(&editor, 2).to(), None);
}

#[test]
fn the_shape_an_end_would_hold_is_told_while_an_arrow_is_drawn_or_an_end_moved() {
    let mut editor = joined();
    let on_the_second = at(350.0, 30.0);
    assert!(editor.attaching(on_the_second).is_none(), "nothing in hand");

    editor.set_tool(Tool::Arrow);
    assert!(editor.attaching(on_the_second).is_some());
    editor.press(at(50.0, 30.0), false);
    assert!(editor.attaching(at(60.0, 30.0)).is_none(), "not the one it starts on");
    editor.release(at(200.0, 200.0));

    let end = editor.arrow_ends().unwrap()[1].1;
    editor.press(end, false);
    editor.drag(on_the_second);
    assert!(editor.attaching(on_the_second).is_some());
    editor.release(on_the_second);
    assert!(editor.attaching(on_the_second).is_none());
}

#[test]
fn a_shape_under_a_text_holds_an_arrow() {
    let mut editor = editor();
    editor.set_tool(Tool::Rectangle);
    drag(&mut editor, at(0.0, 0.0), at(300.0, 200.0));
    editor.set_tool(Tool::Text);
    drag(&mut editor, at(50.0, 100.0), at(50.0, 100.0));
    editor.set_text("label");
    editor.leave_text();

    editor.set_tool(Tool::Arrow);
    drag(&mut editor, at(600.0, 100.0), at(60.0, 100.0));
    assert_eq!(object(&editor, 2).to(), object(&editor, 0).id());
}

#[test]
fn an_arrow_follows_a_shape_resized_and_rotated() {
    let mut editor = joined();
    drag(&mut editor, at(350.0, 30.0), at(350.0, 30.0));
    // Its left side pulled 50 to the left.
    drag(&mut editor, at(299.0, 30.0), at(249.0, 30.0));
    assert!((ends(&editor)[2] - 249.0).abs() < 1.0, "{:?}", ends(&editor));

    let mut editor = joined();
    drag(&mut editor, at(350.0, 30.0), at(350.0, 30.0));
    let frame = editor.frame().unwrap();
    let handle = frame.grip(Grip::Rotate);
    drag(&mut editor, handle, at(frame.centre.x + 200.0, frame.centre.y));
    // Turned a quarter, it is 62 wide: its left side came closer to its centre.
    assert!((ends(&editor)[2] - 319.0).abs() < 1.5, "{:?}", ends(&editor));
}

#[test]
fn an_end_let_go_on_the_middle_of_a_side_stays_on_it() {
    let mut editor = joined();
    drag(&mut editor, at(299.0, 30.0), at(352.0, 64.0));
    assert_eq!(object(&editor, 2).to(), object(&editor, 1).id());
    assert_eq!(ends(&editor)[2..], [350.0, 61.0], "the middle of its bottom");
    let stored = editor.body();
    assert!(stored.contains(r#""toAnchor":"bottom""#), "{stored}");
    assert!(!stored.contains("fromAnchor"));

    // The shape moved, then pulled wider by its right side.
    drag(&mut editor, at(380.0, 10.0), at(380.0, 110.0));
    assert_eq!(ends(&editor)[2..], [350.0, 161.0]);
    drag(&mut editor, at(401.0, 130.0), at(501.0, 130.0));
    assert!((ends(&editor)[2] - 400.0).abs() < 1.0, "{:?}", ends(&editor));

    let mut reopened = Editor::open(&editor.body(), Arc::new(fonts()));
    drag(&mut reopened, at(480.0, 150.0), at(480.0, 50.0));
    assert_eq!(ends(&reopened)[3], 61.0, "read back, it is on the same point");
}

#[test]
fn the_point_chosen_turns_with_its_shape() {
    let mut editor = joined();
    drag(&mut editor, at(299.0, 30.0), at(350.0, 0.0));
    drag(&mut editor, at(350.0, 40.0), at(350.0, 40.0));
    let frame = editor.frame().unwrap();
    // A quarter turn: its top is on the right.
    drag(&mut editor, frame.grip(Grip::Rotate), at(600.0, 30.0));
    let [.., x, y] = ends(&editor);
    assert!((x - 381.0).abs() < 0.1 && (y - 30.0).abs() < 0.1, "{x} {y}");
}

#[test]
fn let_go_anywhere_else_on_the_shape_an_end_slides_along_its_edge_again() {
    let mut editor = joined();
    drag(&mut editor, at(299.0, 30.0), at(350.0, 61.0));
    drag(&mut editor, at(350.0, 61.0), at(340.0, 30.0));
    assert_eq!(object(&editor, 2).to(), object(&editor, 1).id());
    assert!(!editor.body().contains("Anchor"));
    drag(&mut editor, at(299.0, 30.0), at(350.0, 61.0));
    drag(&mut editor, at(350.0, 61.0), at(250.0, 300.0));
    assert!(!editor.body().contains("Anchor"), "let go of, it has none");
}

#[test]
fn an_arrow_is_drawn_from_a_point_and_the_points_are_told() {
    let mut editor = joined();
    editor.set_tool(Tool::Arrow);
    let near = editor.attaching(at(405.0, 30.0)).unwrap();
    assert_eq!(near.points.len(), 4);
    assert_eq!(near.chosen, Some(at(401.0, 30.0)));
    assert_eq!(editor.attaching(at(340.0, 30.0)).unwrap().chosen, None);

    drag(&mut editor, at(405.0, 30.0), at(500.0, 300.0));
    assert_eq!(object(&editor, 3).ends(), Some([401.0, 30.0, 500.0, 300.0]));
}

#[test]
fn an_anchor_no_code_here_wrote_is_the_edge_and_stays_stored() {
    let body = r#"{"scene":{"objects":[
        {"type":"Rect","id":"a","left":100,"top":100,"width":100,"height":100},
        {"type":"Path","id":"b","from":"a","fromAnchor":"corner","ends":[151,100,400,100],"path":[["M",151,100],["L",400,100]]}
    ]}}"#;
    let mut editor = Editor::open(body, Arc::new(fonts()));
    drag(&mut editor, at(100.0, 100.0), at(100.0, 110.0));
    assert!(editor.body().contains(r#""fromAnchor":"corner""#));
}

#[test]
fn a_shape_drawn_has_the_stroke_and_the_corners_of_its_kind() {
    for (tool, kind, corners) in [
        (Tool::Rectangle, Kind::Rect, r#""rx":6,"ry":6"#),
        (Tool::Ellipse, Kind::Ellipse, r#""rx":50,"ry":30"#),
        (Tool::Diamond, Kind::Polygon, r#""points":["#),
    ] {
        let mut editor = editor();
        editor.set_tool(tool);
        drag(&mut editor, at(0.0, 0.0), at(100.0, 60.0));
        let body = editor.body();

        assert_eq!(object(&editor, 0).kind(), kind);
        assert_eq!(object(&editor, 0).stroke_width(), 2.0);
        assert!(object(&editor, 0).stroke_uniform());
        assert!(body.contains(corners), "{body}");
        assert!(body.contains(r#""originX":"center","originY":"center""#));
        assert!(body.contains(r#""type":"#) && body.contains(r#""version":"7.4.0","originX""#));
    }
}

#[test]
fn a_shape_is_shown_while_it_is_dragged() {
    let mut editor = editor();
    editor.set_tool(Tool::Rectangle);
    editor.press(at(0.0, 0.0), false);
    let shown = editor.revision();
    editor.drag(at(40.0, 20.0));

    assert_eq!((object(&editor, 0).width(), object(&editor, 0).height()), (40.0, 20.0));
    assert!(editor.revision() > shown);
    assert!(!editor.can_undo(), "a step of the history once let go");
}

/// On the screen: closer, the same click covers less of the scene.
#[test]
fn a_click_is_told_from_a_drag_on_the_screen() {
    for (scale, dragged, size) in [
        (1.0, (5.0, 5.0), (140.0, 80.0)),
        (1.0, (6.0, 1.0), (6.0, 1.0)),
        (1.0, (1.0, 6.0), (1.0, 6.0)),
        (4.0, (2.0, 2.0), (2.0, 2.0)),
        (0.5, (11.0, 11.0), (140.0, 80.0)),
    ] {
        let mut editor = editor();
        editor.set_scale(scale);
        editor.set_tool(Tool::Rectangle);
        drag(&mut editor, at(0.0, 0.0), at(dragged.0, dragged.1));
        let shape = object(&editor, 0);
        assert_eq!((shape.width(), shape.height()), size, "{scale} {dragged:?}");
    }
}

#[test]
fn a_handle_is_taken_from_as_far_on_the_screen_whatever_the_scale() {
    for (scale, away, taken) in [(1.0, 8.0, true), (1.0, 8.5, false), (2.0, 4.0, true), (2.0, 4.5, false)] {
        let mut editor = with_a_rectangle();
        editor.set_scale(scale);
        let corner = editor.frame().unwrap().grip(Grip::BottomRight);
        let near = at(corner.x + away, corner.y + away);
        drag(&mut editor, near, at(near.x + 100.0, near.y + 100.0));
        assert_eq!(object(&editor, 0).scale_x() > 1.0, taken, "{scale} {away}");
    }
}

#[test]
fn an_end_of_an_arrow_is_taken_from_as_far_on_the_screen() {
    for (dx, dy, taken) in [(8.0, 0.0, true), (0.0, 8.0, true), (8.5, 0.0, false), (0.0, 8.5, false)] {
        let mut editor = joined();
        let end = at(299.0 + dx, 30.0 + dy);
        editor.press(end, false);
        editor.drag(at(250.0, 300.0));
        let moved = ends(&editor)[2..] == [250.0, 300.0];
        assert_eq!(moved, taken, "{dx} {dy}");
    }
}

#[test]
fn the_rotation_handle_stands_as_high_on_the_screen_whatever_the_scale() {
    let mut editor = with_a_rectangle();
    assert_eq!(editor.frame().unwrap().grip(Grip::Rotate), at(150.0, 59.0));

    editor.set_scale(2.0);
    assert_eq!(editor.frame().unwrap().grip(Grip::Rotate), at(150.0, 79.0));
}

#[test]
fn the_frame_of_a_turned_shape_turns_with_it() {
    let mut editor = with_a_rectangle();
    let handle = editor.frame().unwrap().grip(Grip::Rotate);
    drag(&mut editor, handle, at(250.0, 130.0));

    let corners = editor.frame().unwrap().corners();
    for (corner, (x, y)) in
        corners
            .into_iter()
            .zip([(181.0, 79.0), (181.0, 181.0), (119.0, 181.0), (119.0, 79.0)])
    {
        assert!((corner.x - x).abs() < 1e-6 && (corner.y - y).abs() < 1e-6, "{corner:?}");
    }
}

#[test]
fn a_turned_shape_is_scaled_along_its_own_sides() {
    let mut editor = with_a_rectangle();
    let handle = editor.frame().unwrap().grip(Grip::Rotate);
    drag(&mut editor, handle, at(250.0, 130.0));
    // Its right side is now at the bottom.
    drag(&mut editor, at(150.0, 181.0), at(150.0, 283.0));

    let shape = object(&editor, 0);
    assert_eq!((shape.scale_x(), shape.scale_y()), (2.0, 1.0));
}

#[test]
fn where_an_arrow_is_held_is_told_from_as_far_as_its_side_is_reached() {
    let mut editor = joined();
    editor.set_tool(Tool::Arrow);
    for (dx, dy, told) in [(8.0, 0.0, true), (8.5, 0.0, false), (0.0, 8.0, true), (0.0, 8.5, false)] {
        let chosen = editor.attaching(at(401.0 + dx, 30.0 + dy)).and_then(|found| found.chosen);
        assert_eq!(chosen, told.then_some(at(401.0, 30.0)), "{dx} {dy}");
    }
}

#[test]
fn a_pen_line_holds_an_arrow_by_its_edge_alone() {
    let mut editor = with_the_pen(&[at(0.0, 0.0), at(50.0, 50.0), at(100.0, 0.0)]);
    editor.set_tool(Tool::Arrow);

    let found = editor.attaching(at(50.0, 20.0)).unwrap();
    assert!(found.points.is_empty() && found.chosen.is_none());
}

#[test]
fn an_arrow_bound_to_a_shape_that_is_gone_stays_where_it_is() {
    let body = r#"{"scene":{"objects":[
        {"type":"Rect","id":"a","left":100,"top":100,"width":100,"height":100},
        {"type":"Path","id":"b","from":"gone","ends":[300,100,400,100],"path":[["M",300,100],["L",400,100]]}
    ]}}"#;
    let mut editor = Editor::open(body, Arc::new(fonts()));
    drag(&mut editor, at(100.0, 100.0), at(100.0, 110.0));

    assert_eq!(object(&editor, 1).ends(), Some([300.0, 100.0, 400.0, 100.0]));
}

#[test]
fn every_gesture_shows_what_it_changes() {
    let mut editor = with_a_rectangle();
    for (tool, from, to) in [
        (Tool::Select, at(150.0, 130.0), at(160.0, 130.0)),
        (Tool::Select, at(600.0, 600.0), at(650.0, 650.0)),
        (Tool::Pen, at(0.0, 0.0), at(50.0, 0.0)),
        (Tool::Arrow, at(0.0, 300.0), at(50.0, 300.0)),
        (Tool::Eraser, at(600.0, 0.0), at(650.0, 0.0)),
    ] {
        editor.set_tool(tool);
        editor.press(from, false);
        let pressed = editor.revision();
        editor.drag(to);
        assert!(editor.revision() > pressed, "{tool:?}");
        editor.release(to);
    }
}

#[test]
fn nothing_pressed_a_drag_and_a_release_do_nothing() {
    let mut editor = with_a_rectangle();
    let shown = editor.revision();
    editor.drag(at(0.0, 0.0));
    editor.release(at(0.0, 0.0));

    assert_eq!(editor.revision(), shown);
}

#[test]
fn the_eraser_tells_what_it_would_take_by_its_frame() {
    let editor = with_a_rectangle();
    let frame = editor.erasable(at(150.0, 130.0)).unwrap();

    assert_eq!((frame.centre, frame.width, frame.height), (at(150.0, 130.0), 102.0, 62.0));
    assert!(editor.erasable(at(0.0, 0.0)).is_none());
}

/// The release is lost where the pointer is let go out of the window.
#[test]
fn a_shape_whose_release_was_lost_is_a_step_of_the_history() {
    let mut editor = editor();
    editor.set_tool(Tool::Rectangle);
    editor.press(at(0.0, 0.0), false);
    editor.drag(at(100.0, 50.0));

    editor.set_tool(Tool::Pen);
    editor.press(at(200.0, 200.0), false);
    editor.release(at(200.0, 200.0));
    assert_eq!(editor.shapes(), 1);
    editor.undo();

    assert_eq!(editor.shapes(), 0);
    assert!(!editor.can_undo());
}

/// Throws that are the same at each run: a sequence that fails, fails again.
struct Dice(u64);

impl Dice {
    fn throw(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 % 1_000_003).unwrap() % sides
    }

    fn pick<T: Copy>(&mut self, among: &[T]) -> T {
        among[self.throw(u32::try_from(among.len()).unwrap()) as usize]
    }
}

/// A key can come in the middle of any gesture, and a gesture end anywhere: nothing falls, what is
/// stored is what is read back, and what was done is undone to the drawing opened.
#[test]
fn any_sequence_of_gestures_is_stored_as_read_and_undoes_to_its_start() {
    const TOOLS: [Tool; 10] = [
        Tool::Select,
        Tool::Select,
        Tool::Select,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Diamond,
        Tool::Arrow,
        Tool::Pen,
        Tool::Eraser,
        Tool::Text,
    ];
    let fonts = Arc::new(fonts());
    for seed in 1..=3_000 {
        let mut dice = Dice(seed);
        let mut editor = Editor::open("", Arc::clone(&fonts));
        let opened = editor.body();
        let mut asked = Vec::new();
        // Fewer than the history keeps.
        for _ in 0..dice.throw(48) {
            let point = at(f64::from(dice.throw(300)) - 50.0, f64::from(dice.throw(300)) - 50.0);
            let (step, tool, adding) = (dice.throw(16), dice.pick(&TOOLS), dice.throw(5) == 0);
            asked.push((step, tool, adding, point));
            match step {
                0 | 1 => editor.set_tool(tool),
                2..=4 => {
                    editor.leave_text();
                    editor.press(point, adding);
                }
                5 | 6 => editor.drag(point),
                7 | 8 => editor.release(point),
                9 => editor.undo(),
                10 => editor.redo(),
                11 => drop(editor.remove_selection()),
                12 => editor.set_text(dice.pick(&["", "a", "deux mots\n\nét", "🙂🙂🙂"])),
                13 => editor.leave_text(),
                14 => editor.set_hue(Hue::Red),
                _ => drop(editor.deselect()),
            }
            // What each frame asks, whatever the gesture is at.
            let _ = (editor.frame(), editor.arrow_ends(), editor.attaching(point), editor.erasable(point));
            let _ = (editor.marquee(), editor.pen_line(), editor.editing());
        }
        editor.release(at(0.0, 0.0));
        editor.leave_text();
        let stored = editor.body();
        let read = Drawing::read(&stored).map(|drawing| drawing.write());
        assert_eq!(read.as_ref(), Some(&stored), "{asked:?}");
        while editor.can_undo() {
            editor.undo();
        }
        assert_eq!(editor.body(), opened, "{asked:?}, undone");
    }
}
