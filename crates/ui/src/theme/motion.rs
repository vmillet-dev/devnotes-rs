//! The reference's durations, the only motion the interface has. One switch, [`set_reduced`], turns all of it off, like the reference's single
//! `prefers-reduced-motion` block: what is added later is cut without being named.

use egui::{Context, Id, Pos2, Stroke, Ui};

/// What follows the pointer: a hover fill, a chip's state, a control appearing under it.
pub const FAST: f32 = 0.12;
/// A spinner's turn, the one motion that lasts.
pub const TURN: f32 = 0.8;
/// Not a motion: how long a mark left by an action takes to fade, so the eye can find it.
pub const MARK: f32 = 2.0;
/// Not a motion: how long a report stays before it goes by itself, counted away from the
/// pointer.
pub const REPORT: f32 = 6.0;
/// Not a motion: how long a search or a live tool waits after the last key, so a burst of keys
/// asks once.
pub const TYPING: f32 = 0.15;
/// Not a motion: the same for work on two whole texts, which a keystroke is not worth redoing.
pub const TYPING_HEAVY: f32 = 0.25;
/// Not a motion: three cards dragged in a row are one write, and a quit right after a drop still
/// beats it.
pub const LAYOUT_SAVE: f32 = 0.4;

/// Turns every animation off, egui's own included.
pub fn set_reduced(ctx: &Context, reduced: bool) {
    ctx.data_mut(|data| data.insert_temp(reduced_id(), reduced));
    ctx.all_styles_mut(|style| style.animation_time = if reduced { 0.0 } else { FAST });
}

pub fn reduced(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(reduced_id()).unwrap_or(false))
}

fn reduced_id() -> Id {
    Id::unique("theme.motion.reduced")
}

/// What is left of a mark set at `since` (in `input.time`): 1 when set, 0 once faded.
pub fn fading(ctx: &Context, since: f64) -> f32 {
    if reduced(ctx) {
        return 0.0;
    }
    let now = ctx.input(|input| input.time);
    #[allow(clippy::cast_possible_truncation)]
    let left = 1.0 - ((now - since) as f32 / MARK).clamp(0.0, 1.0);
    if left > 0.0 {
        ctx.request_repaint();
    }
    left
}

/// A spinner of `radius` around `centre`: three quarters of a circle turning once a `TURN`,
/// still under reduced motion.
pub fn spinner(ui: &Ui, centre: Pos2, radius: f32, stroke: Stroke) {
    let ctx = ui.ctx();
    let start = if reduced(ctx) {
        0.0
    } else {
        ctx.request_repaint();
        #[allow(clippy::cast_possible_truncation)]
        let turn = (ctx.input(|input| input.time) / f64::from(TURN)).fract() as f32;
        turn * std::f32::consts::TAU
    };
    let points: Vec<Pos2> = (0..=24)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = start + step as f32 / 24.0 * 1.5 * std::f32::consts::PI;
            centre + radius * egui::vec2(angle.cos(), angle.sin())
        })
        .collect();
    ui.painter().add(egui::Shape::line(points, stroke));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn frame(ctx: &Context, time: f64, mut draw: impl FnMut(&Context)) {
        crate::testing::frame(ctx, time, |ui| draw(ui.ctx()));
    }

    #[test]
    fn reduced_motion_cuts_every_mark() {
        let ctx = Context::default();
        set_reduced(&ctx, true);

        frame(&ctx, 0.0, |ctx| {
            assert!(fading(ctx, 0.0) < f32::EPSILON);
        });
        assert!(ctx.global_style().animation_time < f32::EPSILON);
    }

    #[test]
    fn a_mark_fades_over_its_two_seconds() {
        let ctx = Context::default();

        frame(&ctx, 1.0, |ctx| {
            assert!((fading(ctx, 0.0) - 0.5).abs() < 0.01);
            assert!(fading(ctx, -5.0) < f32::EPSILON);
        });
    }

    /// The test `scripts/motion.test.mjs` was: a duration typed anywhere else would escape
    /// the reduced-motion switch.
    #[test]
    fn no_duration_is_written_outside_this_module() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        for file in rust_files(&source) {
            if file.ends_with(Path::new("theme").join("motion.rs")) {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            for (number, line) in text.lines().enumerate() {
                if writes_a_duration(line) || names_a_duration(line) {
                    offenders.push(format!("{}:{}", file.display(), number + 1));
                }
            }
        }

        assert!(offenders.is_empty(), "durations outside theme::motion: {offenders:?}");
    }

    fn writes_a_duration(line: &str) -> bool {
        const CALLS: [&str; 5] = [
            "_with_time(",
            "request_repaint_after(",
            "Duration::from_millis(",
            "Duration::from_secs_f32(",
            "animation_time =",
        ];
        CALLS.iter().any(|call| {
            line.split(call).skip(1).any(|rest| {
                let arguments = rest.split(')').next().unwrap_or_default();
                arguments.split(',').any(|argument| {
                    let argument = argument.trim().trim_end_matches(';');
                    argument.trim_end_matches("_f32").parse::<f64>().is_ok()
                })
            })
        })
    }

    /// A constant named for a wait and set to a number: the escape the calls' check left open.
    fn names_a_duration(line: &str) -> bool {
        const WAITS: [&str; 6] = ["DEBOUNCE", "DELAY", "FEEDBACK", "TIMEOUT", "DURATION", "LINGER"];
        let line = line.trim();
        let Some((name, value)) = line.split_once("const ").and_then(|(_, rest)| rest.split_once('=')) else {
            return false;
        };
        let seconds = name.contains(": f32") || name.contains(": f64");
        seconds
            && WAITS.iter().any(|word| name.contains(word))
            && value
                .trim()
                .trim_end_matches(';')
                .trim_end_matches("_f32")
                .parse::<f64>()
                .is_ok()
    }

    fn rust_files(directory: &Path) -> Vec<std::path::PathBuf> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files.extend(rust_files(&path));
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
        files
    }

    #[test]
    fn the_sweep_sees_a_typed_duration() {
        assert!(writes_a_duration("ctx.animate_bool_with_time(id, on, 0.2)"));
        assert!(writes_a_duration("ctx.request_repaint_after(Duration::from_millis(300))"));
        assert!(!writes_a_duration("ctx.animate_bool_with_time(id, on, motion::FAST)"));
        assert!(names_a_duration("const DEBOUNCE: f64 = 0.250;"));
        assert!(!names_a_duration("const DEBOUNCE: f32 = motion::TYPING;"));
        assert!(!names_a_duration("const SHORTEST_TIMEOUT: u32 = 100;"));
    }
}
