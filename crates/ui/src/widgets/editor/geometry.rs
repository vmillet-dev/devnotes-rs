//! Where each line sits. Only what is on screen is laid out; the rest counts as many rows as its
//! length would wrap to, until it is shown and measured. A line too long to be laid out at once is
//! cut in stretches, one under another. Unwrapped, a stretch is one row, and nothing is estimated.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::{Color32, FontId, Galley, Pos2, Rangef, Rect, Ui, Vec2, vec2};
use text::Buffer;

use super::{Colours, Decoration, Mark};
use crate::theme::palette;
use crate::theme::tokens::Palette;

/// How much further in than the line's own text a wrapped row starts.
const HANG_COLUMNS: usize = 2;
/// The most of a line laid out at once, in `char`s: a minified file is one line, and laid out
/// whole at each frame it froze the window.
pub(crate) const LONGEST: usize = 2_000;

/// What a frame lays out with.
pub(crate) struct Frame {
    pub font: FontId,
    pub row_height: f32,
    pub char_width: f32,
    /// The text's width when lines wrap.
    pub wrap: Option<f32>,
    /// Where a line's text starts, on screen.
    pub text_left: f32,
    pub top: f32,
}

/// A line, or a part of one longer than [`LONGEST`].
pub struct Stretch {
    pub line: usize,
    /// Its `char`s within the line.
    pub columns: Range<usize>,
    pub text: String,
}

/// The `char`s of the `nth` stretch, within its line.
pub(crate) fn columns(buffer: &Buffer, line: usize, nth: usize) -> Range<usize> {
    let length = buffer.line_len(line);
    (nth * LONGEST).min(length)..((nth + 1) * LONGEST).min(length)
}

/// The lines' heights, known or estimated, and where each one starts.
#[derive(Debug, Default)]
pub struct Lines {
    heights: Vec<f32>,
    /// The stretches' own, for each line cut in several.
    cut: BTreeMap<usize, Vec<f32>>,
    /// `tops[i]` is line `i`'s, from the text's top; one more than the lines, the total last.
    tops: Vec<f32>,
    /// The longest line's width unwrapped, kept until an edit may have changed it.
    widest: Option<f32>,
    wrap: Option<f32>,
}

impl Lines {
    /// From this line on, the heights are measured again. ⚠️ The line keeps those of its
    /// stretches: estimated anew, they would move the text under the hand typing in the last.
    pub(crate) fn forget_from(&mut self, line: usize) {
        self.heights.truncate(line);
        self.cut.retain(|cut, _| *cut <= line);
        self.widest = None;
    }

    pub(crate) fn measure(&mut self, buffer: &Buffer, frame: &Frame) {
        if self.wrap != frame.wrap {
            self.heights.clear();
            self.cut.clear();
            self.wrap = frame.wrap;
        }
        let count = buffer.line_count();
        self.heights.truncate(count);
        for line in self.heights.len()..count {
            let length = buffer.line_len(line);
            let known = self.cut.remove(&line).unwrap_or_default();
            if length <= LONGEST {
                self.heights.push(estimate(length, frame));
                continue;
            }
            let heights: Vec<f32> = (0..length.div_ceil(LONGEST))
                .map(|nth| known.get(nth).copied().unwrap_or_else(|| estimate(LONGEST, frame)))
                .collect();
            self.heights.push(heights.iter().sum());
            self.cut.insert(line, heights);
        }
        self.tops.clear();
        self.tops.reserve(count + 1);
        let mut top = 0.0;
        for height in &self.heights {
            self.tops.push(top);
            top += height;
        }
        self.tops.push(top);
    }

    pub(crate) fn total(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    pub(crate) fn top(&self, line: usize) -> f32 {
        self.tops.get(line).copied().unwrap_or(0.0)
    }

    /// The line at `y` from the text's top, the last one below the text.
    pub(crate) fn line_at(&self, y: f32) -> usize {
        let lines = self.tops.len().saturating_sub(1);
        let after = self.tops.partition_point(|top| *top <= y);
        after.saturating_sub(1).min(lines.saturating_sub(1))
    }

    /// Each stretch of `line`, with its rows from the text's top.
    fn stretches(&self, line: usize) -> impl Iterator<Item = (usize, Rangef)> {
        let whole = self.heights.get(line).map_or(&[][..], std::slice::from_ref);
        let heights = self.cut.get(&line).map_or(whole, Vec::as_slice);
        let mut top = self.top(line);
        heights.iter().enumerate().map(move |(nth, height)| {
            let rows = Rangef::new(top, top + height);
            top = rows.max;
            (nth, rows)
        })
    }

    /// Those of `line` that show between two heights of the text, each with its top.
    pub(crate) fn shown(&self, line: usize, between: Rangef) -> Vec<(usize, f32)> {
        self.stretches(line)
            .filter(|(_, rows)| rows.min <= between.max && rows.max >= between.min)
            .map(|(nth, rows)| (nth, rows.min))
            .collect()
    }

    /// What a stretch measured once laid out: its rows from now on.
    pub(crate) fn set_height(&mut self, line: usize, nth: usize, height: f32) {
        let line_height = match self.cut.get_mut(&line) {
            Some(heights) => {
                heights[nth] = height;
                heights.iter().sum()
            }
            None => height,
        };
        if let Some(known) = self.heights.get_mut(line) {
            *known = line_height;
        }
    }

    /// Unwrapped, as wide as the longest stretch; wrapped, the text's width.
    pub(crate) fn widest(&mut self, buffer: &Buffer, frame: &Frame) -> f32 {
        if let Some(width) = frame.wrap {
            return width;
        }
        *self.widest.get_or_insert_with(|| {
            let longest = (0..buffer.line_count()).map(|line| buffer.line_len(line)).max().unwrap_or(0);
            #[expect(clippy::cast_precision_loss, reason = "a line's length")]
            let width = (longest.min(LONGEST) + 2) as f32 * frame.char_width;
            width
        })
    }
}

/// The rows of `length` monospace `char`s if they wrap at their width; one otherwise.
fn estimate(length: usize, frame: &Frame) -> f32 {
    let Some(width) = frame.wrap else {
        return frame.row_height;
    };
    #[expect(clippy::cast_precision_loss, reason = "a line's length")]
    let wide = length as f32 * frame.char_width;
    (wide / width).ceil().max(1.0) * frame.row_height
}

/// What one line is drawn with besides its text.
pub(crate) struct Paint<'a> {
    pub colours: Option<Colours<'a>>,
    pub decorations: &'a [Decoration],
}

/// The `nth` stretch of `line` laid out at its place's width, its wrapped rows hung under the
/// line's indent. Coloured and decorated when `paint` is given; plain for hit-testing, which only
/// reads positions.
pub(crate) fn galley(
    ui: &Ui,
    buffer: &Buffer,
    (line, nth): (usize, usize),
    frame: &Frame,
    paint: Option<&Paint<'_>>,
) -> Arc<Galley> {
    let columns = columns(buffer, line, nth);
    let start = buffer.line_start(line);
    let text = buffer.rope().slice(start + columns.start..start + columns.end).to_string();
    let stretch = Stretch { line, columns, text };
    let hang = frame.wrap.map(|width| hang(buffer, line, frame).min(width / 2.0));
    let mut job = LayoutJob::default();
    job.wrap.max_width = frame.wrap.map_or(f32::INFINITY, |width| width - hang.unwrap_or(0.0));
    let p = palette(ui.ctx());
    let runs = match paint {
        Some(paint) => runs(&stretch, start, paint, p),
        None => vec![(stretch.columns.len(), p.text_0, Color32::TRANSPARENT)],
    };
    let mut chars = stretch.text.char_indices().map(|(byte, _)| byte).chain([stretch.text.len()]);
    let (mut from, mut written) = (0, 0);
    for (to, color, background) in runs {
        let end = chars.nth(to - written).unwrap_or(stretch.text.len());
        written = to + 1;
        let format = TextFormat { font_id: frame.font.clone(), color, background, ..TextFormat::default() };
        job.append(&stretch.text[from..end], 0.0, format);
        from = end;
    }
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    // The line's first row alone starts at its place.
    let first = usize::from(nth == 0);
    match hang {
        Some(hang) if galley.rows.len() > first => {
            let mut hanging = (*galley).clone();
            for row in hanging.rows.iter_mut().skip(first) {
                row.pos.x += hang;
            }
            hanging.rect.max.x += hang;
            Arc::new(hanging)
        }
        _ => galley,
    }
}

/// How far in the rows of a wrapped line start after its first.
fn hang(buffer: &Buffer, line: usize, frame: &Frame) -> f32 {
    let leading: usize = buffer
        .rope()
        .line(line)
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum();
    #[expect(clippy::cast_precision_loss, reason = "a few columns")]
    let hang = (leading + HANG_COLUMNS) as f32 * frame.char_width;
    hang
}

/// The stretch cut where its colour or its decoration changes: each run's end and look.
fn runs(
    stretch: &Stretch,
    line_start: usize,
    paint: &Paint<'_>,
    p: &Palette,
) -> Vec<(usize, Color32, Color32)> {
    let length = stretch.columns.len();
    let start = line_start + stretch.columns.start;
    let colours = paint.colours.map_or_else(Vec::new, |colours| colours(stretch));
    let decorations: Vec<(Range<usize>, Mark)> = paint
        .decorations
        .iter()
        .filter(|decoration| decoration.range.start < start + length && decoration.range.end > start)
        .map(|decoration| {
            let from = decoration.range.start.saturating_sub(start);
            let to = (decoration.range.end - start).min(length);
            (from..to, decoration.mark)
        })
        .collect();
    let mut ends: Vec<usize> = colours
        .iter()
        .map(|(range, _)| range)
        .chain(decorations.iter().map(|(range, _)| range))
        .flat_map(|range| [range.start, range.end])
        .filter(|cut| (1..length).contains(cut))
        .collect();
    ends.push(length);
    ends.sort_unstable();
    ends.dedup();
    // The runs a range covers: those that end in it.
    let within = |range: &Range<usize>| {
        let at = |cut: usize| ends.partition_point(|end| *end <= cut);
        at(range.start)..at(range.end)
    };
    let mut looks = vec![(p.text_0, None); ends.len()];
    for (range, colour) in &colours {
        for (ink, _) in &mut looks[within(range)] {
            *ink = *colour;
        }
    }
    for (range, mark) in &decorations {
        for (_, strongest) in &mut looks[within(range)] {
            *strongest = (*strongest).max(Some(*mark));
        }
    }
    let look = |(ink, mark)| match mark {
        Some(Mark::Field) => (p.amber_text, p.amber_fill.gamma_multiply(0.1)),
        Some(Mark::Match) => (ink, p.bg_3),
        Some(Mark::CurrentMatch) => (ink, p.amber_dim),
        None => (ink, Color32::TRANSPARENT),
    };
    ends.into_iter()
        .zip(looks.into_iter().map(look))
        .map(|(end, (colour, background))| (end, colour, background))
        .collect()
}

/// Where a line is drawn: the text's left, its top.
pub(crate) fn origin(lines: &Lines, line: usize, frame: &Frame) -> Pos2 {
    Pos2::new(frame.text_left, frame.top + lines.top(line))
}

/// The caret's rectangle at `at`, on screen.
pub(crate) fn caret_rect(ui: &Ui, buffer: &Buffer, lines: &Lines, at: usize, frame: &Frame) -> Rect {
    let line = buffer.line_of(at);
    let column = at - buffer.line_start(line);
    // Between two stretches, at the start of the one below, but at the line's very end.
    let stretch = lines.stretches(line).take(column / LONGEST + 1).last();
    let (nth, top) = stretch.map_or((0, 0.0), |(nth, rows)| (nth, rows.min));
    let galley = galley(ui, buffer, (line, nth), frame, None);
    let local = galley.pos_from_cursor(CCursor::new(column - nth * LONGEST));
    local.translate(vec2(frame.text_left, frame.top + top))
}

/// The stretch of the text under `pos`: where its first `char` is, and `pos` within it.
struct Under {
    start: usize,
    length: usize,
    galley: Arc<Galley>,
    local: Vec2,
}

fn under(ui: &Ui, buffer: &Buffer, lines: &Lines, pos: Pos2, frame: &Frame) -> Under {
    let y = pos.y - frame.top;
    let line = lines.line_at(y);
    let stretch = lines.stretches(line).take_while(|(_, rows)| rows.min <= y).last();
    let (nth, top) = stretch.map_or((0, 0.0), |(nth, rows)| (nth, rows.min));
    let columns = columns(buffer, line, nth);
    Under {
        start: buffer.line_start(line) + columns.start,
        length: columns.len(),
        galley: galley(ui, buffer, (line, nth), frame, None),
        local: vec2(pos.x - frame.text_left, y - top),
    }
}

/// The character under `pos`: the caret goes to the nearer side of it.
pub(crate) fn char_at(ui: &Ui, buffer: &Buffer, lines: &Lines, pos: Pos2, frame: &Frame) -> usize {
    let under = under(ui, buffer, lines, pos, frame);
    let cursor = under.galley.cursor_from_pos(under.local);
    let before = under.local.x < under.galley.pos_from_cursor(cursor).center().x;
    under.start + cursor.index.0.saturating_sub(usize::from(before))
}

/// The position under `pos`, on screen.
pub(crate) fn hit(ui: &Ui, buffer: &Buffer, lines: &Lines, pos: Pos2, frame: &Frame) -> usize {
    if pos.y < frame.top {
        return 0;
    }
    let under = under(ui, buffer, lines, pos, frame);
    under.start + under.galley.cursor_from_pos(under.local).index.0.min(under.length)
}
