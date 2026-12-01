use serde::{Deserialize, Serialize};

/// No identifier: the position is the identity — `note_items` is keyed on
/// `(note_id, position)`, and a write rewrites the whole list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub text: String,
    pub done: bool,
}

/// No de-duplication, unlike tags: two identical tasks are two tasks. The editor keeps a
/// trailing empty row to type into, which must not reach the database.
pub fn normalize_items(items: &[ChecklistItem]) -> Vec<ChecklistItem> {
    items
        .iter()
        .filter_map(|item| {
            let text = item.text.trim();
            (!text.is_empty()).then(|| ChecklistItem {
                text: text.to_string(),
                done: item.done,
            })
        })
        .collect()
}

/// The only place the `- [x] ` syntax exists; the front reads it as `copy_text`.
pub fn to_markdown(items: &[ChecklistItem]) -> String {
    items
        .iter()
        .map(|item| format!("- [{}] {}", if item.done { 'x' } else { ' ' }, item.text))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str, done: bool) -> ChecklistItem {
        ChecklistItem {
            text: text.into(),
            done,
        }
    }

    #[test]
    fn an_item_is_kept_trimmed_with_its_state() {
        let items = normalize_items(&[item("  Ship it\t", true), item("Write it up", false)]);

        assert_eq!(items, [item("Ship it", true), item("Write it up", false)]);
    }

    #[test]
    fn a_blank_item_is_dropped() {
        let items = normalize_items(&[item("", false), item(" \t ", true), item("kept", false)]);

        assert_eq!(items, [item("kept", false)]);
    }

    #[test]
    fn two_identical_items_are_two_items_in_their_order() {
        let items = normalize_items(&[item("b", false), item("a", false), item("b", false)]);

        assert_eq!(
            items,
            [item("b", false), item("a", false), item("b", false)]
        );
    }

    #[test]
    fn an_empty_list_stays_empty() {
        assert!(normalize_items(&[]).is_empty());
    }

    #[test]
    fn a_list_is_written_as_markdown_tasks_one_a_line() {
        let markdown = to_markdown(&[item("Ship it", true), item("Write it up", false)]);

        assert_eq!(markdown, "- [x] Ship it\n- [ ] Write it up");
    }

    #[test]
    fn an_empty_list_is_written_as_nothing() {
        assert_eq!(to_markdown(&[]), "");
    }
}
