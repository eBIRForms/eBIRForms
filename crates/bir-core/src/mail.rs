//! What a letter in Mail is about: the form, the period and whether the return
//! is an amended one, read from the form and period parts of its file name.

use serde::Serialize;

use crate::forms::registry::{FilingFrequency, find_form};

/// How long a letter stays in Mail, from the day it came in.
pub const LETTER_DAYS: i64 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PeriodKind {
    Month,
    Quarter,
    Year,
    Day,
}

/// Month, quarter and day only where the kind has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MailPeriod {
    pub kind: PeriodKind,
    pub year: i32,
    pub month: Option<u32>,
    pub quarter: Option<u32>,
    pub day: Option<u32>,
}

/// The form's code in a file name: `1601Cv2018` is `1601C`, `1600VTv2018` is
/// `1600VT`, and `1601EQ` has no version to take off. `None` for a text that
/// is no form's.
pub fn form_code(form_type: &str) -> Option<String> {
    let versioned = |at: usize| {
        (form_type.as_bytes().get(at + 1..at + 5))
            .is_some_and(|year| year.iter().all(u8::is_ascii_digit))
    };
    let code: String = (form_type.match_indices('v'))
        .find(|(at, _)| versioned(*at))
        .map_or(form_type, |(at, _)| &form_type[..at])
        .trim()
        .replace('-', "");
    let (number, letters) = code.split_at_checked(4)?;
    (number.bytes().all(|byte| byte.is_ascii_digit())
        && letters.len() <= 3
        && letters.bytes().all(|byte| byte.is_ascii_uppercase()))
    .then_some(code)
}

/// The period in a file name, as the form `form` writes it, and whether the
/// name says that the return is an amended one: a version `V1` to `V99` after
/// the period. The period is `None` when it does not read.
pub fn read_period(form: &str, text: &str) -> (Option<MailPeriod>, bool) {
    let text = text.trim();
    // These two end in a land title number, which can look like a version.
    let version = (!matches!(form, "1606" | "1706")).then(|| without_version(text));
    match version.flatten() {
        Some(period) => (period_of(form, period), true),
        None => (period_of(form, text), false),
    }
}

fn without_version(text: &str) -> Option<&str> {
    let (period, number) = text.rsplit_once('V')?;
    (matches!(number.len(), 1 | 2)
        && !number.starts_with('0')
        && number.bytes().all(|byte| byte.is_ascii_digit()))
    .then_some(period)
}

fn period_of(form: &str, text: &str) -> Option<MailPeriod> {
    let (digits, rest) = text.split_at(text.bytes().take_while(u8::is_ascii_digit).count());
    let number = |from: usize, to: usize| digits.get(from..to)?.parse::<u32>().ok();
    let year = |from: usize| {
        i32::try_from(number(from, from + 4)?)
            .ok()
            .filter(|year| (1900..2100).contains(year))
    };
    let month = |from: usize| number(from, from + 2).filter(|month| (1..=12).contains(month));
    let whole_year = |year| MailPeriod {
        kind: PeriodKind::Year,
        year,
        month: None,
        quarter: None,
        day: None,
    };
    let of_quarter = |year| {
        let quarter = rest.strip_prefix('Q')?.parse::<u32>().ok();
        quarter
            .filter(|quarter| rest.len() == 2 && (1..=4).contains(quarter))
            .map(|quarter| MailPeriod {
                kind: PeriodKind::Quarter,
                quarter: Some(quarter),
                ..whole_year(year)
            })
    };
    // 1707A is for a tax year too and names its last day.
    let yearly = form == "1707A"
        || find_form(form).is_some_and(|known| matches!(known.frequency, FilingFrequency::Annual));
    match digits.len() {
        // The month a year ends in and the year's two digits; else the year.
        4 if rest.is_empty() && form == "1702MX" && month(0).is_some() => {
            Some(whole_year(2000 + i32::try_from(number(2, 4)?).ok()?))
        }
        4 if rest.is_empty() => year(0).map(whole_year),
        4 => of_quarter(year(0)?),
        // A month; the last month of the year where the form is a year's.
        6 if rest.starts_with('Q') => month(0).and(of_quarter(year(2)?)),
        // 0619F writes the kind of tax after it.
        6 if rest.len() <= 3 && rest.bytes().all(|byte| byte.is_ascii_uppercase()) => {
            let (month, year) = (month(0)?, year(2)?);
            Some(if yearly {
                whole_year(year)
            } else {
                MailPeriod {
                    kind: PeriodKind::Month,
                    month: Some(month),
                    ..whole_year(year)
                }
            })
        }
        // A day; 0605 and 2200S write a clock time after it, 1606 and 1706 the
        // land title number, which is not for showing.
        8 | 14 if rest.is_empty() || (digits.len() == 8 && rest.starts_with('_')) => {
            let (month, day, year) = (month(0)?, number(2, 4)?, year(4)?);
            chrono::NaiveDate::from_ymd_opt(year, month, day)?;
            Some(if yearly {
                whole_year(year)
            } else {
                MailPeriod {
                    kind: PeriodKind::Day,
                    month: Some(month),
                    day: Some(day),
                    ..whole_year(year)
                }
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(form: &str, text: &str) -> String {
        let (period, amended) = read_period(form, text);
        let words = match period {
            None => "nothing".to_owned(),
            Some(MailPeriod {
                kind,
                year,
                month,
                quarter,
                day,
            }) => match (kind, month, quarter, day) {
                (PeriodKind::Month, Some(month), None, None) => format!("month {year}-{month}"),
                (PeriodKind::Quarter, None, Some(quarter), None) => format!("Q{quarter} {year}"),
                (PeriodKind::Year, None, None, None) => format!("year {year}"),
                (PeriodKind::Day, Some(month), None, Some(day)) => {
                    format!("day {year}-{month}-{day}")
                }
                parts => format!("{parts:?} do not belong together"),
            },
        };
        if amended { words + ", amended" } else { words }
    }

    /// Every form that is filed, with a period as it writes it.
    #[test]
    fn every_form_s_period_reads() {
        for (forms, text, expected) in [
            (
                "0619E 1600PT 1600VT 1601C 2000 2550M",
                "112026",
                "month 2026-11",
            ),
            ("0619F", "112026WB", "month 2026-11"),
            ("0619F", "012026", "month 2026-1"),
            ("1701 1701A 1701MS 1702EX 1702RT", "122025", "year 2025"),
            ("1701A 1702EX 1702RT", "062026", "year 2026"),
            ("1702MX", "1225", "year 2025"),
            ("1604C 1604E 1604F 1700", "2025", "year 2025"),
            ("1601EQ 1601FQ 1602Q 1603Q 1701Q 1702Q", "2026Q3", "Q3 2026"),
            ("2550Q 2551Q 2553", "122026Q3", "Q3 2026"),
            ("2550Q", "062026Q1", "Q1 2026"),
            (
                "1600WP 1707 1800 1801 2000OT 2552 2200A 2200AN 2200C 2200M 2200P 2200T",
                "06152026",
                "day 2026-6-15",
            ),
            ("1801", "02291984", "day 1984-2-29"),
            ("1707A", "12312026", "year 2026"),
            ("0605 2200S", "06152026143024", "day 2026-6-15"),
            ("2200S", "06152026", "day 2026-6-15"),
            ("1606 1706", "06152026_T12345", "day 2026-6-15"),
            ("1606 1706", "06152026_", "day 2026-6-15"),
        ] {
            for form in forms.split(' ') {
                assert!(find_form(form).is_some(), "{form} is not in the library");
                assert_eq!(shown(form, text), expected, "{form} {text}");
                for version in ["V1", "V2", "V99"] {
                    let name = format!("{text}{version}");
                    let amended = if matches!(form, "1606" | "1706") {
                        expected.to_owned()
                    } else {
                        format!("{expected}, amended")
                    };
                    assert_eq!(shown(form, &name), amended, "{form} {name}");
                }
            }
        }
    }

    #[test]
    fn a_form_nobody_knows_reads_by_the_shape_alone() {
        for (text, expected) in [
            ("112026", "month 2026-11"),
            ("2025", "year 2025"),
            ("2026Q1", "Q1 2026"),
            ("122026Q4", "Q4 2026"),
            ("06152026", "day 2026-6-15"),
        ] {
            assert_eq!(shown("9999Z", text), expected, "{text}");
        }
    }

    #[test]
    fn what_is_no_period_reads_as_nothing() {
        for text in [
            "",
            "x",
            "1225",
            "132026",
            "002026",
            "11202",
            "2026Q5",
            "2026Q0",
            "2026Q12",
            "2026q3",
            "122026Q",
            "02302026",
            "20261115",
            "0615202614",
            "112026wb",
            "112026ABCD",
            "112026_T1",
            "06152026T12345",
            "V1",
            "٠٦٢٠٢٦",
        ] {
            let read = shown("1601C", text);
            assert!(read.starts_with("nothing"), "{text} read as {read}");
        }
        // V0, V01 and V100 are no versions, so they belong to the period and spoil it.
        for text in ["112026V0", "112026V01", "112026V100", "112026V"] {
            assert_ne!(shown("1601C", text), "month 2026-11, amended", "{text}");
        }
    }

    #[test]
    fn a_form_s_code_stands_before_its_version() {
        for (text, expected) in [
            ("1601Cv2018", Some("1601C")),
            ("1600VTv2018", Some("1600VT")),
            ("1702EXv2018C", Some("1702EX")),
            ("1702-RTv2018C", Some("1702RT")),
            ("2200ANv2018", Some("2200AN")),
            ("1601EQ", Some("1601EQ")),
            ("0605", Some("0605")),
            ("2550M", Some("2550M")),
            ("", None),
            ("160", None),
            ("1601Cv18", None),
            ("1601 C", None),
            ("A letter", None),
            ("1601CDEFv2018", None),
            ("٠٦٠٥", None),
        ] {
            assert_eq!(form_code(text).as_deref(), expected, "{text}");
        }
    }
}
