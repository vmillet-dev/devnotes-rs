use egui::accesskit::Node;

use super::App;
use crate::driver::Tree;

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
        self.0.expect("the gate lists its libraries", |tree| tree.has("vault-library"));
        self.0.fill("vault-passphrase", "the passphrase's field", phrase);
    }

    /// Types in the confirmation's field, at the end of what it holds.
    pub fn confirm_phrase(&mut self, phrase: &str) {
        self.0.fill("vault-confirmation", "the confirmation's field", phrase);
    }

    /// Clicks the button that makes or opens the library.
    pub fn submit(&mut self) {
        self.0.click_until(
            "the gate's button",
            |app| app.click("vault-submit", "the gate's button"),
            answered,
        );
    }

    /// Has the gate open another library of the profile.
    pub fn choose_library(&mut self, name: &str) {
        self.0.click("vault-library-switch", "the menu of the libraries");
        let option = self.0.seen("the library in the menu", |tree| {
            let option = tree.named("vault-library-switch-", name)?;
            option.author_id().map(str::to_owned)
        });
        self.0.click(&option, "the library in the menu");
        self.expect_library(name, "the gate asks for that one");
    }

    /// *Forgotten your passphrase?*: what it would do is said.
    pub fn forget(&mut self) {
        self.0.click("vault-forgotten", "« Forgotten your passphrase? »");
        self.0.expect("what would be lost is said", |tree| {
            tree.has("vault-archive") && !tree.has("vault-passphrase")
        });
    }

    /// Goes back to the phrase, nothing touched.
    pub fn keep_trying(&mut self) {
        self.0.click("vault-keep-trying", "the way back");
        self.expect_phrase_asked("the phrase is asked again");
    }

    /// Archives the library whose phrase is forgotten.
    pub fn archive(&mut self) {
        self.0.click("vault-archive-confirm", "the button that archives it");
    }

    /// Sets the damaged library aside.
    pub fn set_aside(&mut self) {
        self.0.click("vault-set-aside", "« Set it aside and start fresh »");
    }

    /// The gate asks for the phrase of this library.
    pub fn expect_library(&mut self, name: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.find("vault-library-switch").and_then(Node::value) == Some(name));
    }

    /// The gate says the library is damaged, and starts nothing on it.
    pub fn expect_damaged(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("vault-damaged") && tree.has("vault-set-aside") && !tree.has("area-switch")
        });
    }

    /// The place something was put in is told.
    pub fn expect_place_told(&mut self, words: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.texts("status-toast").iter().any(|said| said.contains(words)));
    }

    /// The gate asks for a phrase twice: this profile has no library yet.
    pub fn expect_new_phrase_asked(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("vault-confirmation") && !tree.has("area-switch"));
    }

    /// The gate asks for the library's phrase, once.
    pub fn expect_phrase_asked(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("vault-passphrase") && !tree.has("vault-confirmation"));
    }

    /// The phrases typed cannot be chosen: the button is out of reach.
    pub fn expect_phrase_refused(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.is_disabled("vault-submit"));
    }

    /// The gate says the two phrases differ: the button is out of reach.
    pub fn expect_phrases_differ(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.text("vault-problem").is_some_and(|said| !said.is_empty())
                && tree.is_disabled("vault-submit")
        });
    }

    /// The gate says the phrase is not the library's, which stays shut.
    pub fn expect_wrong_phrase(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.text("vault-problem").is_some_and(|said| !said.is_empty()) && !tree.has("area-notes")
        });
    }

    /// The check for a new version answered, and the gate offers none.
    pub fn expect_no_update(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("update-dot"));
        self.0.expect_at_rest(says, |tree| !tree.has("gate-update"));
    }

    fn expect_open(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("area-switch"));
    }
}

/// The gate is opening the library, or says why it does not.
fn answered(tree: &Tree) -> bool {
    !tree.has("vault-submit")
        || tree.is_disabled("vault-submit")
        || tree.text("vault-problem").is_some_and(|said| !said.is_empty())
}
