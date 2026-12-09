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
    Left,
    Right,
    /// The end of the line.
    LineEnd,
    /// The start of the text, its end.
    TextStart,
    TextEnd,
    /// Ctrl+N: a code snippet.
    NewSnippet,
    /// Ctrl+Shift+N: a Note.
    NewNote,
    /// Ctrl+Shift+L: a todo list.
    NewTodoList,
    /// Ctrl+Shift+M: a calculation.
    NewCalculation,
    /// Ctrl+Shift+D: a drawing.
    NewDrawing,
    /// Ctrl+B and Ctrl+I, in a Note.
    Bold,
    Italic,
    /// Alt+↑: moves what has the keyboard up.
    MoveUp,
    /// Alt+↓: moves what has the keyboard down.
    MoveDown,
    /// Alt+→: moves what has the keyboard into what is above it.
    MoveIn,
    /// Alt+←: moves what has the keyboard out of what it is in.
    MoveOut,
    /// Space.
    Space,
    /// Ctrl+Enter: sends the request open.
    Send,
    /// Ctrl+S: saves the request open.
    Save,
    /// Del.
    Delete,
    /// Ctrl+Z.
    Undo,
    /// Ctrl+A.
    SelectAll,
    /// Ctrl+Alt+P: the palette.
    Palette,
    /// Ctrl+K: the search.
    Search,
    /// Ctrl+Shift+T: the search of the tools.
    SearchTools,
    /// Ctrl+F.
    Find,
    /// Ctrl+Alt+G.
    GoToLine,
    /// Shift+Alt+F.
    Format,
    /// Ctrl+1, Ctrl+2 and Ctrl+3.
    NotesArea,
    ToolsArea,
    HttpArea,
    /// Ctrl+B: the side rail.
    SideRail,
    /// A letter or a digit on the card that has the keyboard.
    CardKey(Key),
}

impl Shortcut {
    pub(crate) fn keys(self) -> (Key, Modifiers) {
        match self {
            Self::Escape => (Key::Escape, Modifiers::NONE),
            Self::Enter => (Key::Enter, Modifiers::NONE),
            Self::Tab => (Key::Tab, Modifiers::NONE),
            Self::Up => (Key::ArrowUp, Modifiers::NONE),
            Self::Down => (Key::ArrowDown, Modifiers::NONE),
            Self::Left => (Key::ArrowLeft, Modifiers::NONE),
            Self::LineEnd => (Key::End, Modifiers::NONE),
            Self::Right => (Key::ArrowRight, Modifiers::NONE),
            Self::TextStart => (Key::Home, Modifiers::COMMAND),
            Self::TextEnd => (Key::End, Modifiers::COMMAND),
            Self::NewSnippet => (Key::N, Modifiers::COMMAND),
            Self::NewNote => (Key::N, Modifiers::COMMAND | Modifiers::SHIFT),
            Self::NewTodoList => (Key::L, Modifiers::COMMAND | Modifiers::SHIFT),
            Self::NewCalculation => (Key::M, Modifiers::COMMAND | Modifiers::SHIFT),
            Self::NewDrawing => (Key::D, Modifiers::COMMAND | Modifiers::SHIFT),
            Self::Italic => (Key::I, Modifiers::COMMAND),
            Self::MoveUp => (Key::ArrowUp, Modifiers::ALT),
            Self::MoveDown => (Key::ArrowDown, Modifiers::ALT),
            Self::MoveIn => (Key::ArrowRight, Modifiers::ALT),
            Self::Space => (Key::Space, Modifiers::NONE),
            Self::Send => (Key::Enter, Modifiers::COMMAND),
            Self::Save => (Key::S, Modifiers::COMMAND),
            Self::MoveOut => (Key::ArrowLeft, Modifiers::ALT),
            Self::Delete => (Key::Delete, Modifiers::NONE),
            Self::Undo => (Key::Z, Modifiers::COMMAND),
            Self::SelectAll => (Key::A, Modifiers::COMMAND),
            Self::Palette => (Key::P, Modifiers::COMMAND | Modifiers::ALT),
            Self::Search => (Key::K, Modifiers::COMMAND),
            Self::SearchTools => (Key::T, Modifiers::COMMAND | Modifiers::SHIFT),
            Self::Find => (Key::F, Modifiers::COMMAND),
            Self::GoToLine => (Key::G, Modifiers::COMMAND | Modifiers::ALT),
            Self::Format => (Key::F, Modifiers::SHIFT | Modifiers::ALT),
            Self::NotesArea => (Key::Num1, Modifiers::COMMAND),
            Self::ToolsArea => (Key::Num2, Modifiers::COMMAND),
            Self::HttpArea => (Key::Num3, Modifiers::COMMAND),
            Self::CardKey(key) => (key, Modifiers::NONE),
            // The same keys: in a Note they are the text's.
            Self::SideRail | Self::Bold => (Key::B, Modifiers::COMMAND),
        }
    }
}
