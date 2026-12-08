use egui::accesskit::Node;

use super::{App, Screen};

/// A JSON snippet explored: its graph, its tree, and what is selected in them. An entry is named by
/// its path, as `$.owner.team`.
pub struct Json<'a>(pub(super) &'a mut App);

/// How a JSON snippet is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonView {
    Code,
    Graph,
    Tree,
}

impl Json<'_> {
    /// Shows the snippet as its code, its graph or its tree.
    pub fn show_as(&mut self, view: JsonView) {
        match view {
            JsonView::Code => self.0.click("editor-view-code", "the « Code » view"),
            JsonView::Graph => self.0.click("editor-view-graph", "the « Graph » view"),
            JsonView::Tree => self.0.click("editor-view-tree", "the « Tree » view"),
        }
    }

    /// Puts the code and the graph side by side, or one at a time again.
    pub fn flip_side_by_side(&mut self) {
        self.0.click("editor-side-by-side", "« Side by side »");
    }

    /// Brings the whole graph in view.
    pub fn fit(&mut self) {
        self.0.click("json-fit", "the button that shows the whole graph");
    }

    /// Selects a node of the graph.
    pub fn select(&mut self, path: &str) {
        self.0
            .click_where("json-node-head", "the node of the graph", |node| at(node, path));
    }

    /// Folds or opens a container of the tree.
    pub fn flip_in_the_tree(&mut self, path: &str) {
        self.0.click_where("json-line", "the line of the tree", |node| at(node, path));
    }

    /// Selects an entry of the tree.
    pub fn select_in_the_tree(&mut self, path: &str) {
        self.flip_in_the_tree(path);
        self.expect_selected(path, "the entry is selected");
    }

    /// Opens every node.
    pub fn open_all(&mut self) {
        self.0.click("json-open-all", "« Open all »");
    }

    /// Folds every node.
    pub fn collapse_all(&mut self) {
        self.0.click("json-collapse-all", "« Collapse all »");
    }

    /// Searches a word in the document.
    pub fn search(&mut self, word: &str) {
        self.0.replace("json-search", "the document's search", word);
    }

    /// Goes to the next match.
    pub fn next_match(&mut self) {
        self.0.click("json-match-next", "the next match's arrow");
    }

    /// Shows what is selected in the code.
    pub fn show_in_code(&mut self) {
        self.0.click("json-show-in-code", "« Show in the code »");
    }

    /// The graph draws this many nodes.
    pub fn expect_nodes(&mut self, count: usize, says: &str) {
        self.0.expect_eq(Screen::graph_nodes, count, says);
    }

    fn expect_selected(&mut self, path: &str, says: &str) {
        self.0.expect_eq(Screen::json_selected, path, says);
    }
}

fn at(node: &Node, path: &str) -> bool {
    node.description() == Some(path)
}

impl Screen {
    /// How many nodes the graph draws.
    pub fn graph_nodes(&self) -> usize {
        self.0.count("json-node-head")
    }

    /// The path of the entry selected, as `$.owner.team`.
    pub fn json_selected(&self) -> String {
        self.0.text("json-selected-path").unwrap_or_default()
    }

    /// The paths of the tree's lines, top to bottom.
    pub fn tree_lines(&self) -> Vec<String> {
        let lines = self.0.all("json-line").into_iter();
        lines.filter_map(|line| line.description().map(str::to_owned)).collect()
    }

    /// Whether a container of the tree is folded.
    pub fn tree_folded(&self, path: &str) -> bool {
        let mut lines = self.0.all("json-line").into_iter();
        lines.any(|line| at(line, path) && line.is_expanded() == Some(false))
    }

    /// How many matches the document's search counts.
    pub fn json_matches(&self) -> String {
        self.0.text("json-match-count").unwrap_or_default()
    }

    /// Whether the code stands beside the graph.
    pub fn side_by_side(&self) -> bool {
        self.0.has("side-by-side")
    }
}
