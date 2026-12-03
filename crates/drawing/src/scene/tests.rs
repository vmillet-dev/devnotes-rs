use super::*;

/// Drawings as they are stored, in Fabric's format (`golden/fabric`): `(what, body)`.
fn cases() -> Vec<(String, String)> {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../../../golden/fabric/cases.json")).unwrap();
    cases
        .iter()
        .map(|case| {
            let read = |name: &str| case[name].as_str().unwrap().to_owned();
            (read("input"), read("output"))
        })
        .collect()
}

fn drawn() -> Drawing {
    Drawing::read(&cases()[0].1).unwrap()
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

#[test]
fn what_fabric_wrote_is_written_back_to_the_byte() {
    for (what, body) in cases() {
        assert_eq!(Drawing::read(&body).unwrap().write(), body, "{what}");
    }
}

#[test]
fn the_scenes_the_reference_tests_hold_come_back_unchanged() {
    for body in [
        r#"{"version":1,"scene":{}}"#,
        r#"{"version":1,"scene":{"objects":[]}}"#,
        r#"{"version":1,"scene":{"objects":[{"type":"Rect","left":60,"top":45,"width":100,"height":50}]}}"#,
        r##"{"scene":{"version":"7.4.0","background":"#000","objects":[{"type":"Circle","radius":3,"extra":{"a":[1,null]}}],"later":true},"later":1}"##,
    ] {
        assert_eq!(Drawing::read(body).unwrap().write(), body);
    }
}

#[test]
fn a_body_with_no_scene_opens_as_a_new_drawing() {
    for body in [
        "",
        "not json",
        "[1, 2]",
        r#"{"version":1}"#,
        r#"{"scene":3}"#,
        r#"{"scene":{"objects":3}}"#,
        r#"{"scene":{"objects":[3]}}"#,
        r#"{"scene":{"objects":[{"objects":[3]}]}}"#,
    ] {
        assert_eq!(Drawing::read(body), None, "{body}");
    }
}

#[test]
fn each_object_reads_as_its_kind_and_hue() {
    let drawing = drawn();
    let read: Vec<_> = drawing
        .objects
        .iter()
        .map(|object| (object.kind(), object.hue()))
        .collect();

    assert_eq!(
        read,
        [
            (Kind::Rect, Hue::Ink),
            (Kind::Ellipse, Hue::Blue),
            (Kind::Polygon, Hue::Green),
            (Kind::Path, Hue::Red),
            (Kind::Path, Hue::Purple),
            (Kind::Textbox, Hue::Amber),
            (Kind::Group, Hue::Ink),
        ]
    );
}

#[test]
fn a_type_the_app_never_draws_is_other() {
    let drawing = Drawing::read(r#"{"scene":{"objects":[{"type":"Circle"},{}]}}"#).unwrap();

    assert_eq!(drawing.objects[0].kind(), Kind::Other);
    assert_eq!(drawing.objects[1].kind(), Kind::Other);
}

#[test]
fn an_object_is_placed_by_its_centre_with_fabrics_transform() {
    let drawing = drawn();
    let ellipse = &drawing.objects[1];

    assert_eq!(ellipse.id(), Some("ellipse-1"));
    assert_eq!(ellipse.centre(), at(420.5, 90.25));
    assert_eq!(
        [
            ellipse.width(),
            ellipse.height(),
            ellipse.scale_x(),
            ellipse.scale_y(),
            ellipse.angle(),
            ellipse.stroke_width(),
            drawing.objects[0].corner_radius(),
        ],
        [140.0, 80.0, 1.5, 0.75, 30.0, 2.0, 6.0]
    );
}

#[test]
fn a_field_left_out_reads_as_fabrics_default() {
    let drawing =
        Drawing::read(r#"{"scene":{"objects":[{"type":"Textbox","hue":"teal","ends":[1,2]}]}}"#)
            .unwrap();
    let object = &drawing.objects[0];

    assert_eq!(object.centre(), at(0.0, 0.0));
    assert_eq!(
        [
            object.scale_x(),
            object.scale_y(),
            object.angle(),
            object.stroke_width(),
            object.font_size(),
        ],
        [1.0, 1.0, 0.0, 1.0, 40.0]
    );
    assert_eq!(object.hue(), Hue::Ink);
    assert_eq!(object.ends(), None);
    assert_eq!(object.text(), None);
    assert!(object.points().is_empty() && object.path().is_empty());
}

#[test]
fn an_arrow_holds_its_ends_its_shapes_and_its_path() {
    let drawing = drawn();
    let arrow = &drawing.objects[3];

    assert_eq!(arrow.from(), Some("rect-1"));
    assert_eq!(arrow.to(), Some("ellipse-1"));
    assert_eq!(
        arrow.ends().map(|ends| ends[0]),
        Some(240.000_000_000_000_03)
    );
    assert_eq!(
        arrow.path().first(),
        Some(&PathCommand::Move(at(240.0, 90.1)))
    );
    assert_eq!(arrow.path().last(), Some(&PathCommand::Close));
}

#[test]
fn a_freehand_line_is_read_with_its_curves() {
    let drawing = drawn();

    assert_eq!(
        drawing.objects[4].path(),
        [
            PathCommand::Move(at(300.0, 300.0)),
            PathCommand::Quad(at(301.0, 301.0), at(310.5, 305.25)),
            PathCommand::Quad(at(320.0, 310.0), at(330.0, 300.0)),
            PathCommand::Line(at(340.0, 302.0)),
        ]
    );
}

#[test]
fn a_path_command_the_app_never_wrote_is_not_drawn_and_stays_stored() {
    let body =
        r#"{"scene":{"objects":[{"type":"Path","path":[["M",1,2],["C",1,2,3,4,5,6],["L",3]]}]}}"#;
    let drawing = Drawing::read(body).unwrap();

    assert_eq!(drawing.objects[0].path(), [PathCommand::Move(at(1.0, 2.0))]);
    assert_eq!(drawing.write(), body);
}

#[test]
fn a_diamond_keeps_its_corners_a_text_its_words_a_group_its_children() {
    let drawing = drawn();

    assert_eq!(
        drawing.objects[2].points(),
        [
            at(60.0, 0.0),
            at(120.0, 40.0),
            at(60.0, 80.0),
            at(0.0, 40.0)
        ]
    );
    assert_eq!(
        drawing.objects[5].text(),
        Some("API gateway\nsits in front of « everything »")
    );
    assert_eq!(drawing.objects[5].font_size(), 18.0);
    let inside: Vec<_> = drawing.objects[6]
        .children
        .iter()
        .map(Object::kind)
        .collect();
    assert_eq!(inside, [Kind::Rect, Kind::Textbox]);
}

#[test]
fn every_hue_is_read_back_by_its_name() {
    for hue in Hue::ALL {
        assert_eq!(Hue::named(hue.name()), hue);
    }
}

#[test]
fn an_object_taken_away_leaves_the_rest_as_stored() {
    let body = r#"{"version":1,"scene":{"objects":[{"id":"a"},{"id":"b"}],"background":"x"}}"#;
    let mut drawing = Drawing::read(body).unwrap();

    drawing.objects.remove(0);

    assert_eq!(
        drawing.write(),
        r#"{"version":1,"scene":{"objects":[{"id":"b"}],"background":"x"}}"#
    );
}

#[test]
fn the_first_object_put_on_an_empty_scene_is_stored() {
    let mut drawing = Drawing::read(r#"{"scene":{}}"#).unwrap();
    drawing.objects = Drawing::read(r#"{"scene":{"objects":[{"id":"a"}]}}"#)
        .unwrap()
        .objects;

    assert_eq!(drawing.write(), r#"{"scene":{"objects":[{"id":"a"}]}}"#);
}

/// As Fabric stores one: two decimals, and no `.0`.
#[test]
fn a_number_is_stored_with_two_decimals_at_most() {
    for (value, expected) in [
        (1.0, "1"),
        (-0.5, "-0.5"),
        (1.005_1, "1.01"),
        (0.001, "0"),
        (1e14, "100000000000000"),
        (1e15, "1000000000000000.0"),
    ] {
        assert_eq!(stored(value).to_string(), expected);
    }
}

#[test]
fn an_angle_is_stored_within_one_turn() {
    let mut object = Object::make("Rect", "a".to_owned(), Hue::Ink);
    for (degrees, angle) in [(90.0, 90.0), (360.0, 0.0), (-90.0, 270.0), (725.0, 5.0)] {
        object.set_angle(degrees);
        assert_eq!(object.angle().to_string(), angle.to_string());
    }
}

/// Its whole box, its stroke counted, turned with it.
#[test]
fn a_point_is_on_an_object_by_its_box() {
    let object = |angle: f64| {
        let body = format!(
            r#"{{"scene":{{"objects":[{{"type":"Ellipse","left":10,"top":20,"width":98,"height":18,"strokeWidth":2,"angle":{angle}}}]}}}}"#
        );
        Drawing::read(&body).unwrap().objects.remove(0)
    };

    let level = object(0.0);
    for (x, y, on) in [
        (60.0, 20.0, true),
        (60.1, 20.0, false),
        (10.0, 30.0, true),
        (10.0, 30.1, false),
        (-40.0, 10.0, true),
    ] {
        assert_eq!(level.contains(at(x, y)), on, "{x} {y}");
    }
    let turned = object(90.0);
    assert!(turned.contains(at(10.0, 69.0)) && !turned.contains(at(59.0, 20.0)));
}

#[test]
fn a_drawing_covers_all_that_is_drawn() {
    let body = r#"{"scene":{"objects":[
        {"type":"Rect","left":0,"top":0,"width":10,"height":10,"strokeWidth":0},
        {"type":"Rect","left":50,"top":20,"width":20,"height":10,"strokeWidth":0}]}}"#;
    let covered = Drawing::read(body).unwrap().bounds().unwrap();

    assert_eq!(
        [covered.left, covered.top, covered.width, covered.height].map(|side| side.to_string()),
        ["-5", "-5", "65", "30"]
    );
    assert_eq!(Drawing::empty().bounds(), None);
}

#[test]
fn a_new_drawing_is_empty_and_read_back() {
    let empty = Drawing::empty();

    assert_eq!(
        empty.write(),
        r#"{"version":1,"scene":{"version":"7.4.0"}}"#
    );
    let read = Drawing::read(&empty.write()).unwrap();
    assert_eq!(read.write(), empty.write());
}

#[test]
fn a_shape_let_go_is_null_and_its_point_goes_with_it() {
    let mut arrow = Object::make("Path", "a".to_owned(), Hue::Ink);
    arrow.set_bound("from", Some("b"));
    arrow.set_anchor("from", Some(Side::Left));
    assert_eq!(
        (arrow.from(), arrow.anchor("from")),
        (Some("b"), Some(Side::Left))
    );

    arrow.set_bound("from", None);
    assert_eq!((arrow.from(), arrow.anchor("from")), (None, None));
    assert_eq!(arrow.fields().get("from"), Some(&Value::Null));
}

#[test]
fn each_side_is_read_back_by_its_word() {
    let mut arrow = Object::make("Path", "a".to_owned(), Hue::Ink);
    for side in Side::ALL {
        arrow.set_anchor("to", Some(side));
        assert_eq!(arrow.anchor("to"), Some(side));
    }
}
