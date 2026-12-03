use std::time::Instant;

use super::App;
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
        self.0.expect("the gate lists its libraries", |tree| tree.has("vault-library"));
        self.0.fill("vault-passphrase", "the passphrase's field", phrase);
    }

    /// Types in the confirmation's field, at the end of what it holds.
    pub fn confirm_phrase(&mut self, phrase: &str) {
        self.0.fill("vault-confirmation", "the confirmation's field", phrase);
    }

    /// Clicks the button that makes or opens the library. ⚠️ On a machine whose own pointer moves, a
    /// click can be dropped: clicked again until the gate answers.
    pub fn submit(&mut self) {
        let until = Instant::now() + PATIENCE;
        while Instant::now() < until {
            self.0.click("vault-submit", "the gate's button");
            if (0..20).any(|_| answered(&self.0.tree())) {
                return;
            }
        }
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
