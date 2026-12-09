//! What the list of the sends says.

use chrono::NaiveDate;
use i18n::Language;

use super::*;

#[test]
fn a_day_is_named_by_how_near_it_is() {
    let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
    for (day, words) in [
        ("2026-03-01", "Today"),
        ("2026-02-28", "Yesterday"),
        ("2026-02-27", "2026-02-27"),
        ("2026-03-02", "2026-03-02"),
        ("else", "else"),
    ] {
        assert_eq!(day_label(day, today, Language::En), words);
    }
}
