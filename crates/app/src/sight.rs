//! Whether the window is in sight, as the application last asked of the system: `window-shown` or
//! `window-hidden` in the AccessKit tree of the `e2e` flavour, and `window-put-away`, how many times
//! it went out of sight. Read from the commands, not from the system: a hidden or minimised window
//! is the same answer on every one, and Xvfb has no window manager to ask. ⚠️ A minimised window
//! paints nothing on macOS, where closing minimises: a scenario reads the count once it is back.

use egui::{Context, Sense, Ui, Vec2, ViewportCommand, ViewportId, WidgetInfo};

/// The application, and what it asked of its window. ⚠️ Not a plugin: while the window is
/// minimised, eframe runs `logic` alone, outside any pass, and no plugin hook sees what it asks,
/// the window brought back included. The commands are read after `logic` and again after `ui`.
pub(crate) struct Watched {
    app: ui::DevNotesApp,
    hidden: bool,
    put_away: u32,
    /// The root's commands of this pass already read: `ui` adds to the list `logic` began.
    read: usize,
}

impl Watched {
    pub(crate) fn new(app: ui::DevNotesApp) -> Self {
        Watched {
            app,
            hidden: false,
            put_away: 0,
            read: 0,
        }
    }

    fn follow(&mut self, ctx: &Context) {
        let commands = ctx.viewport_for(ViewportId::ROOT, |root| root.commands.clone());
        for command in commands.iter().skip(self.read) {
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
        self.read = commands.len();
    }
}

impl eframe::App for Watched {
    fn logic(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        self.read = 0;
        self.app.logic(ctx, frame);
        self.follow(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        self.follow(ui.ctx());
        let said = if self.hidden {
            "window-hidden"
        } else {
            "window-shown"
        };
        mark(ui, said, said);
        mark(ui, "window-put-away", &self.put_away.to_string());
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.app.save(storage);
    }

    fn on_exit(&mut self) {
        self.app.on_exit();
    }

    fn auto_save_interval(&self) -> std::time::Duration {
        self.app.auto_save_interval()
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(visuals)
    }

    fn persist_egui_memory(&self) -> bool {
        self.app.persist_egui_memory()
    }

    fn raw_input_hook(&mut self, ctx: &Context, raw_input: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, raw_input);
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
