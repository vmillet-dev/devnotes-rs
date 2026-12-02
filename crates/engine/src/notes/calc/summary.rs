//! What the footer says of the lines chosen: their sum and their mean, exact, in the unit they
//! share. Only numbers add up; the words around the figures are the front's.

use std::str::FromStr;

use rust_decimal::Decimal;

use super::{CalcLine, CalcSheet, CalcUnit, CalcValue, text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalcSummary {
    Figures {
        sum: CalcValue,
        mean: CalcValue,
    },
    /// None of the lines is a number.
    NothingToAdd,
    /// The numbers are not all in one unit; no unit at all is one.
    MixedUnits,
    /// The sum is past what a decimal holds, as a line that overflows.
    Overflow,
}

/// `lines` are zero-based; one that gave no number is left out.
pub fn summary(sheet: &CalcSheet, lines: &[u32]) -> CalcSummary {
    let numbers: Vec<(&str, Option<CalcUnit>)> = lines
        .iter()
        .filter_map(|line| sheet.rows.get(usize::try_from(*line).ok()?))
        .filter_map(|row| match &row.line {
            CalcLine::Value {
                value: CalcValue::Number { value, unit },
                ..
            } => Some((value.as_str(), *unit)),
            _ => None,
        })
        .collect();
    let Some(&(_, unit)) = numbers.first() else {
        return CalcSummary::NothingToAdd;
    };
    if numbers.iter().any(|(_, other)| *other != unit) {
        return CalcSummary::MixedUnits;
    }
    let values: Vec<&str> = numbers.iter().map(|(value, _)| *value).collect();
    let Some((sum, mean)) = figures(&values) else {
        return CalcSummary::Overflow;
    };
    CalcSummary::Figures {
        sum: CalcValue::Number { value: sum, unit },
        mean: CalcValue::Number { value: mean, unit },
    }
}

/// On the decimals themselves: `0.1 + 0.2` is `0.3`.
fn figures(values: &[&str]) -> Option<(String, String)> {
    let mut sum = Decimal::ZERO;
    for value in values {
        sum = sum.checked_add(Decimal::from_str(value).ok()?)?;
    }
    let mean = sum.checked_div(Decimal::from(values.len()))?;
    Some((text(sum), text(mean)))
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::notes::calc::evaluate;
    use crate::notes::calc::units::UnitId;

    fn summed(sheet: &str, lines: &[u32]) -> CalcSummary {
        let today = NaiveDate::from_ymd_opt(2026, 7, 25).expect("a day");
        summary(&evaluate(sheet, today), lines)
    }

    fn figures(sum: &str, mean: &str, unit: Option<UnitId>) -> CalcSummary {
        let unit = unit.map(|unit| CalcUnit { unit, per: None });
        CalcSummary::Figures {
            sum: CalcValue::Number {
                value: sum.into(),
                unit,
            },
            mean: CalcValue::Number {
                value: mean.into(),
                unit,
            },
        }
    }

    #[test]
    fn the_lines_chosen_add_up_and_average_exactly_in_their_unit() {
        assert_eq!(
            summed("0,1 €\n0,2 €\n5 €", &[0, 1]),
            figures("0.3", "0.15", Some(UnitId::Euro))
        );
        assert_eq!(
            summed("1\n2\n4", &[0, 1, 2]),
            figures("7", "2.333333333333333333333333", None)
        );
    }

    #[test]
    fn a_line_that_gave_no_number_is_left_out() {
        let sheet = "3\ndes mots\n1 / 0\n20 %\naujourd'hui\n\n5";

        assert_eq!(
            summed(sheet, &[0, 1, 2, 3, 4, 5, 6, 99]),
            figures("8", "4", None)
        );
    }

    #[test]
    fn lines_without_a_number_have_nothing_to_add() {
        assert_eq!(summed("des mots\n20 %", &[0, 1]), CalcSummary::NothingToAdd);
        assert_eq!(summed("3", &[]), CalcSummary::NothingToAdd);
    }

    #[test]
    fn numbers_in_different_units_or_with_and_without_one_do_not_add_up() {
        assert_eq!(summed("3 €\n2 $", &[0, 1]), CalcSummary::MixedUnits);
        assert_eq!(summed("3 €\n2", &[0, 1]), CalcSummary::MixedUnits);
        assert_eq!(summed("1 km\n2 m", &[0, 1]), CalcSummary::MixedUnits);
    }

    #[test]
    fn a_sum_past_what_a_decimal_holds_overflows() {
        let huge = "79228162514264337593543950335";

        assert_eq!(
            summed(&format!("{huge}\n{huge}"), &[0, 1]),
            CalcSummary::Overflow
        );
    }

    /// The sums and means the front's footer was checked against (`golden/calc-format`).
    #[test]
    fn the_footer_gives_what_the_golden_cases_say() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../../../../golden/calc-format/cases.json"))
                .expect("the golden cases");
        let mut checked = 0;
        for case in &cases {
            let Some(footer) = case["options"]["footer"].as_str() else {
                continue;
            };
            let input: Vec<&str> = case["input"]
                .as_array()
                .expect("an input")
                .iter()
                .map(|value| value.as_str().expect("a number"))
                .collect();
            let all: Vec<u32> = (0..u32::try_from(input.len()).expect("a few")).collect();
            let CalcSummary::Figures { sum, mean } = summed(&input.join("\n"), &all) else {
                panic!("{input:?} adds up");
            };
            let got = if footer == "sum" { sum } else { mean };

            assert_eq!(
                got,
                CalcValue::Number {
                    value: case["output"].as_str().expect("an output").into(),
                    unit: None
                },
                "{footer} of {input:?}"
            );
            checked += 1;
        }
        assert_eq!(checked, 6);
    }
}
