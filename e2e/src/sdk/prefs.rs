use std::collections::BTreeMap;
use std::path::Path;

use egui::accesskit::Node;
use egui::{Key, Modifiers};
use serde_json::Value;

use super::App;

/// The preferences: *File → Preferences…*, and the file they are kept in.
pub struct Prefs<'a>(pub(super) &'a mut App);

/// A page of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Variables,
    Shortcuts,
    Security,
    Copies,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    French,
    English,
}

/// What *New note* makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultKind {
    Note,
    Snippet,
}

/// What Tab writes in the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indent {
    FourSpaces,
}

/// A switch of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    WrapLines,
    CloseToTray,
    MinimizeToTray,
    CopyAcknowledged,
}

/// An action a key of the cards is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKey {
    Pin,
    Check,
}

impl Prefs<'_> {
    /// *File → Preferences…*, on its first page.
    pub fn open(&mut self) {
        self.0.click("file-menu", "the « File » menu");
        self.0.click("file-preferences", "« Preferences… »");
        self.0.expect("the preferences open", |tree| tree.has("settings-dialog"));
    }

    /// Opens the panel, changes what `change` does, and closes it with its button.
    pub fn change(&mut self, change: impl FnOnce(&mut Self)) {
        self.open();
        change(self);
        self.close();
    }

    /// Goes to a page of the panel.
    pub fn go_to(&mut self, page: Page) {
        match page {
            Page::General => self.0.click("settings-page-general", "the « General » page"),
            Page::Variables => self.0.click("settings-page-variables", "the « Variables » page"),
            Page::Shortcuts => self.0.click("settings-page-shortcuts", "the « Shortcuts » page"),
            Page::Security => self.0.click("settings-page-security", "the « Security » page"),
            Page::Copies => self.0.click("settings-page-backups", "the « Copies » page"),
        }
    }

    /// *Apply*: the panel stays.
    pub fn apply(&mut self) {
        self.0.click("settings-apply", "« Apply »");
        self.0
            .expect("what was chosen is applied", |tree| tree.is_disabled("settings-apply"));
    }

    /// The button that applies and closes.
    pub fn close(&mut self) {
        self.0.click("settings-close", "the button that applies and closes");
        self.expect_closed();
    }

    /// *Cancel*: what was shown goes back.
    pub fn cancel(&mut self) {
        self.0.click("settings-cancel", "« Cancel »");
        self.expect_closed();
    }

    /// Chooses dark or light.
    pub fn choose_theme(&mut self, theme: Theme) {
        match theme {
            Theme::Dark => self.choose("setting-theme-1", "« Dark »"),
            Theme::Light => self.choose("setting-theme-2", "« Light »"),
        }
    }

    /// Chooses how close the cards stand.
    pub fn choose_density(&mut self, density: Density) {
        match density {
            Density::Comfortable => self.choose("setting-density-0", "« Comfortable »"),
            Density::Compact => self.choose("setting-density-1", "« Compact »"),
        }
    }

    /// Chooses the language of the window.
    pub fn choose_language(&mut self, language: Language) {
        self.choose("setting-locale", "the language's menu");
        match language {
            Language::French => self.0.click("setting-locale-1", "« Français »"),
            Language::English => self.0.click("setting-locale-2", "« English »"),
        }
    }

    /// Chooses what *New note* makes.
    pub fn choose_default_kind(&mut self, kind: DefaultKind) {
        match kind {
            DefaultKind::Note => self.choose("setting-note-kind-0", "« Note » as the default"),
            DefaultKind::Snippet => self.choose("setting-note-kind-1", "« Snippet » as the default"),
        }
    }

    /// Chooses how many lines a card previews: 3, 4 or 5.
    pub fn choose_preview_lines(&mut self, lines: usize) {
        self.choose(&format!("setting-preview-lines-{}", lines - 3), "a number of lines");
    }

    /// Chooses what Tab writes in the code.
    pub fn choose_indent(&mut self, indent: Indent) {
        self.choose("setting-indent", "the indentation's menu");
        match indent {
            Indent::FourSpaces => self.0.click("setting-indent-2", "« 4 spaces »"),
        }
    }

    /// Chooses how many decimals a calculation's results have.
    pub fn choose_decimals(&mut self, places: usize) {
        self.choose("setting-calc-decimals", "the decimals' menu");
        self.0
            .click(&format!("setting-calc-decimals-{}", places + 1), "a number of decimals");
    }

    /// Turns a switch over.
    pub fn flip(&mut self, switch: Switch) {
        match switch {
            Switch::WrapLines => self.choose("setting-code-wrap", "the switch of the wrapped lines"),
            Switch::CloseToTray => self.choose("setting-close-to-tray", "« Close to tray »"),
            Switch::MinimizeToTray => self.choose("setting-minimize-to-tray", "« Minimize to tray »"),
            Switch::CopyAcknowledged => {
                self.choose("setting-copy-confirmation", "the switch of the copy's acknowledgement");
            }
        }
    }

    /// Adds a global variable, on its page.
    pub fn add_variable(&mut self, name: &str, value: &str) {
        self.0.click("variable-add", "« Add a variable »");
        self.0.fill("variable-name", "the variable's name", name);
        self.0.fill("variable-value", "the variable's value", value);
    }

    /// Presses a letter as the key of an action, on the « Shortcuts » page.
    pub fn take_key(&mut self, action: CardKey, letter: Key) {
        self.choose(&field(action), "the action's key");
        self.0.key(letter, Modifiers::NONE);
    }

    /// Puts an action's key back.
    pub fn reset_key(&mut self, action: CardKey) {
        self.choose(&field(action).replace("field", "reset"), "the key's « Reset »");
    }

    /// The panel says another action holds the key asked for.
    pub fn expect_key_flagged(&mut self, action: CardKey, says: &str) {
        let at = field(action).replace("field", "error");
        self.0.expect(says, |tree| tree.has(&at));
    }

    /// An action's key, as the panel shows it.
    pub fn expect_key(&mut self, action: CardKey, shown: &str, says: &str) {
        let at = field(action);
        self.0.expect(says, |tree| tree.find(&at).and_then(Node::value) == Some(shown));
    }

    /// The file on the disk holds this value for a setting, named as the file names it.
    pub fn expect_stored(&mut self, setting: &str, value: &str, says: &str) {
        let file = self.0.profile().join("preferences.json");
        let key = format!("devnotes.{setting}");
        self.0
            .expect(says, |_| stored(&file).get(&key).and_then(Value::as_str) == Some(value));
    }

    /// The file on the disk holds one key per setting, each a text.
    pub fn expect_stored_as_texts(&mut self, says: &str) {
        let file = self.0.profile().join("preferences.json");
        self.0.expect(says, |_| {
            let settings = stored(&file);
            !settings.is_empty() && settings.values().all(Value::is_string)
        });
    }

    fn expect_closed(&mut self) {
        self.0.expect("the preferences close", |tree| !tree.has("settings-dialog"));
    }

    /// Scrolled to, above the panel's foot.
    fn choose(&mut self, id: &str, name: &str) {
        self.0.reach("settings-content", (id, name), "settings-cancel");
        self.0.click(id, name);
    }
}

fn field(action: CardKey) -> String {
    let action = match action {
        CardKey::Pin => "pin",
        CardKey::Check => "check",
    };
    format!("shortcut-field-canvas.{action}")
}

fn stored(file: &Path) -> BTreeMap<String, Value> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}
