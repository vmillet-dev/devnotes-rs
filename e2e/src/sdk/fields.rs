use super::{App, Shortcut};

/// The form that asks for a snippet's `{{fields}}` before it is copied.
pub struct Fields<'a>(pub(super) &'a mut App);

impl Fields<'_> {
    /// Types a field's value, over what it holds; the fields counted from 0, in the text's order.
    pub fn type_value(&mut self, field: usize, value: &str) {
        self.0.click_nth("placeholder-input", field, "the field of a value to fill");
        self.0.press(Shortcut::SelectAll);
        self.0.type_text(value);
    }

    /// *Copy as is*: the braces stay.
    pub fn copy_as_is(&mut self) {
        self.0.click("placeholder-copy-raw", "« Copy as is »");
        self.expect_closed("the form closes once the snippet is copied");
    }

    /// *Cancel*: nothing is kept.
    pub fn cancel(&mut self) {
        self.0.click("placeholder-cancel", "« Cancel »");
        self.expect_closed("the form closes");
    }

    /// Copies the snippet, filled.
    pub fn copy(&mut self) {
        self.0.press(Shortcut::Enter);
        self.expect_closed("the form closes once the snippet is copied");
    }

    /// The form is open, the keyboard in its first field.
    pub fn expect_open(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has_focus("placeholder-input"));
    }

    /// A field holds this value.
    pub fn expect_value(&mut self, field: usize, value: &str, says: &str) {
        self.0.expect(says, |tree| {
            let inputs = tree.all("placeholder-input");
            inputs.get(field).and_then(|input| input.value()) == Some(value)
        });
    }

    fn expect_closed(&mut self, says: &str) {
        self.0.expect(says, |tree| !tree.has("placeholder-form-hint"));
    }
}
