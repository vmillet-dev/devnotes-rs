//! Whether the window is in sight, as the application last asked of the system: `window-shown` or
//! `window-hidden` in the AccessKit tree of the `e2e` flavour, the one thing a scenario reads. Read
//! from the commands, not from the system: a hidden or minimised window is the same answer on
//! every one, and Xvfb has no window manager to ask.

use egui::{Context, FullOutput, Sense, Ui, Vec2, ViewportCommand, ViewportId, WidgetInfo};

pub(crate) fn attach(ctx: &Context) {
    ctx.add_plugin(Sight::default());
}

#[derive(Default)]
struct Sight {
    hidden: bool,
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
        let marker = ui.allocate_response(Vec2::ZERO, Sense::hover());
        marker.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, said));
        ui.ctx()
            .accesskit_node_builder(marker.id, |node| node.set_author_id(said.to_owned()));
    }

    fn output_hook(&mut self, _ctx: &Context, output: &mut FullOutput) {
        let Some(root) = output.viewport_output.get(&ViewportId::ROOT) else {
            return;
        };
        for command in &root.commands {
            match command {
                ViewportCommand::Visible(false) | ViewportCommand::Minimized(true) => {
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
