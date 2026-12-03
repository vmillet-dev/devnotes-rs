//! Where things go on the drawing (the reference's `drawing-geometry.ts`): an arrow's shaft and
//! head, where it leaves a shape it is bound to, a box dragged, a diamond's corners, a picture's
//! scale and frame.

use crate::scene::PathCommand;

/// A point of the scene, in its units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// An axis-aligned box, from its top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// An arrow's two ends, `[x1, y1, x2, y2]`, kept on it so it can be redrawn from them.
pub type Ends = [f64; 4];

/// How long the head of an arrow is, along it.
const HEAD: f64 = 12.0;

/// How far the pen moves before a point of its line counts (Fabric's `decimate`).
const PEN_DECIMATE: f64 = 0.4;

/// Room around what is drawn, in a picture taken of it.
pub const MARGIN: f64 = 24.0;

/// The shaft to the foot of the head, then the head as a closed triangle the fill paints; one
/// decimal kept, as the scene stores it.
pub fn arrow_path([x1, y1, x2, y2]: Ends) -> [PathCommand; 6] {
    let length = (x2 - x1).hypot(y2 - y1);
    let length = if length == 0.0 { 1.0 } else { length };
    let (ux, uy) = ((x2 - x1) / length, (y2 - y1) / length);
    let reach = HEAD.min(length);
    let (foot_x, foot_y) = (x2 - ux * reach, y2 - uy * reach);
    let half = reach / 2.0;
    let at = |x: f64, y: f64| Point {
        x: (x * 10.0).round() / 10.0,
        y: (y * 10.0).round() / 10.0,
    };
    [
        PathCommand::Move(at(x1, y1)),
        PathCommand::Line(at(foot_x, foot_y)),
        PathCommand::Move(at(x2, y2)),
        PathCommand::Line(at(foot_x - uy * half, foot_y + ux * half)),
        PathCommand::Line(at(foot_x + uy * half, foot_y - ux * half)),
        PathCommand::Close,
    ]
}

/// A number as JavaScript writes it: no `-0`.
pub(crate) fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    value.to_string()
}

impl Box {
    pub fn centre(&self) -> Point {
        Point {
            x: self.left + self.width / 2.0,
            y: self.top + self.height / 2.0,
        }
    }
}

/// Where a line from the box's centre toward a point leaves the box: an arrow stops there.
pub fn edge_point(bounds: &Box, toward: Point) -> Point {
    let centre = bounds.centre();
    let (dx, dy) = (toward.x - centre.x, toward.y - centre.y);
    if dx == 0.0 && dy == 0.0 {
        return centre;
    }
    let along = |half: f64, delta: f64| {
        if delta == 0.0 {
            f64::INFINITY
        } else {
            half / delta.abs()
        }
    };
    let scale = along(bounds.width / 2.0, dx).min(along(bounds.height / 2.0, dy));
    Point {
        x: centre.x + dx * scale,
        y: centre.y + dy * scale,
    }
}

/// What an end of an arrow holds on to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Held {
    /// The edge of a shape, wherever it faces the other end.
    Edge(Box),
    /// The point chosen on it.
    At(Point),
}

impl Held {
    /// What the other end faces.
    fn aim(&self) -> Point {
        match self {
            Self::Edge(bounds) => bounds.centre(),
            Self::At(point) => *point,
        }
    }

    fn facing(&self, other: Point) -> Point {
        match self {
            Self::Edge(bounds) => edge_point(bounds, other),
            Self::At(point) => *point,
        }
    }
}

/// An arrow's ends once the shapes it starts or ends on have moved: each bound end on the edge
/// of its shape, facing the other end — the other shape's centre when both are bound — or on the
/// point chosen.
pub fn bound_ends(ends: Ends, from: Option<&Held>, to: Option<&Held>) -> Ends {
    let [x1, y1, x2, y2] = ends;
    let start = from.map_or(Point { x: x1, y: y1 }, Held::aim);
    let end = to.map_or(Point { x: x2, y: y2 }, Held::aim);
    let first = from.map_or(start, |held| held.facing(end));
    let last = to.map_or(end, |held| held.facing(start));
    [first.x, first.y, last.x, last.y]
}

/// The box a drag from one corner to the other covers, whichever way it went.
pub fn drag_box(from: Point, to: Point) -> Box {
    Box {
        left: from.x.min(to.x),
        top: from.y.min(to.y),
        width: (to.x - from.x).abs(),
        height: (to.y - from.y).abs(),
    }
}

pub fn diamond_points(width: f64, height: f64) -> [Point; 4] {
    [
        Point {
            x: width / 2.0,
            y: 0.0,
        },
        Point {
            x: width,
            y: height / 2.0,
        },
        Point {
            x: width / 2.0,
            y: height,
        },
        Point {
            x: 0.0,
            y: height / 2.0,
        },
    ]
}

/// The scale a picture is taken at: its longest side brought to `longest`, never enlarged past
/// `most`.
pub fn picture_scale(bounds: &Box, longest: f64, most: f64) -> f64 {
    let side = bounds.width.max(bounds.height).max(1.0);
    most.min(longest / side)
}

/// The box around every box, with room around it; `None` when nothing is drawn.
pub fn scene_box(boxes: &[Box], margin: f64) -> Option<Box> {
    let left = boxes.iter().map(|b| b.left).reduce(f64::min)? - margin;
    let top = boxes.iter().map(|b| b.top).reduce(f64::min)? - margin;
    let right = boxes.iter().map(|b| b.left + b.width).reduce(f64::max)? + margin;
    let bottom = boxes.iter().map(|b| b.top + b.height).reduce(f64::max)? + margin;
    Some(Box {
        left,
        top,
        width: right - left,
        height: bottom - top,
    })
}

/// What the commands of a path cover, curves to their furthest; `None` for no point at all.
pub fn path_box(path: &[PathCommand]) -> Option<Box> {
    let mut points = Vec::new();
    let mut from = None;
    for command in path {
        match *command {
            PathCommand::Move(to) | PathCommand::Line(to) => {
                points.push(to);
                from = Some(to);
            }
            PathCommand::Quad(control, to) => {
                points.push(to);
                if let Some(from) = from {
                    points.extend(furthest(from, control, to).into_iter().flatten());
                }
                from = Some(to);
            }
            PathCommand::Close => {}
        }
    }
    points_box(&points)
}

/// A line drawn by hand as the pen stores it (Fabric's `PencilBrush`): points too close to the
/// last one dropped, then a curve through the middles of what is left. `None` for a line that
/// went nowhere, which Fabric does not make.
pub fn smooth_path(points: &[Point]) -> Option<Vec<PathCommand>> {
    let points = decimated(points);
    let (first, last) = (*points.first()?, *points.last()?);
    if points.len() < 2 || points.iter().all(|point| *point == first) {
        return None;
    }
    let mut path = vec![PathCommand::Move(first)];
    for pair in points.windows(2) {
        let (control, next) = (pair[0], pair[1]);
        if control != next {
            let middle = Point {
                x: f64::midpoint(control.x, next.x),
                y: f64::midpoint(control.y, next.y),
            };
            path.push(PathCommand::Quad(control, middle));
        }
    }
    path.push(PathCommand::Line(last));
    Some(path)
}

fn decimated(points: &[Point]) -> Vec<Point> {
    let Some((&last, inner)) = points.split_last() else {
        return Vec::new();
    };
    let mut kept: Vec<Point> = inner.first().copied().into_iter().collect();
    for point in inner.iter().skip(1) {
        if kept
            .last()
            .is_some_and(|held| (held.x - point.x).hypot(held.y - point.y) >= PEN_DECIMATE)
        {
            kept.push(*point);
        }
    }
    kept.push(last);
    kept
}

/// Where a curve turns, on each axis it turns on, as a point of the box around it.
fn furthest(from: Point, control: Point, to: Point) -> [Option<Point>; 2] {
    let at = |t: f64| Point {
        x: quadratic(from.x, control.x, to.x, t),
        y: quadratic(from.y, control.y, to.y, t),
    };
    let turn = |from: f64, control: f64, to: f64| {
        let t = (from - control) / (from - 2.0 * control + to);
        (t > 0.0 && t < 1.0).then(|| at(t))
    };
    [turn(from.x, control.x, to.x), turn(from.y, control.y, to.y)]
}

fn quadratic(from: f64, control: f64, to: f64, t: f64) -> f64 {
    let rest = 1.0 - t;
    rest * rest * from + 2.0 * rest * t * control + t * t * to
}

/// The box around some points; `None` for none.
pub fn points_box(points: &[Point]) -> Option<Box> {
    let left = points.iter().map(|point| point.x).reduce(f64::min)?;
    let top = points.iter().map(|point| point.y).reduce(f64::min)?;
    let right = points.iter().map(|point| point.x).reduce(f64::max)?;
    let bottom = points.iter().map(|point| point.y).reduce(f64::max)?;
    Some(Box {
        left,
        top,
        width: right - left,
        height: bottom - top,
    })
}

#[cfg(test)]
#[expect(clippy::float_cmp, reason = "whole numbers, exact in a double")]
mod tests {
    use super::*;

    const BOX: Box = Box {
        left: 0.0,
        top: 0.0,
        width: 100.0,
        height: 50.0,
    };

    fn at(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn an_arrow_is_its_shaft_to_the_head_then_the_head_closed() {
        use PathCommand::{Close, Line, Move};

        assert_eq!(
            arrow_path([0.0, 0.0, 100.0, 0.0]),
            [
                Move(at(0.0, 0.0)),
                Line(at(88.0, 0.0)),
                Move(at(100.0, 0.0)),
                Line(at(88.0, 6.0)),
                Line(at(88.0, -6.0)),
                Close
            ]
        );
        assert_eq!(arrow_path([0.0, 0.0, 0.0, 4.0])[3], Line(at(-2.0, 0.0)));
        assert_eq!(arrow_path([5.0, 5.0, 5.0, 5.0])[3], Line(at(5.0, 5.0)));
    }

    #[test]
    fn a_line_from_the_centre_stops_where_it_leaves_the_box() {
        assert_eq!(edge_point(&BOX, at(200.0, 25.0)), at(100.0, 25.0));
        assert_eq!(edge_point(&BOX, at(50.0, -100.0)), at(50.0, 0.0));
        assert_eq!(edge_point(&BOX, at(100.0, 75.0)), at(75.0, 50.0));
        assert_eq!(edge_point(&BOX, at(150.0, 75.0)), at(100.0, 50.0));
        assert_eq!(edge_point(&BOX, at(50.0, 25.0)), at(50.0, 25.0));
    }

    #[test]
    fn each_bound_end_is_on_its_shape_facing_the_other() {
        let left = Held::Edge(BOX);
        let right = Held::Edge(Box { left: 200.0, ..BOX });
        assert_eq!(
            bound_ends([0.0; 4], Some(&left), Some(&right)),
            [100.0, 25.0, 200.0, 25.0]
        );
        assert_eq!(
            bound_ends([0.0, 0.0, 50.0, 300.0], Some(&left), None),
            [50.0, 50.0, 50.0, 300.0]
        );
        assert_eq!(
            bound_ends([400.0, 25.0, 0.0, 0.0], None, Some(&right)),
            [400.0, 25.0, 300.0, 25.0]
        );
        assert_eq!(
            bound_ends([1.0, 2.0, 3.0, 4.0], None, None),
            [1.0, 2.0, 3.0, 4.0]
        );
    }

    #[test]
    fn an_end_on_a_chosen_point_stays_on_it_and_the_other_faces_it() {
        let top = Held::At(at(50.0, 0.0));
        let second = Box { left: 200.0, ..BOX };
        let [x1, y1, x2, y2] = bound_ends([0.0; 4], Some(&top), Some(&Held::Edge(second)));
        assert_eq!((x1, y1), (50.0, 0.0));
        assert_eq!(at(x2, y2), edge_point(&second, at(50.0, 0.0)));
    }

    #[test]
    fn a_drag_reads_whichever_way_it_went() {
        let covered = Box {
            left: 10.0,
            top: 40.0,
            width: 40.0,
            height: 20.0,
        };
        for (from, to) in [
            (at(50.0, 40.0), at(10.0, 60.0)),
            (at(10.0, 40.0), at(50.0, 60.0)),
            (at(50.0, 60.0), at(10.0, 40.0)),
        ] {
            assert_eq!(drag_box(from, to), covered);
        }
    }

    #[test]
    fn a_diamond_has_its_corners_mid_side() {
        assert_eq!(
            diamond_points(40.0, 20.0),
            [at(20.0, 0.0), at(40.0, 10.0), at(20.0, 20.0), at(0.0, 10.0)]
        );
    }

    #[test]
    fn a_picture_s_longest_side_is_brought_to_its_size_never_enlarged_too_much() {
        for (width, height, scale) in [
            (800.0, 200.0, 0.5),
            (200.0, 800.0, 0.5),
            (100.0, 50.0, 2.0),
            (0.0, 0.0, 2.0),
        ] {
            let bounds = Box {
                width,
                height,
                ..BOX
            };
            assert_eq!(
                picture_scale(&bounds, 400.0, 2.0),
                scale,
                "{width} {height}"
            );
        }
        assert_eq!(
            picture_scale(
                &Box {
                    width: 0.5,
                    height: 0.0,
                    ..BOX
                },
                400.0,
                900.0
            ),
            400.0
        );
    }

    #[test]
    fn a_scene_is_framed_by_all_that_is_on_it_with_room_around() {
        let small = Box {
            left: 150.0,
            top: -20.0,
            width: 10.0,
            height: 10.0,
        };
        assert_eq!(
            scene_box(&[BOX, small], 10.0),
            Some(Box {
                left: -10.0,
                top: -30.0,
                width: 180.0,
                height: 90.0
            })
        );
        assert_eq!(scene_box(&[], MARGIN), None);
    }

    #[test]
    fn a_path_is_covered_to_where_its_curves_turn() {
        use PathCommand::{Close, Line, Move, Quad};

        let covered =
            |path: &[PathCommand]| path_box(path).map(|b| [b.left, b.top, b.width, b.height]);

        assert_eq!(
            covered(&[Move(at(1.0, 2.0)), Line(at(5.0, 9.0)), Close]),
            Some([1.0, 2.0, 4.0, 7.0])
        );
        // A curve up to its control and back: it goes half the way.
        assert_eq!(
            covered(&[Move(at(0.0, 0.0)), Quad(at(10.0, 20.0), at(20.0, 0.0))]),
            Some([0.0, 0.0, 20.0, 10.0])
        );
        // The second curve starts where the first ended.
        assert_eq!(
            covered(&[
                Move(at(0.0, 0.0)),
                Quad(at(5.0, 0.0), at(10.0, 0.0)),
                Quad(at(20.0, 0.0), at(10.0, 10.0))
            ]),
            Some([0.0, 0.0, 15.0, 10.0])
        );
        // A control between its ends turns nowhere.
        assert_eq!(
            covered(&[Move(at(0.0, 0.0)), Quad(at(1.0, 5.0), at(10.0, 10.0))]),
            Some([0.0, 0.0, 10.0, 10.0])
        );
        assert_eq!(
            covered(&[Quad(at(9.0, 9.0), at(1.0, 1.0))]),
            Some([1.0, 1.0, 0.0, 0.0])
        );
        assert_eq!(covered(&[Close]), None);
        assert_eq!(covered(&[]), None);
    }

    #[test]
    fn a_line_by_hand_is_a_curve_through_the_middles_of_its_points() {
        use PathCommand::{Line, Move, Quad};

        assert_eq!(
            smooth_path(&[at(0.0, 0.0), at(10.0, 0.0), at(20.0, 10.0)]),
            Some(vec![
                Move(at(0.0, 0.0)),
                Quad(at(0.0, 0.0), at(5.0, 0.0)),
                Quad(at(10.0, 0.0), at(15.0, 5.0)),
                Line(at(20.0, 10.0)),
            ])
        );
    }

    /// The first and the last are kept, whatever is between.
    #[test]
    fn points_too_close_to_the_last_one_kept_are_dropped() {
        let near = PEN_DECIMATE / 2.0;
        let kept = decimated(&[
            at(0.0, 0.0),
            at(near, 0.0),
            at(PEN_DECIMATE, 0.0),
            at(PEN_DECIMATE + near, 0.0),
            at(PEN_DECIMATE * 3.0, 0.0),
            at(PEN_DECIMATE * 3.0 + near, 0.0),
        ]);

        assert_eq!(
            kept,
            [
                at(0.0, 0.0),
                at(PEN_DECIMATE, 0.0),
                at(PEN_DECIMATE * 3.0, 0.0),
                at(PEN_DECIMATE * 3.0 + near, 0.0)
            ]
        );
        assert!(decimated(&[]).is_empty());
    }

    #[test]
    fn a_line_that_went_nowhere_is_none() {
        let here = at(3.0, 4.0);
        for points in [vec![], vec![here], vec![here; 2], vec![here; 5]] {
            assert_eq!(smooth_path(&points), None, "{points:?}");
        }
        assert!(smooth_path(&[here, at(3.0, 5.0)]).is_some());
    }
}
