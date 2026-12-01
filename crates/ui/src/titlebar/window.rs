//! The window's own frame, where the system draws none — everywhere but macOS, whose three
//! buttons stay at the bar's left end: minimise, maximise or restore and close at the bar's
//! right end, and a band along the edges that resizes. Moving and resizing are handed to the
//! system (`StartDrag`, `BeginResize`), which then snaps and tiles the window as any other.
//! Drawn above every modal, as the system's frame was: a dialog open does not hold the window.

use egui::{
    Context, CornerRadius, Id, Order, Rect, ResizeDirection, Response, Role, Sense, Ui, Vec2,
    ViewportCommand, WidgetInfo, pos2, vec2,
};
use i18n::{Language, keys};

use crate::action::{Action, Actions, AppAction};
use crate::theme::icons::{self, Icon};
use crate::theme::palette;
use crate::theme::tokens::TITLEBAR_HEIGHT;
use crate::widgets::{self, hovered, towards};

/// The system draws the frame: its three buttons at the bar's left end, its edges.
pub(crate) const SYSTEM_FRAME: bool = cfg!(target_os = "macos");
/// What the system's three buttons take at the bar's left end, where it draws them.
pub(crate) const SYSTEM_BUTTONS: f32 = 78.0;
/// A control: a flat cell the bar's height, above its hairline.
const CONTROL: Vec2 = vec2(46.0, TITLEBAR_HEIGHT - 1.0);
/// The band along an edge that resizes, and the square of a corner.
const EDGE: f32 = 4.0;
const CORNER: f32 = 8.0;

/// What the window is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Minimize,
    /// Maximised, or restored: what it becomes.
    Maximize(bool),
    /// As the system's button: `close_asked` decides — the tray, the requests left unsaved.
    Close,
    /// A press that moves, on the bar's empty space.
    Move,
    Resize(ResizeDirection),
}

impl Ask {
    pub(crate) fn command(self) -> ViewportCommand {
        match self {
            Self::Minimize => ViewportCommand::Minimized(true),
            Self::Maximize(maximized) => ViewportCommand::Maximized(maximized),
            Self::Close => ViewportCommand::Close,
            Self::Move => ViewportCommand::StartDrag,
            Self::Resize(direction) => ViewportCommand::BeginResize(direction),
        }
    }
}

fn push(actions: &mut Actions, asked: Ask) {
    actions.push(Action::App(AppAction::Window(asked)));
}

/// The room the controls take at the bar's right end.
pub(crate) fn controls_width() -> f32 {
    if SYSTEM_FRAME { 0.0 } else { 3.0 * CONTROL.x }
}

pub(crate) fn maximized(ctx: &Context) -> bool {
    ctx.input(|input| input.viewport().maximized == Some(true))
}

/// Dimmed while another window has the focus, as the system's title bar is.
pub(crate) fn dimmed(ctx: &Context) -> bool {
    ctx.input(|input| input.viewport().focused == Some(false))
}

/// The bar's empty space, under what is drawn on it: a press that moves moves the window, a
/// double click maximises or restores it. Allocated first, the menus and toggles keep their clicks.
pub(crate) fn empty_space(ui: &mut Ui, bar: Rect) -> Response {
    widgets::region(ui, bar, "titlebar-empty", Sense::click_and_drag())
}

pub(crate) fn follow_the_empty_space(ctx: &Context, empty: &Response, actions: &mut Actions) {
    if empty.double_clicked() {
        push(actions, Ask::Maximize(!maximized(ctx)));
    } else if empty.drag_started() {
        push(actions, Ask::Move);
    }
}

/// The controls and the edges, over everything else.
pub(crate) fn show(ctx: &Context, language: Language, actions: &mut Actions) {
    if SYSTEM_FRAME {
        return;
    }
    controls(ctx, language, actions);
    let fills = ctx.input(|input| {
        let viewport = input.viewport();
        viewport.maximized == Some(true) || viewport.fullscreen == Some(true)
    });
    if !fills {
        edges(ctx, actions);
    }
}

fn controls(ctx: &Context, language: Language, actions: &mut Actions) {
    let tr = |key| i18n::translate(language, key, &[]);
    let maximized = maximized(ctx);
    let (resize, words) = if maximized {
        (Icon::WindowRestore, tr(keys::window::RESTORE))
    } else {
        (Icon::WindowMaximize, tr(keys::window::MAXIMIZE))
    };
    let screen = ctx.content_rect();
    egui::Area::new(Id::unique("window-controls"))
        .order(Order::Tooltip)
        .fixed_pos(pos2(screen.right() - controls_width(), screen.top()))
        .constrain(false)
        .show(ctx, |ui| {
            if dimmed(ctx) {
                ui.multiply_opacity(0.5);
            }
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.horizontal(|ui| {
                let minimize = tr(keys::window::MINIMIZE);
                if control(ui, (Icon::Minus, &minimize), "window-minimize", false).clicked() {
                    push(actions, Ask::Minimize);
                }
                if control(ui, (resize, &words), "window-maximize", false).clicked() {
                    push(actions, Ask::Maximize(!maximized));
                }
                let close = tr(keys::window::CLOSE);
                if control(ui, (Icon::X, &close), "window-close", true).clicked() {
                    push(actions, Ask::Close);
                }
            });
        });
}

/// Flat, `bg-2` under the pointer; the close red, as every system draws it.
fn control(ui: &mut Ui, (icon, label): (Icon, &str), author_id: &str, closes: bool) -> Response {
    let p = palette(ui.ctx());
    let response = widgets::interact(
        ui,
        CONTROL,
        Sense::click(),
        author_id,
        || WidgetInfo::labeled(Role::Button, true, label),
        CornerRadius::ZERO,
    );
    let hover = hovered(ui, &response);
    let (fill, ink) = if closes {
        (p.red_fill, towards(p.text_1, p.red_ink, hover))
    } else {
        (p.bg_2, towards(p.text_1, p.text_0, hover))
    };
    if hover > 0.0 {
        ui.painter().rect_filled(
            response.rect,
            CornerRadius::ZERO,
            fill.gamma_multiply(hover),
        );
    }
    let glyph = Rect::from_center_size(response.rect.center(), Vec2::splat(14.0));
    icons::paint(ui, glyph, icon, ink);
    widgets::tooltip(response, label)
}

/// Each edge and corner of the window, and which way it resizes.
fn zones(screen: Rect) -> [(ResizeDirection, Rect); 8] {
    let (left, right, top, bottom) = (screen.left(), screen.right(), screen.top(), screen.bottom());
    let along = |x: [f32; 2], y: [f32; 2]| Rect::from_min_max(pos2(x[0], y[0]), pos2(x[1], y[1]));
    let (inner_x, inner_y) = (
        [left + CORNER, right - CORNER],
        [top + CORNER, bottom - CORNER],
    );
    [
        (ResizeDirection::North, along(inner_x, [top, top + EDGE])),
        (
            ResizeDirection::South,
            along(inner_x, [bottom - EDGE, bottom]),
        ),
        (ResizeDirection::West, along([left, left + EDGE], inner_y)),
        (ResizeDirection::East, along([right - EDGE, right], inner_y)),
        (
            ResizeDirection::NorthWest,
            along([left, left + CORNER], [top, top + CORNER]),
        ),
        (
            ResizeDirection::NorthEast,
            along([right - CORNER, right], [top, top + CORNER]),
        ),
        (
            ResizeDirection::SouthWest,
            along([left, left + CORNER], [bottom - CORNER, bottom]),
        ),
        (
            ResizeDirection::SouthEast,
            along([right - CORNER, right], [bottom - CORNER, bottom]),
        ),
    ]
}

fn cursor(direction: ResizeDirection) -> egui::CursorIcon {
    match direction {
        ResizeDirection::North => egui::CursorIcon::ResizeNorth,
        ResizeDirection::South => egui::CursorIcon::ResizeSouth,
        ResizeDirection::West => egui::CursorIcon::ResizeWest,
        ResizeDirection::East => egui::CursorIcon::ResizeEast,
        ResizeDirection::NorthWest => egui::CursorIcon::ResizeNorthWest,
        ResizeDirection::NorthEast => egui::CursorIcon::ResizeNorthEast,
        ResizeDirection::SouthWest => egui::CursorIcon::ResizeSouthWest,
        ResizeDirection::SouthEast => egui::CursorIcon::ResizeSouthEast,
    }
}

/// An area each: one covering the window would take the pointer from everything under it.
/// The system resizes from the press on, as it does from its own border.
fn edges(ctx: &Context, actions: &mut Actions) {
    for (at, (direction, rect)) in zones(ctx.content_rect()).into_iter().enumerate() {
        egui::Area::new(Id::unique("window-edge").with(at))
            .order(Order::Tooltip)
            .fixed_pos(rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(rect.size(), Sense::drag());
                if response.hovered() || response.is_pointer_button_down_on() {
                    ctx.set_cursor_icon(cursor(direction));
                }
                if response.hovered() && ctx.input(|input| input.pointer.primary_pressed()) {
                    push(actions, Ask::Resize(direction));
                }
            });
    }
}
