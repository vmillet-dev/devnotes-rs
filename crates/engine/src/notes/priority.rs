use crate::closed_enum::closed_enum;

closed_enum! {
    /// Not sealed: SQL filters and sorts on it. Declared from the least to the most pressing,
    /// the order of the keys 0 to 4.
    pub enum Priority {
        #[default]
        None = "none",
        Low = "low",
        Medium = "medium",
        High = "high",
        Urgent = "urgent",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_of_no_stated_priority_has_none() {
        assert_eq!(Priority::default(), Priority::None);
    }

    #[test]
    fn priorities_rank_from_none_to_urgent() {
        let mut shuffled = [
            Priority::High,
            Priority::None,
            Priority::Urgent,
            Priority::Low,
            Priority::Medium,
        ];
        shuffled.sort();

        assert_eq!(shuffled, Priority::ALL);
    }

    /// Stored in every library and every export: a spelling never changes.
    #[test]
    fn each_priority_keeps_its_stored_spelling() {
        let spellings = Priority::ALL.map(Priority::as_str);

        assert_eq!(spellings, ["none", "low", "medium", "high", "urgent"]);
    }
}
