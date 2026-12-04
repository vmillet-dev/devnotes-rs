use egui::accesskit::Node;

use super::{App, Screen};
use std::time::Instant;

use crate::current_step;
use crate::driver::{PATIENCE, Tree};

/// The gate: a phrase makes the library, then opens it.
pub struct Gate<'a>(pub(super) &'a mut App);

impl Gate<'_> {
    /// Types the phrase twice and makes the library, its sample notes on the screen.
    pub fn create_library(&mut self, phrase: &str) {
        self.type_phrase(phrase);
        self.confirm_phrase(phrase);
        self.submit();
        self.expect_open("the new library opens");
    }

    /// Types the phrase and opens the library.
    pub fn unlock(&mut self, phrase: &str) {
        self.try_phrase(phrase);
        self.expect_open("the phrase opens the library");
    }

    /// Types a phrase and tries it, whatever it opens.
    pub fn try_phrase(&mut self, phrase: &str) {
        self.type_phrase(phrase);
        self.submit();
    }

    /// Types in the phrase's field, at the end of what it holds. ⚠️ The gate moves down when its
    /// libraries are listed: a click aimed before lands beside the field.
    pub fn type_phrase(&mut self, phrase: &str) {
        self.0.until("the gate lists its libraries", |tree| tree.has("vault-library"));
        self.0.fill("vault-passphrase", "the passphrase's field", phrase);
    }

    /// Types in the confirmation's field, at the end of what it holds.
    pub fn confirm_phrase(&mut self, phrase: &str) {
        self.0.fill("vault-confirmation", "the confirmation's field", phrase);
    }

    /// Clicks the button that makes or opens the library, again while nothing answers: under macOS
    /// the first click after a relaunch can reach a window not yet ready for it.
    pub fn submit(&mut self) {
        let until = Instant::now() + PATIENCE;
        loop {
            self.0.click("vault-submit", "the gate's button");
            if (0..20).any(|_| answered(&self.0.tree())) {
                return;
            }
            assert!(Instant::now() < until, "« {} »: the gate never answers its button", current_step());
        }
    }

    /// Has the gate open another library of the profile.
    pub fn choose_library(&mut self, name: &str) {
        self.0.click("vault-library-switch", "the menu of the libraries");
        let option = self.0.seen("the library in the menu", |tree| {
            let option = tree.named("vault-library-switch-", name)?;
            option.author_id().map(str::to_owned)
        });
        self.0.click(&option, "the library in the menu");
        self.0.expect_eq(|s| s.gate().library, name, "the gate asks for that one");
    }

    /// *Forgotten your passphrase?*: what it would do is said.
    pub fn forget(&mut self) {
        self.0.click("vault-forgotten", "« Forgotten your passphrase? »");
        self.0.until("what would be lost is said", |tree| {
            tree.has("vault-archive") && !tree.has("vault-passphrase")
        });
    }

    /// Goes back to the phrase, nothing touched.
    pub fn keep_trying(&mut self) {
        self.0.click("vault-keep-trying", "the way back");
        self.0.expect(|s| s.gate().asks_the_phrase(), "the phrase is asked again");
    }

    /// Archives the library whose phrase is forgotten.
    pub fn archive(&mut self) {
        self.0.click("vault-archive-confirm", "the button that archives it");
    }

    /// Sets the damaged library aside.
    pub fn set_aside(&mut self) {
        self.0.click("vault-set-aside", "« Set it aside and start fresh »");
    }

    /// The gate says the phrase is not the library's, which stays shut.
    pub fn expect_wrong_phrase(&mut self, says: &str) {
        self.0.expect(|s| !s.gate().problem.is_empty() && !s.unlocked(), says);
    }

    /// The check for a new version answered, and the gate offers none.
    pub fn expect_no_update(&mut self, says: &str) {
        self.0.until(says, |tree| tree.has("update-dot"));
        self.0.at_rest(says, |tree| !tree.has("gate-update"));
    }

    fn expect_open(&mut self, says: &str) {
        self.0.expect(Screen::unlocked, says);
    }
}

/// The gate is opening the library, or says why it does not.
fn answered(tree: &Tree) -> bool {
    !tree.has("vault-submit")
        || tree.is_disabled("vault-submit")
        || tree.text("vault-problem").is_some_and(|said| !said.is_empty())
}

/// The gate, as it stands. What it does not show is empty, or false.
#[expect(clippy::struct_excessive_bools, reason = "what the screen shows, a fact a field")]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateView {
    /// The library it asks the phrase of.
    pub library: String,
    /// It asks for a phrase.
    pub phrase: bool,
    /// It asks for the phrase twice: the profile has no library yet.
    pub confirmation: bool,
    /// What it says is wrong with what was typed.
    pub problem: String,
    /// Its button is out of reach.
    pub refused: bool,
    /// It says the library is damaged, and offers to set it aside.
    pub damaged: bool,
    /// It offers a new version.
    pub update: bool,
}

impl GateView {
    /// It asks for the library's phrase, once.
    pub fn asks_the_phrase(&self) -> bool {
        self.phrase && !self.confirmation
    }
}

impl Screen {
    /// The gate; all empty once a library is open.
    pub fn gate(&self) -> GateView {
        let tree = &self.0;
        GateView {
            library: tree
                .find("vault-library-switch")
                .and_then(Node::value)
                .unwrap_or_default()
                .to_owned(),
            phrase: tree.has("vault-passphrase"),
            confirmation: tree.has("vault-confirmation"),
            problem: tree.text("vault-problem").unwrap_or_default(),
            refused: tree.is_disabled("vault-submit"),
            damaged: tree.has("vault-damaged") && tree.has("vault-set-aside"),
            update: tree.has("gate-update"),
        }
    }

    /// Whether a library is open, past the gate.
    pub fn unlocked(&self) -> bool {
        self.0.has("area-switch")
    }
}
