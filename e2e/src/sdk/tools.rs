use super::App;

/// The tools area: its home and the tool that is open.
pub struct Tools<'a>(pub(super) &'a mut App);

impl Tools<'_> {
    /// Opens a tool from the home, by the name it goes by in the catalogue.
    pub fn open(&mut self, tool: &str) {
        self.0.click(&format!("tools-entry-{tool}"), "the tool on the home");
        self.expect_tool_open("the tool opens");
    }

    /// A tool is open.
    pub fn expect_tool_open(&mut self, says: &str) {
        self.0.expect(says, |tree| tree.has("area-tools") && tree.has("tool-title"));
    }
}
