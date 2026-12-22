//! A formatted Note drawn (the reference's `.rich-text`): each block laid out as one `LayoutJob` —
//! headings, emphasis, lists and tasks, quotes, tables, coloured code blocks, links, rules —
//! stacked in its rhythm; egui's galley cache keeps each block's layout between frames. Read, it
//! answers a link clicked, `http` and `https` alone (the reference's `createRichViewer`). Edited,
//! it paints the selection under the text and says where each leaf was laid out, for the editor
//! to place the caret and read a click; the blocks off the screen are not laid out (`OnScreen`).

use crate::theme::tokens::{font, gap, radius};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Galley, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextFormat, Ui, Vec2, pos2, vec2,
};
use richtext::picture::drawing_id;
use richtext::{Block, Document, Inline, Item, ListKind, Marks, Selection};

use crate::theme::palette;
use crate::theme::tokens::Palette;

/// The body's size; headings and code are sized from it, as the reference's `em`s were.
const BODY: f32 = 14.0;
const LINE_HEIGHT: f32 = 1.65;
/// `> * + *`: 0.7em between blocks.
const GAP: f32 = 0.7;
const INDENT: f32 = 1.4;
const CODE_SIZE: f32 = 12.5;

/// A leaf as this frame laid it out.
pub struct Laid {
    pub path: Vec<usize>,
    pub origin: Pos2,
    pub galley: Arc<Galley>,
}

/// The room each block of a Note takes, by what it holds: a change costs the block changed.
#[derive(Default)]
pub struct Heights {
    /// The count of the changes the keys were read at.
    read_at: Option<u64>,
    keys: Vec<u64>,
    known: HashMap<u64, f32>,
    /// The width and the pixels a point the heights were measured at, as bits.
    measured_at: [u32; 2],
}

impl Heights {
    fn follow(&mut self, ui: &Ui, blocks: &[Block], changes: u64) {
        let at = [ui.available_width(), ui.pixels_per_point()].map(f32::to_bits);
        if self.measured_at != at {
            self.known.clear();
            self.measured_at = at;
        }
        if self.read_at != Some(changes) || self.keys.len() != blocks.len() {
            self.read_at = Some(changes);
            self.keys = blocks.iter().map(key_of).collect();
            let held: HashSet<u64> = self.keys.iter().copied().collect();
            self.known.retain(|key, _| held.contains(key));
        }
    }
}

fn key_of(block: &Block) -> u64 {
    let mut hasher = DefaultHasher::new();
    block.hash(&mut hasher);
    hasher.finish()
}

/// A document laid out where it shows alone: a long one, laid out whole, held every frame.
struct OnScreen<'a> {
    heights: &'a mut Heights,
    changes: u64,
    kept: &'a [usize],
}

/// What a frame drew: each leaf, each task's box, and a link clicked.
#[derive(Default)]
pub struct Painted {
    pub leaves: Vec<Laid>,
    /// A task's box clicked: the path of its list and the item's index.
    pub ticked: Option<(Vec<usize>, usize)>,
    /// Read: clicked; edited: clicked with Ctrl.
    pub link: Option<String>,
    /// The drawings whose picture was never asked for.
    pub wanted: Vec<String>,
    /// Edited: every image, and the one clicked.
    pub images: Vec<LaidImage>,
    pub picked: Option<Vec<usize>>,
}

/// An image as this frame laid it out.
pub struct LaidImage {
    pub path: Vec<usize>,
    pub rect: Rect,
    /// What a drawing as wide as the text takes; `None` where no drawing shows.
    pub whole: Option<f32>,
}

/// What stands where a Note embeds a drawing.
pub enum Embedded {
    Waiting,
    /// The drawing is gone, or has no picture yet: said in words.
    Missing,
    Shown(egui::TextureHandle),
}

/// A drawing's picture by its id; `None` when it was never asked for.
pub type Pictures<'a> = &'a dyn Fn(&str) -> Option<Embedded>;

/// A match the find bar lights: the leaf it is in and its `char` range there.
pub type Found = (Vec<usize>, std::ops::Range<usize>);

pub struct RichView<'a> {
    document: &'a Document,
    scale: f32,
    found: &'a [Found],
    /// The embedded drawings' pictures, and what a missing one says.
    pictures: Option<(Pictures<'a>, &'a str)>,
    /// Edited: the selection painted, links followed with Ctrl alone.
    selection: Option<&'a Selection>,
    on_screen: Option<OnScreen<'a>>,
    slide: Option<Slide>,
}

/// How a slide is drawn: the widest its text reads, and the scale of its title, which a slide
/// drawn smaller to hold keeps.
#[derive(Clone, Copy)]
struct Slide {
    widest: f32,
    title: f32,
}

/// What every block of a frame is drawn with.
struct Frame<'a> {
    size: f32,
    slide: Option<Slide>,
    pictures: Option<(Pictures<'a>, &'a str)>,
    selection: Option<&'a Selection>,
    found: &'a [Found],
    painted: Painted,
    /// A drawing of the block awaits its picture: the room it takes is not known yet.
    waiting: bool,
}

impl<'a> RichView<'a> {
    pub fn new(document: &'a Document) -> Self {
        Self {
            document,
            scale: 1.0,
            found: &[],
            pictures: None,
            selection: None,
            on_screen: None,
            slide: None,
        }
    }

    /// Presented: text no wider than `widest`, a code block no wider than its code, its lines
    /// wrapped, centred in the whole room.
    #[must_use]
    pub fn slide(mut self, widest: f32, title: f32) -> Self {
        self.slide = Some(Slide { widest, title });
        self
    }

    /// The pictures of the drawings the Note embeds; without them, each one's name.
    #[must_use]
    pub fn pictures(mut self, pictures: Pictures<'a>, missing: &'a str) -> Self {
        self.pictures = Some((pictures, missing));
        self
    }

    /// The find bar's matches, lit under the text.
    #[must_use]
    pub fn found(mut self, found: &'a [Found]) -> Self {
        self.found = found;
        self
    }

    #[must_use]
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    #[must_use]
    pub fn editing(mut self, selection: &'a Selection) -> Self {
        self.selection = Some(selection);
        self
    }

    /// Only the blocks on screen are laid out, and those `kept`; the others stand as the room they
    /// took. `changes` counts those made to the document: when it moves, the blocks are read again.
    #[must_use]
    pub fn on_screen(mut self, heights: &'a mut Heights, changes: u64, kept: &'a [usize]) -> Self {
        self.on_screen = Some(OnScreen { heights, changes, kept });
        self
    }

    pub fn show(self, ui: &mut Ui) -> Painted {
        let mut frame = Frame {
            size: BODY * self.scale,
            slide: self.slide,
            pictures: self.pictures,
            selection: self.selection,
            found: self.found,
            painted: Painted::default(),
            waiting: false,
        };
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let whole = &self.document.blocks;
            match self.on_screen {
                Some(on_screen) => blocks_on_screen(ui, whole, on_screen, &mut frame),
                None => blocks(ui, whole, &mut Vec::new(), &mut frame),
            }
        });
        frame.painted
    }
}

fn blocks_on_screen(ui: &mut Ui, blocks: &[Block], on_screen: OnScreen<'_>, frame: &mut Frame<'_>) {
    let OnScreen { heights, changes, kept } = on_screen;
    heights.follow(ui, blocks, changes);
    for (at, block) in blocks.iter().enumerate() {
        if at > 0 {
            ui.add_space(gap_before(block, frame.size));
        }
        let (key, top) = (heights.keys[at], ui.cursor().top());
        if !kept.contains(&at)
            && let Some(height) = heights.known.get(&key)
        {
            let screen = ui.clip_rect().y_range();
            if top > screen.max || top + height < screen.min {
                ui.add_space(*height);
                continue;
            }
        }
        frame.waiting = false;
        // Ids of its own: the automatic ones would follow how many blocks above were drawn.
        ui.push_id(at, |ui| draw_block(ui, block, &mut vec![at], frame));
        if !frame.waiting {
            heights.known.insert(key, ui.cursor().top() - top);
        }
    }
}

fn blocks(ui: &mut Ui, blocks: &[Block], path: &mut Vec<usize>, frame: &mut Frame<'_>) {
    for (at, block) in blocks.iter().enumerate() {
        if at > 0 {
            ui.add_space(gap_before(block, frame.size));
        }
        path.push(at);
        draw_block(ui, block, path, frame);
        path.pop();
    }
}

fn gap_before(block: &Block, size: f32) -> f32 {
    match block {
        Block::Heading { level, .. } if *level <= 3 => 1.1 * heading_size(*level, size),
        _ => GAP * size,
    }
}

fn heading_size(level: u8, size: f32) -> f32 {
    match level {
        1 => size * 22.0 / BODY,
        2 => size * 18.0 / BODY,
        3 => size * 15.0 / BODY,
        _ => size,
    }
}

fn draw_block(ui: &mut Ui, block: &Block, path: &mut Vec<usize>, frame: &mut Frame<'_>) {
    let p = palette(ui.ctx());
    let size = frame.size;
    match block {
        Block::Paragraph(content) => paragraph(ui, content, Style::body(p, size), path, frame),
        Block::Heading { level, content } => {
            let first = matches!(path.as_slice(), [0]);
            let size = match frame.slide {
                Some(slide) if first => BODY * slide.title,
                _ => size,
            };
            let style = Style {
                size: heading_size(*level, size),
                weight: 600.0,
                line_height: 1.3,
                ..Style::body(p, size)
            };
            paragraph(ui, content, style, path, frame);
        }
        Block::List { kind, items } => list(ui, *kind, items, path, frame),
        Block::Quote(inner) => quote(ui, inner, path, frame),
        Block::CodeBlock { language, text } => code_block(ui, language, text, path, frame),
        Block::Table(rows) => table(ui, rows, path, frame),
        Block::Image { alt, src, width } => {
            let laid = image(ui, alt, (src, *width), frame);
            if frame.selection.is_some() {
                if laid.clicked() {
                    frame.painted.picked = Some(path.clone());
                }
                frame.painted.images.push(LaidImage {
                    path: path.clone(),
                    rect: laid.response.rect,
                    whole: laid.whole,
                });
            }
        }
        Block::Rule => {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), size), Sense::hover());
            ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, p.line));
        }
    }
}

/// How a run of a block is written before its marks.
#[derive(Clone, Copy)]
struct Style {
    size: f32,
    weight: f32,
    line_height: f32,
    colour: Color32,
    /// A checked task's text: struck through and dimmed.
    struck: bool,
}

impl Style {
    fn body(p: &Palette, size: f32) -> Self {
        Self { size, weight: 400.0, line_height: LINE_HEIGHT, colour: p.text_0, struck: false }
    }
}

type Links = Vec<(std::ops::Range<usize>, String)>;

/// The block's text as one job, and the link each `char` range points to.
fn job(p: &Palette, content: &[Inline], style: Style, width: f32) -> (LayoutJob, Links) {
    let mut job = LayoutJob::default();
    let mut links = Vec::new();
    let mut chars = 0;
    for inline in content {
        let (text, marks) = match inline {
            Inline::Text { text, marks } => (text.as_str(), marks),
            Inline::HardBreak => ("\n", &Marks::default()),
        };
        job.append(text, 0.0, format(p, marks, style));
        let count = text.chars().count();
        if let Some(href) = &marks.link {
            links.push((chars..chars + count, href.clone()));
        }
        chars += count;
    }
    if content.is_empty() {
        // An empty block keeps a line's height, for the caret to stand in.
        job.append("", 0.0, format(p, &Marks::default(), style));
    }
    job.wrap.max_width = width;
    (job, links)
}

fn format(p: &Palette, marks: &Marks, style: Style) -> TextFormat {
    let (family, size) = if marks.code {
        (FontFamily::Monospace, style.size * 0.88)
    } else {
        (FontFamily::Proportional, style.size)
    };
    let mut colour = style.colour;
    if marks.strike || style.struck {
        colour = p.text_2;
    }
    if marks.link.is_some() {
        colour = p.amber_text;
    }
    let mut format = TextFormat {
        font_id: FontId::new(size, family),
        color: colour,
        italics: marks.italic,
        line_height: Some(style.size * style.line_height),
        background: if marks.code { p.bg_3 } else { Color32::TRANSPARENT },
        ..TextFormat::default()
    };
    let weight = if marks.bold { 650.0 } else { style.weight };
    format.coords.push(*b"wght", weight);
    if marks.strike || style.struck {
        format.strikethrough = Stroke::new(1.0, colour);
    }
    if marks.link.is_some() {
        format.underline = Stroke::new(1.0, colour);
    }
    format
}

fn paragraph(ui: &mut Ui, content: &[Inline], style: Style, path: &[usize], frame: &mut Frame<'_>) {
    let p = palette(ui.ctx());
    let widest = frame.slide.map_or(f32::INFINITY, |slide| slide.widest);
    let (job, links) = job(p, content, style, ui.available_width().min(widest));
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(galley.size(), sense_of(&links, frame));
    if frame.selection.is_none() {
        let plain = richtext::inlines::plain(content);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &plain));
    }
    follow(ui, &response, (&galley, rect.min), &links, frame);
    paint_leaf(ui, path, rect.min, galley, style.colour, frame);
}

/// Read, a leaf that holds a link takes the click; edited, the surface under it does.
fn sense_of(links: &Links, frame: &Frame<'_>) -> Sense {
    if frame.selection.is_none() && !links.is_empty() { Sense::click() } else { Sense::hover() }
}

/// The link under the pointer, followed by a click; edited, by Ctrl and a click.
fn follow(
    ui: &Ui,
    response: &egui::Response,
    (galley, origin): (&Galley, Pos2),
    links: &Links,
    frame: &mut Frame<'_>,
) {
    let within = Rect::from_min_size(origin, galley.size());
    let Some(pointer) = ui.ctx().pointer_hover_pos().filter(|at| within.contains(*at)) else {
        return;
    };
    let local = pointer - origin;
    let cursor = galley.cursor_from_pos(local);
    let before = local.x < galley.pos_from_cursor(cursor).center().x;
    let under = cursor.index.0.saturating_sub(usize::from(before));
    let Some((_, href)) = links.iter().find(|(range, _)| range.contains(&under)) else {
        return;
    };
    let reading = frame.selection.is_none();
    let ctrl = ui.input(|input| input.modifiers.command);
    if reading || ctrl {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let clicked =
        if reading { response.clicked() } else { ctrl && ui.input(|input| input.pointer.primary_clicked()) };
    if clicked && is_web(href) {
        frame.painted.link = Some(href.clone());
    }
}

/// The selection under the text, then the text; the leaf kept for the editor.
fn paint_leaf(
    ui: &Ui,
    path: &[usize],
    origin: Pos2,
    galley: Arc<Galley>,
    colour: Color32,
    frame: &mut Frame<'_>,
) {
    let p = palette(ui.ctx());
    for (_, range) in frame.found.iter().filter(|(at, _)| at.as_slice() == path) {
        for rect in crate::widgets::editor::selection_rects(&galley, range.clone(), false, 4.0) {
            ui.painter().rect_filled(rect.translate(origin.to_vec2()), 2.0, p.bg_3);
        }
    }
    if let Some(selection) = frame.selection {
        let (start, end) = richtext::edit::ordered(selection);
        let path = path.to_vec();
        if start.path <= path && path <= end.path && start != end {
            let from = if path == start.path { start.offset } else { 0 };
            let to = if path == end.path { end.offset } else { galley.text().chars().count() };
            let past_end = path != end.path;
            let fill = p.amber_fill.gamma_multiply(0.3);
            for rect in crate::widgets::editor::selection_rects(&galley, from..to, past_end, 4.0) {
                ui.painter().rect_filled(rect.translate(origin.to_vec2()), 2.0, fill);
            }
        }
    }
    ui.painter().galley(origin, Arc::clone(&galley), colour);
    if frame.selection.is_some() {
        frame.painted.leaves.push(Laid { path: path.to_vec(), origin, galley });
    }
}

/// `http` and `https` alone: a Note's link never opens a file or runs a scheme.
fn is_web(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn list(ui: &mut Ui, kind: ListKind, items: &[Item], path: &mut Vec<usize>, frame: &mut Frame<'_>) {
    let p = palette(ui.ctx());
    let size = frame.size;
    let indent = if kind == ListKind::Task { 14.0 * size / BODY + 8.0 } else { INDENT * size };
    for (at, item) in items.iter().enumerate() {
        if at > 0 {
            ui.add_space(0.2 * size);
        }
        path.push(at);
        ui.horizontal_top(|ui| {
            let line = size * LINE_HEIGHT;
            let (marker, _) = ui.allocate_exact_size(vec2(indent, line), Sense::hover());
            match kind {
                ListKind::Bullet => {
                    let centre = pos2(marker.right() - 0.6 * size, marker.center().y);
                    ui.painter().circle_filled(centre, 2.5 * size / BODY, p.text_1);
                }
                ListKind::Ordered { start } => {
                    let number = format!("{}.", start + u64::try_from(at).unwrap_or(0));
                    ui.painter().text(
                        pos2(marker.right() - 0.35 * size, marker.center().y),
                        Align2::RIGHT_CENTER,
                        number,
                        FontId::proportional(size),
                        p.text_1,
                    );
                }
                ListKind::Task => {
                    let rect = checkbox(ui, marker, item.checked, size);
                    let sense = if frame.selection.is_some() { Sense::click() } else { Sense::hover() };
                    let response = crate::widgets::region(ui, rect.expand(3.0), path.clone(), sense);
                    let checked = item.checked;
                    let name = match item.blocks.first() {
                        Some(Block::Paragraph(content)) if !content.is_empty() => {
                            richtext::inlines::plain(content)
                        }
                        // Named still when empty: by its place in the list.
                        _ => (at + 1).to_string(),
                    };
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::CheckBox, true, checked, &name)
                    });
                    crate::widgets::address(ui, &response, "rich-task");
                    if response.clicked() {
                        frame.painted.ticked = Some((path[..path.len() - 1].to_vec(), at));
                    }
                }
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for (index, block) in item.blocks.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(0.5 * size);
                    }
                    path.push(index);
                    match block {
                        Block::Paragraph(content) if kind == ListKind::Task => {
                            let style = Style { struck: item.checked, ..Style::body(p, size) };
                            paragraph(ui, content, style, path, frame);
                        }
                        _ => draw_block(ui, block, path, frame),
                    }
                    path.pop();
                }
            });
        });
        path.pop();
    }
}

/// A task's box: amber when done, as the reference's checkbox.
fn checkbox(ui: &Ui, marker: Rect, checked: bool, size: f32) -> Rect {
    let p = palette(ui.ctx());
    let edge = 14.0 * size / BODY;
    let rect = Rect::from_min_size(pos2(marker.left(), marker.center().y - edge / 2.0), Vec2::splat(edge));
    let corner = CornerRadius::same(radius::TAG);
    if checked {
        ui.painter().rect_filled(rect, corner, p.amber_fill);
        let tick = [
            pos2(rect.left() + edge * 0.25, rect.center().y),
            pos2(rect.left() + edge * 0.43, rect.bottom() - edge * 0.28),
            pos2(rect.right() - edge * 0.22, rect.top() + edge * 0.3),
        ];
        ui.painter().line(tick.to_vec(), Stroke::new(1.6, p.amber_ink));
    } else {
        ui.painter()
            .rect_stroke(rect, corner, Stroke::new(1.0, p.line), StrokeKind::Inside);
    }
    rect
}

fn quote(ui: &mut Ui, inner: &[Block], path: &mut Vec<usize>, frame: &mut Frame<'_>) {
    let p = palette(ui.ctx());
    let size = frame.size;
    let top = ui.cursor().top();
    ui.horizontal_top(|ui| {
        ui.add_space(14.0 + 3.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.add_space(gap::LINE);
            for (at, block) in inner.iter().enumerate() {
                if at > 0 {
                    ui.add_space(GAP * size);
                }
                path.push(at);
                match block {
                    Block::Paragraph(content) => {
                        let style = Style { colour: p.text_1, ..Style::body(p, size) };
                        paragraph(ui, content, style, path, frame);
                    }
                    _ => draw_block(ui, block, path, frame),
                }
                path.pop();
            }
            ui.add_space(gap::LINE);
        });
    });
    let bottom = ui.cursor().top();
    let left = ui.max_rect().left();
    let bar = Rect::from_min_max(pos2(left, top), pos2(left + 3.0, bottom));
    ui.painter().rect_filled(bar, CornerRadius::ZERO, p.amber_dim);
}

fn code_block(ui: &mut Ui, language: &str, text: &str, path: &[usize], frame: &mut Frame<'_>) {
    let p = palette(ui.ctx());
    let font = FontId::monospace(CODE_SIZE * frame.size / BODY);
    let syntax = syntax_of(language);
    let lines = syntax.map(|syntax| crate::services::highlight::short(ui.ctx(), syntax, text));
    let mut job = LayoutJob::default();
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            job.append("\n", 0.0, TextFormat::simple(font.clone(), p.text_0));
        }
        let tokens = lines.as_ref().and_then(|lines| lines.get(at));
        append_coloured(&mut job, p, line, tokens, &font);
    }
    let padding = vec2(14.0, 12.0);
    let column = ui.available_width();
    job.wrap.max_width = if frame.slide.is_some() { column - 2.0 * padding.x } else { f32::INFINITY };
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let width = if frame.slide.is_some() {
        (galley.size().x + 2.0 * padding.x + fence_room(ui, language)).min(column)
    } else {
        column
    };
    let size = vec2(width, galley.size().y + 2.0 * padding.y);
    let (rect, response) = ui
        .horizontal(|ui| {
            ui.add_space((column - width) / 2.0);
            ui.allocate_exact_size(size, Sense::hover())
        })
        .inner;
    if frame.selection.is_none() {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Code, true, text));
    }
    ui.painter().rect(
        rect,
        CornerRadius::same(radius::MENU),
        p.bg_1,
        Stroke::new(1.0, p.line_soft),
        StrokeKind::Inside,
    );
    if !language.is_empty() {
        ui.painter().text(
            pos2(rect.right() - 10.0, rect.top() + 6.0),
            Align2::RIGHT_TOP,
            language,
            FontId::monospace(font::CAPTION),
            p.text_2,
        );
    }
    let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    // ⚠️ Within the scroll area's clip, never instead of it: a block scrolled under the top of
    // the body was painted over the editor's header.
    clipped.set_clip_rect(rect.shrink2(vec2(0.0, padding.y - 2.0)).intersect(ui.clip_rect()));
    paint_leaf(&clipped, path, rect.min + padding, galley, p.text_0, frame);
}

/// What the fence's word takes in the corner of a block no wider than its code.
fn fence_room(ui: &Ui, language: &str) -> f32 {
    if language.is_empty() {
        return 0.0;
    }
    let font = FontId::monospace(font::CAPTION);
    let word = ui.painter().layout_no_wrap(language.to_owned(), font, Color32::PLACEHOLDER);
    word.size().x + 10.0
}

/// A fence's word: a language's tag as the editor writes it, or a shell's usual name.
pub(crate) fn syntax_of(fence: &str) -> Option<&'static str> {
    use engine::notes::language::Language;
    let lower = fence.to_ascii_lowercase();
    let language = match lower.as_str() {
        "bash" | "shell" | "zsh" => Some(Language::Sh),
        tag => tag.parse::<Language>().ok(),
    };
    language.and_then(crate::notes::language::syntax)
}

/// `line` in the colours of its `tokens`, whose ranges count characters.
pub(crate) fn append_coloured(
    job: &mut LayoutJob,
    p: &Palette,
    line: &str,
    tokens: Option<&text::highlight::Line>,
    font: &FontId,
) {
    let plain = |colour| TextFormat::simple(font.clone(), colour);
    // The ranges come in order: the line is walked once, however long.
    let (mut at, mut rest) = (0, line);
    let mut up_to = |char: usize| {
        let mut starts = rest.char_indices().map(|(byte, _)| byte);
        let (taken, left) = rest.split_at(starts.nth(char.saturating_sub(at)).unwrap_or(rest.len()));
        (at, rest) = (char.max(at), left);
        taken
    };
    for (range, token) in tokens.into_iter().flatten() {
        let (colour, italics) = crate::services::highlight::colour(p, *token);
        job.append(up_to(range.start), 0.0, plain(p.text_0));
        job.append(up_to(range.end), 0.0, TextFormat { italics, ..plain(colour) });
    }
    job.append(up_to(usize::MAX), 0.0, plain(p.text_0));
}

fn table(ui: &mut Ui, rows: &[Vec<richtext::Cell>], path: &[usize], frame: &mut Frame<'_>) {
    let p = palette(ui.ctx());
    let size = frame.size;
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return;
    }
    let width = ui.available_width();
    let column = width / f32::from(u16::try_from(columns).unwrap_or(u16::MAX));
    let padding = vec2(10.0, 6.0);
    for (at, row) in rows.iter().enumerate() {
        let header = at == 0;
        let style = Style { weight: if header { 600.0 } else { 400.0 }, ..Style::body(p, size) };
        let cells: Vec<_> = (0..columns)
            .map(|index| {
                let content = row.get(index).map_or(&[][..], Vec::as_slice);
                let (job, links) = job(p, content, style, column - 2.0 * padding.x);
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                (content, galley, links)
            })
            .collect();
        let height = cells
            .iter()
            .map(|(_, galley, _)| galley.size().y)
            .fold(size * LINE_HEIGHT, f32::max)
            + 2.0 * padding.y;
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        for (index, (content, galley, links)) in cells.into_iter().enumerate() {
            let left = rect.left() + column * f32::from(u16::try_from(index).unwrap_or(0));
            let cell = Rect::from_min_size(pos2(left, rect.top()), vec2(column, height));
            if header {
                ui.painter().rect_filled(cell, CornerRadius::ZERO, p.bg_2);
            }
            ui.painter()
                .rect_stroke(cell, CornerRadius::ZERO, Stroke::new(1.0, p.line), StrokeKind::Middle);
            let cell_path = [path, &[at, index]].concat();
            let sense = sense_of(&links, frame);
            let response = crate::widgets::region(ui, cell, &cell_path, sense);
            if frame.selection.is_none() {
                let plain = richtext::inlines::plain(content);
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Cell, true, &plain));
            }
            let origin = cell.min + padding;
            follow(ui, &response, (&galley, origin), &links, frame);
            paint_leaf(ui, &cell_path, origin, galley, p.text_0, frame);
        }
    }
}

/// What an image took, and `LaidImage::whole`.
struct Drawn {
    response: egui::Response,
    whole: Option<f32>,
}

impl Drawn {
    fn clicked(&self) -> bool {
        self.response.clicked()
    }
}

/// An image's room: edited, a click picks it.
fn image_room(ui: &mut Ui, size: Vec2, words: &str, frame: &Frame<'_>) -> egui::Response {
    let sense = if frame.selection.is_some() { Sense::CLICK } else { Sense::hover() };
    let (_, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, words));
    crate::widgets::address(ui, &response, "rich-embed");
    crate::widgets::pointer(ui, &response);
    response
}

/// The drawing at its own size, never wider than the text, or at the width it was given: a part
/// of the text's, and of it as drawn smaller for its slide to hold.
fn picture_of(
    ui: &mut Ui,
    texture: &egui::TextureHandle,
    (alt, width): (&str, Option<u8>),
    frame: &Frame<'_>,
) -> Drawn {
    let natural = texture.size_vec2();
    let whole = match frame.slide {
        Some(slide) => ui.available_width().min(slide.widest) * frame.size / (BODY * slide.title),
        None => ui.available_width(),
    };
    let shown = match width {
        Some(percent) => whole * f32::from(percent) / 100.0,
        None => natural.x.min(ui.available_width()),
    };
    let response = image_room(ui, natural * (shown / natural.x), alt, frame);
    ui.painter().image(
        texture.id(),
        response.rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    Drawn { response, whole: Some(whole) }
}

/// Where a picture is coming, or says it will not.
fn placeholder(ui: &mut Ui, words: &str, frame: &Frame<'_>) -> Drawn {
    let p = palette(ui.ctx());
    let size = vec2(ui.available_width(), 3.0 * frame.size);
    let response = image_room(ui, size, words, frame);
    let rect = response.rect;
    ui.painter().rect(
        rect,
        CornerRadius::same(radius::MENU),
        p.bg_1,
        Stroke::new(1.0, p.line_soft),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        words,
        FontId::proportional(font::LABEL),
        p.text_2,
    );
    Drawn { response, whole: None }
}

/// A drawing embedded by `<slug>:drawing/<id>`, its picture read by id where it is shown; any
/// other image as it was written: a Note never fetches an address.
fn image(ui: &mut Ui, alt: &str, (src, width): (&str, Option<u8>), frame: &mut Frame<'_>) -> Drawn {
    let id = drawing_id(src);
    let embedded = id
        .zip(frame.pictures)
        .map(|(id, (pictures, missing))| (id, pictures(id), missing));
    if let Some((id, picture, missing)) = embedded {
        match picture {
            Some(Embedded::Shown(texture)) => {
                return picture_of(ui, &texture, (alt, width), frame);
            }
            Some(Embedded::Missing) => return placeholder(ui, missing, frame),
            Some(Embedded::Waiting) => {}
            None => frame.painted.wanted.push(id.to_owned()),
        }
        frame.waiting = true;
        return placeholder(ui, "", frame);
    }
    let written = format!("![{alt}]({src})");
    let words = if id.is_some() { alt } else { written.as_str() };
    placeholder(ui, words, frame)
}

#[cfg(test)]
mod tests;
