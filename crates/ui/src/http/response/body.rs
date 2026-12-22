//! A response's body: laid out and coloured, as it came, as a graph or a tree, or an image. A
//! body up to a megabyte is drawn by lines — the lines in view alone, coloured window by window
//! on the parser's thread — so a long answer costs what a screenful does.

use crate::theme::tokens::{font, gap};
use std::ops::Range;
use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{FontFamily, FontId, Ui, Vec2};
use engine::http::send::SentResponse;
use engine::json::read::StructureFormat;
use engine::notes::language::Language;
use i18n::keys;

use super::super::Action;
use crate::action::{Action as Asked, Actions};
use crate::services::highlight::Colouring;
use crate::state::AppState;
use crate::theme::palette;
use crate::widgets::editor::LONGEST;
use crate::widgets::json_explorer::{Explorer, ExplorerView, Mode};
use crate::widgets::{self, Segmented};

const LINE: f32 = 18.0;
const SIZE: f32 = 12.5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Pretty,
    Raw,
    Graph,
    Tree,
}

/// One answer's text as lines, its colours, and how it is shown.
pub(super) struct BodyView {
    /// The send and the view the lines were cut for.
    cut_for: Option<(String, bool)>,
    shown: TextLines,
    view: View,
    explorer: Explorer,
    pub(super) extracting: Option<crate::http::extract::Extracting>,
}

impl Default for BodyView {
    fn default() -> Self {
        Self {
            cut_for: None,
            shown: TextLines::default(),
            view: View::Pretty,
            explorer: Explorer::default(),
            extracting: None,
        }
    }
}

impl BodyView {
    /// The text a view shows, cut into lines once per send and view.
    fn follow(&mut self, ui: &Ui, (id, response): (&str, &SentResponse)) {
        let pretty = self.view == View::Pretty;
        if self.cut_for.as_ref().is_some_and(|(cut, was)| cut == id && *was == pretty) {
            return;
        }
        self.cut_for = Some((id.to_owned(), pretty));
        let shown =
            if pretty { response.pretty.as_deref().unwrap_or(&response.body) } else { &response.body };
        let syntax = pretty.then(|| crate::notes::language::syntax(response.language)).flatten();
        self.shown = TextLines::new(ui, shown, syntax);
    }
}

/// A text read by lines: cut once, drawn by rows, coloured window by window.
pub(crate) struct TextLines {
    text: Arc<str>,
    rows: Vec<Row>,
    rope: text::Rope,
    colouring: Option<Colouring>,
}

/// A line, or a part of one too long to be laid out at once: a minified answer is one line.
struct Row {
    line: usize,
    /// Its `char`s within the line.
    columns: Range<usize>,
    /// Its bytes in the text.
    bytes: Range<usize>,
}

impl Default for TextLines {
    fn default() -> Self {
        Self { text: Arc::from(""), rows: Vec::new(), rope: text::Rope::new(), colouring: None }
    }
}

impl TextLines {
    pub(crate) fn new(ui: &Ui, text: &str, syntax: Option<&str>) -> Self {
        Self {
            text: Arc::from(text),
            rows: rows_of(text),
            rope: text::Rope::from_str(text),
            colouring: syntax.and_then(|syntax| Colouring::new(ui.ctx(), syntax)),
        }
    }
}

/// Each line's byte range, its ending left out.
fn lines_of(text: &str) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (at, _) in text.match_indices('\n') {
        let end = if text[..at].ends_with('\r') { at - 1 } else { at };
        lines.push(start..end);
        start = at + 1;
    }
    lines.push(start..text.len());
    lines
}

fn rows_of(text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for (line, bytes) in lines_of(text).into_iter().enumerate() {
        let (mut start, mut column) = (bytes.start, 0);
        loop {
            let rest = &text[start..bytes.end];
            let length = rest.char_indices().nth(LONGEST).map_or(rest.len(), |(byte, _)| byte);
            let columns = column..column + rest[..length].chars().count();
            column = columns.end;
            rows.push(Row { line, columns, bytes: start..start + length });
            start += length;
            if start == bytes.end {
                break;
            }
        }
    }
    rows
}

pub(super) fn show(
    ui: &mut Ui,
    state: &AppState,
    (id, response): (&str, &SentResponse),
    view: &mut BodyView,
    actions: &mut Actions,
) {
    let language = state.language;
    if response.binary {
        image(ui, state, (id, response), actions);
        return;
    }
    if response.body.is_empty() {
        let words = i18n::translate(language, keys::http::response::EMPTY, &[]);
        let room = ui.available_rect_before_wrap();
        widgets::empty_state(ui, room, (&words, "http-response-empty"), &[]);
        return;
    }
    let json = response.language == Language::Json;
    if !json && matches!(view.view, View::Graph | View::Tree) {
        view.view = View::Pretty;
    }
    views(ui, view, (json, response), language);
    view.follow(ui, (id, response));
    match view.view {
        View::Pretty | View::Raw => {
            let pretty = view.view == View::Pretty;
            let author_id = if pretty { "http-response-pretty" } else { "http-response-body" };
            view.shown.show(ui, author_id, pretty);
        }
        View::Graph | View::Tree => explore(ui, state, (id, response), view, actions),
    }
}

fn views(
    ui: &mut Ui,
    view: &mut BodyView,
    (json, response): (bool, &SentResponse),
    language: i18n::Language,
) {
    let p = palette(ui.ctx());
    let tr = |key| i18n::translate(language, key, &[]);
    let mut offered = vec![
        (View::Pretty, tr(keys::http::response::views::PRETTY)),
        (View::Raw, tr(keys::http::response::views::RAW)),
    ];
    if json {
        offered.push((View::Graph, tr(keys::http::response::views::GRAPH)));
        offered.push((View::Tree, tr(keys::http::response::views::TREE)));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap::INSET;
        let options: Vec<(View, &str)> = offered.iter().map(|(view, name)| (*view, name.as_str())).collect();
        Segmented::new(&options, "http-response-view")
            .keyed(widgets::variant)
            .show(ui, &mut view.view);
        if response.cut {
            let key = if response.incomplete {
                keys::http::response::INCOMPLETE
            } else {
                keys::http::response::CUT
            };
            let words = egui::RichText::new(tr(key)).size(font::CONTROL).color(p.text_2);
            let said = ui.add(egui::Label::new(words));
            widgets::address(ui, &said, "http-response-cut");
        }
    });
}

/// A text's accessible name stops here: it is for a screen reader's first words and a test.
const LABEL_UP_TO: usize = 2_000;

/// The lines in view alone, a gutter of numbers, the colours as they arrive.
impl TextLines {
    pub(crate) fn show(&mut self, ui: &mut Ui, author_id: &str, coloured: bool) {
        let p = palette(ui.ctx());
        let lines = self.rows.last().map_or(0, |row| row.line + 1);
        let digits = lines.max(1).ilog10() + 1;
        let gutter =
            widgets::text(ui, &"8".repeat(digits as usize), SIZE, 400.0, FontFamily::Monospace, p.line_no)
                .size()
                .x
                + 16.0;
        // The rows are counted with the spacing around the list, and drawn with the one inside it.
        let spacing = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
        let shown = egui::ScrollArea::both()
            .id_salt(("http-response-lines", author_id))
            .auto_shrink([false, false])
            .show_rows(ui, LINE, self.rows.len(), |ui, range| {
                let rows = &self.rows[range];
                if coloured
                    && let Some(colouring) = self.colouring.as_mut()
                    && let (Some(first), Some(last)) = (rows.first(), rows.last())
                {
                    colouring.window(&self.rope, first.line..last.line + 1);
                }
                ui.spacing_mut().interact_size.y = LINE;
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // The number is the line's: said once, on its first row.
                        let number = match row.columns.start {
                            0 => (row.line + 1).to_string(),
                            _ => String::new(),
                        };
                        let number =
                            widgets::text(ui, &number, SIZE, 400.0, FontFamily::Monospace, p.line_no);
                        let (cell, _) = ui.allocate_exact_size(Vec2::new(gutter, LINE), egui::Sense::hover());
                        ui.painter().galley(
                            egui::pos2(cell.right() - 10.0 - number.size().x, cell.top() + 1.0),
                            number,
                            p.line_no,
                        );
                        let colouring = self.colouring.as_ref();
                        let tokens =
                            colouring.map(|known| known.within(row.line, row.columns.clone()).collect());
                        let mut job = LayoutJob::default();
                        let (text, font) = (&self.text[row.bytes.clone()], FontId::monospace(SIZE));
                        widgets::append_coloured(&mut job, p, text, tokens.as_ref(), &font);
                        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(galley.size().x, LINE), egui::Sense::hover());
                        ui.painter().galley(egui::pos2(rect.left(), rect.top() + 1.0), galley, p.text_0);
                    });
                }
            });
        ui.spacing_mut().item_spacing.y = spacing;
        let region = widgets::region(ui, shown.inner_rect, author_id, egui::Sense::hover());
        let label = self.text.chars().take(LABEL_UP_TO).collect::<String>();
        region.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Document, true, &label));
        widgets::address(ui, &region, author_id);
    }
}

/// The graph or the tree of a JSON answer, explored by the core once asked.
fn explore(
    ui: &mut Ui,
    state: &AppState,
    (id, response): (&str, &SentResponse),
    view: &mut BodyView,
    actions: &mut Actions,
) {
    let query = view.explorer.query(response.body.clone(), StructureFormat::Json);
    actions.push(Asked::Http(Action::Explore { send_id: id.to_owned(), query }));
    let Some((explored, text)) = state.http.explored(id) else {
        return;
    };
    let mode = if view.view == View::Tree { Mode::Tree } else { Mode::Graph };
    // Its own room: the explorer fills the rectangle it is given.
    let room = ui.available_rect_before_wrap();
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(room));
    let output = ExplorerView::new(&mut view.explorer, explored, text)
        .mode(mode)
        .format(StructureFormat::Json)
        .language(state.language)
        .with_code(false)
        .extractable(true)
        .show(&mut inside);
    if output.tree_proposed {
        view.view = View::Tree;
    }
    if let Some(path) = output.extract {
        view.extracting = Some(crate::http::extract::Extracting::of(&path));
    }
}

/// An image answer, shown when Rust kept its bytes; any other binary said by its type.
fn image(ui: &mut Ui, state: &AppState, (id, response): (&str, &SentResponse), actions: &mut Actions) {
    let p = palette(ui.ctx());
    let kind = super::content_type(response).unwrap_or("?");
    if kind.to_ascii_lowercase().starts_with("image/") {
        actions.push(Asked::Http(Action::ResponseImage(id.to_owned())));
        if let Some(texture) = state.http.response_image(id) {
            let size = texture.size_vec2();
            let room = ui.available_size();
            let scale = (room.x / size.x).min(room.y / size.y).min(1.0);
            let shown = ui.add(egui::Image::new(texture).fit_to_exact_size(size * scale));
            let alt =
                i18n::translate(state.language, keys::http::response::IMAGE_ALT, &[("type", kind.into())]);
            shown.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &alt));
            widgets::address(ui, &shown, "http-response-image");
            return;
        }
    }
    let words = i18n::translate(state.language, keys::http::response::BINARY, &[("type", kind.into())]);
    let said = ui.add(egui::Label::new(egui::RichText::new(words).size(font::BODY).color(p.text_2)));
    widgets::address(ui, &said, "http-response-binary");
}

#[cfg(test)]
mod row_tests {
    use super::TextLines;
    use crate::testing;
    use crate::theme::tokens::gap;

    /// A minified answer is one line of a megabyte: laid out whole, it held each frame.
    #[test]
    fn a_very_long_line_goes_on_under_itself_with_one_number() {
        let text = format!("{}\nshort", "é123456789".repeat(1_000));
        let rows = super::rows_of(&text);

        let cut: Vec<_> = rows.iter().map(|row| (row.line, row.columns.clone())).collect();
        let whole = (0..5).map(|nth| (0, nth * 2_000..(nth + 1) * 2_000));
        assert_eq!(cut, whole.chain([(1, 0..5)]).collect::<Vec<_>>());
        let joined: String = rows[..5].iter().map(|row| &text[row.bytes.clone()]).collect();
        assert_eq!(joined, text.lines().next().unwrap());
        assert_eq!(super::rows_of("").len(), 1);

        let harness = testing::harness().with_size(egui::vec2(600.0, 400.0)).build_ui(move |ui| {
            TextLines::new(ui, &text, None).show(ui, "lines", false);
        });
        let numbers = testing::painted(&harness).into_iter().filter(|said| said.len() < 3);
        assert_eq!(numbers.filter(|said| !said.is_empty()).collect::<Vec<_>>(), ["1", "2"]);
    }

    /// Drawn closer than they are counted, the rows in view left the end of the pane empty.
    #[test]
    fn the_rows_in_view_fill_the_pane() {
        let rows: Vec<String> = (0..300).map(|n| format!("row {n}")).collect();
        let text = rows.join("\n");
        let harness = testing::harness().with_size(egui::vec2(600.0, 400.0)).build_ui(move |ui| {
            ui.spacing_mut().item_spacing.y = gap::INSET;
            TextLines::new(ui, &text, None).show(ui, "lines", false);
        });
        let mut tops: Vec<f32> = harness
            .output()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("row") => Some(text.pos.y),
                _ => None,
            })
            .collect();
        tops.sort_by(f32::total_cmp);

        let gaps: Vec<f32> = tops.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(gaps.iter().all(|gap| (gap - super::LINE).abs() < 0.01), "{gaps:?}");
        assert!(tops[tops.len() - 1] + super::LINE >= 390.0, "{tops:?}");
    }
}
