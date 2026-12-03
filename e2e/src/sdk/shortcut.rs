use egui::{Key, Modifiers};

/// A shortcut as a person knows it: what it does, whatever key of their keyboard says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shortcut {
    /// Esc.
    Escape,
    /// Enter.
    Enter,
    /// Tab.
    Tab,
    /// The arrows.
    Up,
    Down,
    Right,
    /// The start of the line, of the text.
    Home,
    TextStart,
    /// Ctrl+A.
    SelectAll,
    /// Ctrl+F.
    Find,
    /// Shift+Alt+F.
    Format,
    /// Ctrl+1, Ctrl+2 and Ctrl+3.
    NotesArea,
    ToolsArea,
    HttpArea,
    /// Ctrl+B: the side rail.
    SideRail,
}

impl Shortcut {
    pub(crate) fn keys(self) -> (Key, Modifiers) {
        match self {
            Self::Escape => (Key::Escape, Modifiers::NONE),
            Self::Enter => (Key::Enter, Modifiers::NONE),
            Self::Tab => (Key::Tab, Modifiers::NONE),
            Self::Up => (Key::ArrowUp, Modifiers::NONE),
            Self::Down => (Key::ArrowDown, Modifiers::NONE),
            Self::Right => (Key::ArrowRight, Modifiers::NONE),
            Self::Home => (Key::Home, Modifiers::NONE),
            Self::TextStart => (Key::Home, Modifiers::COMMAND),
            Self::SelectAll => (Key::A, Modifiers::COMMAND),
            Self::Find => (Key::F, Modifiers::COMMAND),
            Self::Format => (Key::F, Modifiers::SHIFT | Modifiers::ALT),
            Self::NotesArea => (Key::Num1, Modifiers::COMMAND),
            Self::ToolsArea => (Key::Num2, Modifiers::COMMAND),
            Self::HttpArea => (Key::Num3, Modifiers::COMMAND),
            Self::SideRail => (Key::B, Modifiers::COMMAND),
        }
    }
}
