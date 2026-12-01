//! Whether the window is in sight, as the application last asked of the system: `window-shown` or
//! `window-hidden` in the AccessKit tree of the `e2e` flavour, and `window-put-away`, how many times
//! it went out of sight. Read from the commands, not from the system: a hidden or minimised window
//! is the same answer on every one, and Xvfb has no window manager to ask. ⚠️ A minimised window
//! paints nothing on macOS, where closing minimises: a scenario reads the count once it is back.

use egui::{Context, FullOutput, Sense, Ui, Vec2, ViewportCommand, ViewportId, WidgetInfo};

pub(crate) fn attach(ctx: &Context) {
    ctx.add_plugin(Sight::default());
}

#[derive(Default)]
struct Sight {
    hidden: bool,
    put_away: u32,
}

impl egui::Plugin for Sight {
    fn debug_name(&self) -> &'static str {
        "sight"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let said = if self.hidden {
            "window-hidden"
        } else {
            "window-shown"
        };
        mark(ui, said, said);
        mark(ui, "window-put-away", &self.put_away.to_string());
    }

    fn output_hook(&mut self, _ctx: &Context, output: &mut FullOutput) {
        let Some(root) = output.viewport_output.get(&ViewportId::ROOT) else {
            return;
        };
        for command in &root.commands {
            match command {
                ViewportCommand::Visible(false) | ViewportCommand::Minimized(true) => {
                    self.put_away += u32::from(!self.hidden);
                    self.hidden = true;
                }
                ViewportCommand::Visible(true) | ViewportCommand::Minimized(false) => {
                    self.hidden = false;
                }
                _ => {}
            }
        }
    }
}

/// A node of the tree no one sees: its author id, and what it says.
fn mark(ui: &mut Ui, author_id: &str, said: &str) {
    let marker = ui.allocate_response(Vec2::ZERO, Sense::hover());
    marker.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, said));
    ui.ctx().accesskit_node_builder(marker.id, |node| {
        node.set_author_id(author_id.to_owned());
    });
}
