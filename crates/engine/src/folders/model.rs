//! A folder cuts a space into regions. Its name and colour travel with an export; where its
//! zone sits on the board never enters this file (see `folders/board`).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::closed_enum::closed_enum;
use crate::error::ValidationError;

closed_enum! {
    /// Assigned on creation, changed from the zone menu after: drawing a folder stays one
    /// gesture. The five are the theme's accents, each with a light-theme twin.
    pub enum FolderColour {
        #[default]
        Blue = "blue",
        Amber = "amber",
        Purple = "purple",
        Green = "green",
        Red = "red",
    }
}

impl FolderColour {
    /// Rotates through the palette so two folders made back to back differ; counted rather
    /// than random, so a test can assert it and a user predict it.
    pub fn nth(index: usize) -> Self {
        Self::ALL[index % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: String,
    pub space_id: String,
    /// Unique among its siblings, case-insensitively, decided by persistence.
    pub name: String,
    #[serde(default)]
    pub colour: FolderColour,
    pub created_at: DateTime<Utc>,
    /// `None` at the top of its space. `default`: a file from before nesting reads flat.
    #[serde(default)]
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FolderDraft {
    pub space_id: String,
    pub name: String,
    pub parent_id: Option<String>,
}

/// What a card shows, resolved by the back end: the front end never joins an id against
/// a list it happens to hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFolder {
    pub id: String,
    pub name: String,
    pub colour: FolderColour,
    /// The names from the top of the space down to this one, said on hover.
    pub path: Vec<String>,
}

/// Where a folder was before it moved, the only thing that can put it back: its space, its
/// parent, and its zone's frame on that parent's board — and the notes filed in it that changed
/// space with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderMove {
    pub folder_id: String,
    pub space_id: String,
    pub parent_id: Option<String>,
    pub frame: Option<crate::folders::board::BoardFrame>,
    pub notes: Vec<String>,
}

/// What a folder's deletion would keep or trash: the live notes under it, sub-folders included,
/// and how many sub-folders it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderContents {
    pub notes: u32,
    pub folders: u32,
}

/// Which folder each note left, the only thing that can put a filing back; `None` was loose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteFiling {
    pub note_id: String,
    pub folder_id: Option<String>,
}

/// How deep folders nest: a guard against a runaway tree, never a level anyone should reach.
pub const MAX_DEPTH: usize = 8;

/// Where a note sits on the board of one folder — or of the space, `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seat {
    /// In the zone of the root's child that holds its folder, at whatever depth.
    Zone(String),
    /// Filed in the root itself: a card on the root's own ground.
    Free,
    /// Outside the root: not on this board at all.
    Elsewhere,
}

/// One space's folders as a tree, read from ids and parents alone: every rule about nesting is
/// asked here, and no name has to be opened to answer it.
#[derive(Debug, Default)]
pub struct Lineage {
    parents: HashMap<String, Option<String>>,
    children: HashMap<Option<String>, Vec<String>>,
}

impl Lineage {
    /// A parent the list does not hold reads as the top: a folder whose parent is gone is not
    /// lost with it.
    pub fn new(links: impl IntoIterator<Item = (String, Option<String>)>) -> Self {
        let links: Vec<(String, Option<String>)> = links.into_iter().collect();
        let known: HashSet<&str> = links.iter().map(|(id, _)| id.as_str()).collect();

        let mut lineage = Self::default();
        for (id, parent) in &links {
            let parent = parent
                .clone()
                .filter(|parent| known.contains(parent.as_str()));
            lineage
                .children
                .entry(parent.clone())
                .or_default()
                .push(id.clone());
            lineage.parents.insert(id.clone(), parent);
        }
        lineage
    }

    pub fn of(folders: &[Folder]) -> Self {
        Self::new(
            folders
                .iter()
                .map(|folder| (folder.id.clone(), folder.parent_id.clone())),
        )
    }

    pub fn contains(&self, id: &str) -> bool {
        self.parents.contains_key(id)
    }

    pub fn parent(&self, id: &str) -> Option<&str> {
        self.parents.get(id).and_then(Option::as_deref)
    }

    /// In the order the folders were handed over: creation, for the board's zones.
    pub fn children(&self, parent: Option<&str>) -> &[String] {
        self.children
            .get(&parent.map(str::to_string))
            .map_or(&[], Vec::as_slice)
    }

    /// The folder and everything under it, the folder first. A cycle a damaged row could make
    /// is walked once.
    pub fn subtree(&self, id: &str) -> Vec<String> {
        if !self.contains(id) {
            return Vec::new();
        }
        let mut found = vec![id.to_string()];
        let mut seen: HashSet<String> = found.iter().cloned().collect();
        let mut at = 0;
        while let Some(current) = found.get(at).cloned() {
            for child in self.children(Some(&current)) {
                if seen.insert(child.clone()) {
                    found.push(child.clone());
                }
            }
            at += 1;
        }
        found
    }

    /// From the top of the space down to the folder itself.
    pub fn path(&self, id: &str) -> Vec<String> {
        if !self.contains(id) {
            return Vec::new();
        }
        let mut path = vec![id.to_string()];
        let mut current = id;
        while let Some(parent) = self.parent(current) {
            if path.iter().any(|seen| seen == parent) {
                break;
            }
            path.push(parent.to_string());
            current = parent;
        }
        path.reverse();
        path
    }

    /// 1 for a folder at the top of its space.
    pub fn depth(&self, id: &str) -> usize {
        self.path(id).len()
    }

    /// How many levels a folder brings with it when it moves: 1 for one with no sub-folder.
    pub fn height(&self, id: &str) -> usize {
        self.subtree(id)
            .iter()
            .map(|below| self.depth(below))
            .max()
            .map_or(0, |deepest| deepest + 1 - self.depth(id))
    }

    /// Where a note of `folder` sits on the board of `root`.
    pub fn seat(&self, root: Option<&str>, folder: Option<&str>) -> Seat {
        if folder == root {
            return Seat::Free;
        }
        let Some(folder) = folder else {
            return Seat::Elsewhere;
        };
        let path = self.path(folder);
        let start = match root {
            None => 0,
            Some(root) => match path.iter().position(|id| id == root) {
                Some(at) => at + 1,
                None => return Seat::Elsewhere,
            },
        };
        path.get(start)
            .map_or(Seat::Elsewhere, |zone| Seat::Zone(zone.clone()))
    }

    /// A folder made under `parent`: in this space, and not past [`MAX_DEPTH`].
    pub fn check_child(&self, parent: Option<&str>) -> Result<(), ValidationError> {
        self.check_room(parent, 1)
    }

    /// A folder moved under `parent` of this tree: never into itself or what it holds, and its
    /// whole sub-tree within [`MAX_DEPTH`].
    pub fn check_move(&self, id: &str, parent: Option<&str>) -> Result<(), ValidationError> {
        if let Some(parent) = parent
            && self.subtree(id).iter().any(|below| below == parent)
        {
            return Err(ValidationError::new(
                "parentId",
                "a folder cannot move into itself",
            ));
        }
        self.check_room(parent, self.height(id).max(1))
    }

    /// A sub-tree `levels` deep arriving from another space under `parent` of this one.
    pub fn check_arrival(
        &self,
        parent: Option<&str>,
        levels: usize,
    ) -> Result<(), ValidationError> {
        self.check_room(parent, levels)
    }

    fn check_room(&self, parent: Option<&str>, levels: usize) -> Result<(), ValidationError> {
        let above = match parent {
            None => 0,
            Some(parent) if self.contains(parent) => self.depth(parent),
            Some(_) => {
                return Err(ValidationError::new(
                    "parentId",
                    "the parent is not a folder of this space",
                ));
            }
        };
        if above + levels > MAX_DEPTH {
            return Err(ValidationError::new(
                "parentId",
                format!("folders nest at most {MAX_DEPTH} deep"),
            ));
        }
        Ok(())
    }
}

pub fn validated_name(raw: &str) -> Result<String, ValidationError> {
    crate::name::readable(raw, "folder")
}

impl FolderDraft {
    pub fn validated_name(&self) -> Result<String, ValidationError> {
        validated_name(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(links: &[(&str, Option<&str>)]) -> Lineage {
        Lineage::new(
            links
                .iter()
                .map(|(id, parent)| ((*id).to_string(), parent.map(str::to_string))),
        )
    }

    /// a ─ b ─ c, and a ─ d, made in that order; e alone at the top.
    fn sample() -> Lineage {
        tree(&[
            ("a", None),
            ("b", Some("a")),
            ("c", Some("b")),
            ("d", Some("a")),
            ("e", None),
        ])
    }

    /// f1 ─ f2 ─ … ─ f8, as deep as folders nest, beside `others`.
    fn deepest(others: &[(&str, Option<&str>)]) -> Lineage {
        let ids: Vec<String> = (1..=MAX_DEPTH).map(|n| format!("f{n}")).collect();
        let chain = ids
            .iter()
            .enumerate()
            .map(|(at, id)| (id.clone(), at.checked_sub(1).map(|up| ids[up].clone())));
        let others = others
            .iter()
            .map(|(id, parent)| ((*id).to_string(), parent.map(str::to_string)));
        Lineage::new(chain.chain(others))
    }

    #[test]
    fn colours_are_handed_out_round_the_palette() {
        let first: Vec<FolderColour> = (0..6).map(FolderColour::nth).collect();

        assert_eq!(
            first,
            [
                FolderColour::Blue,
                FolderColour::Amber,
                FolderColour::Purple,
                FolderColour::Green,
                FolderColour::Red,
                FolderColour::Blue,
            ]
        );
    }

    /// A file written before folders nested or had a colour.
    #[test]
    fn a_folder_read_without_a_parent_or_a_colour_is_blue_at_the_top() {
        let folder: Folder = serde_json::from_str(
            r#"{"id":"f","spaceId":"s","name":"Perf","createdAt":"2026-07-25T09:00:00Z"}"#,
        )
        .unwrap();

        assert_eq!(
            (folder.parent_id, folder.colour),
            (None, FolderColour::Blue)
        );
    }

    #[test]
    fn a_folder_s_name_is_read_trimmed_and_never_blank() {
        let draft = |name: &str| FolderDraft {
            space_id: "s".to_string(),
            name: name.to_string(),
            parent_id: None,
        };

        assert_eq!(draft(" Perf\t").validated_name(), Ok("Perf".to_string()));
        assert_eq!(validated_name("  ").unwrap_err().field, "name");
    }

    #[test]
    fn a_folder_whose_parent_is_not_in_the_list_stands_at_the_top() {
        let lineage = tree(&[("a", Some("gone"))]);

        assert_eq!(lineage.parent("a"), None);
        assert_eq!(lineage.children(None), ["a"]);
        assert!(!lineage.contains("gone"));
    }

    #[test]
    fn children_are_listed_in_the_order_the_folders_were_handed_over() {
        let lineage = sample();

        assert_eq!(lineage.children(None), ["a", "e"]);
        assert_eq!(lineage.children(Some("a")), ["b", "d"]);
        assert!(lineage.children(Some("c")).is_empty());
        assert!(lineage.children(Some("unknown")).is_empty());
    }

    #[test]
    fn a_subtree_is_the_folder_first_then_everything_under_it() {
        let lineage = sample();

        assert_eq!(lineage.subtree("a"), ["a", "b", "d", "c"]);
        assert_eq!(lineage.subtree("c"), ["c"]);
        assert!(lineage.subtree("unknown").is_empty());
    }

    #[test]
    fn a_path_runs_from_the_top_of_the_space_down_and_its_length_is_the_depth() {
        let lineage = sample();

        assert_eq!(lineage.path("c"), ["a", "b", "c"]);
        assert_eq!((lineage.depth("a"), lineage.depth("c")), (1, 3));
        assert!(lineage.path("unknown").is_empty());
        assert_eq!(lineage.depth("unknown"), 0);
    }

    #[test]
    fn the_height_is_how_many_levels_a_folder_takes_with_it() {
        let lineage = sample();

        assert_eq!(lineage.height("a"), 3);
        assert_eq!(lineage.height("b"), 2);
        assert_eq!(lineage.height("e"), 1);
        assert_eq!(lineage.height("unknown"), 0);
    }

    /// Two rows naming each other, which only a damaged library holds.
    #[test]
    fn a_cycle_is_walked_once() {
        let lineage = tree(&[("x", Some("y")), ("y", Some("x"))]);

        assert_eq!(lineage.subtree("x"), ["x", "y"]);
        assert_eq!(lineage.path("x"), ["y", "x"]);
    }

    #[test]
    fn a_note_sits_in_the_zone_of_the_board_s_child_that_holds_its_folder() {
        let lineage = sample();
        let zone = |id: &str| Seat::Zone(id.to_string());
        let cases = [
            (None, None, Seat::Free),
            (Some("a"), Some("a"), Seat::Free),
            (Some("a"), None, Seat::Elsewhere),
            (None, Some("c"), zone("a")),
            (Some("a"), Some("c"), zone("b")),
            (Some("a"), Some("d"), zone("d")),
            (Some("b"), Some("d"), Seat::Elsewhere),
            (Some("e"), Some("c"), Seat::Elsewhere),
            (None, Some("unknown"), Seat::Elsewhere),
        ];

        for (root, folder, seat) in cases {
            assert_eq!(lineage.seat(root, folder), seat, "{root:?} {folder:?}");
        }
    }

    #[test]
    fn a_folder_is_made_at_the_top_or_under_a_folder_of_the_space_short_of_the_deepest() {
        let lineage = deepest(&[]);

        assert_eq!(lineage.check_child(None), Ok(()));
        assert_eq!(lineage.check_child(Some("f7")), Ok(()));
        assert_eq!(
            lineage.check_child(Some("f8")).unwrap_err().field,
            "parentId"
        );
        assert_eq!(
            lineage.check_child(Some("elsewhere")).unwrap_err().field,
            "parentId"
        );
    }

    #[test]
    fn a_folder_never_moves_into_itself_or_what_it_holds() {
        let lineage = sample();

        for into in ["a", "b", "c"] {
            assert_eq!(
                lineage.check_move("a", Some(into)).unwrap_err().field,
                "parentId"
            );
        }
        assert_eq!(lineage.check_move("b", Some("e")), Ok(()));
        assert_eq!(lineage.check_move("b", None), Ok(()));
    }

    /// The sub-tree counts whole: f7 under f6 brings f8 with it.
    #[test]
    fn a_folder_moves_only_where_everything_it_holds_stays_within_the_deepest_level() {
        let lineage = deepest(&[("g", None), ("h", Some("g"))]);

        assert_eq!(lineage.check_move("g", Some("f6")), Ok(()));
        assert_eq!(
            lineage.check_move("g", Some("f7")).unwrap_err().field,
            "parentId"
        );
        assert_eq!(lineage.check_move("h", Some("f7")), Ok(()));
        assert_eq!(lineage.check_move("unknown", Some("f7")), Ok(()));
        assert_eq!(
            lineage
                .check_move("g", Some("elsewhere"))
                .unwrap_err()
                .field,
            "parentId"
        );
    }

    #[test]
    fn a_sub_tree_arriving_from_another_space_counts_its_levels_under_its_new_parent() {
        let lineage = deepest(&[]);

        assert_eq!(lineage.check_arrival(Some("f6"), 2), Ok(()));
        assert_eq!(
            lineage.check_arrival(Some("f7"), 2).unwrap_err().field,
            "parentId"
        );
        assert_eq!(lineage.check_arrival(None, MAX_DEPTH), Ok(()));
        assert_eq!(
            lineage
                .check_arrival(Some("elsewhere"), 1)
                .unwrap_err()
                .field,
            "parentId"
        );
    }
}
