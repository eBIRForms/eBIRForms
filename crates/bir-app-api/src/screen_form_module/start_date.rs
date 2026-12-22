//! How New return starts a return whose period is not the year's month or
//! quarter list: what it asks ([`ask`]), what the answer writes
//! ([`period_parts`]), and the date that names a Draft, typed in its item
//! 1 ([`write_item_1`]).

use bir_core::db::Database;
use bir_core::forms::FilingStatus;
use bir_core::forms::agent::{self, AgentFormKind};
use serde_json::{Map, Value, json};

use super::{
    PeriodPart, TypedPeriod, created_at, field_length, filed_original, mark_trigger_date,
    read_typed_period, rows_as_needed::DATE_ERROR, sample_period_parts, stored_for_period,
    values_json, write_typed_period,
};

/// What New return asks before it opens each form that is not one return a
/// month, quarter or year of the year's list: `(form, what, label)`.
/// `date`: the day the return is for; `month` and `quarter`: the period the
/// return names itself; `form`: many returns share a period, so the form
/// opens and asks for its own.
const ASKS: [(&str, &str, &str); 14] = [
    ("0605", "form", ""),
    ("1606", "date", "Date of Transaction"),
    ("1706", "date", "Date of Transaction"),
    ("1707", "date", "Date of Transaction"),
    ("1800", "date", "Date of Donation"),
    ("1801", "date", "Date of Death"),
    ("2000", "month", "Month"),
    ("2000OT", "date", "Date of Transaction"),
    ("2200AN", "date", "Date of Removal"),
    ("2200C", "date", "Date of Removal"),
    ("2200S", "date", "Date of Removal"),
    ("2307", "form", ""),
    ("2552", "date", "Date of Transaction or Date of Listing"),
    ("2553", "quarter", "Quarter"),
];

/// The index entry's `asks`; null when New return offers the year's periods.
pub(super) fn ask(code: &str) -> Value {
    ASKS.iter().find(|(form, _, _)| *form == code).map_or(
        Value::Null,
        |(_, what, label)| json!({ "what": what, "label": label }),
    )
}

/// The answer New return sends (`{date: "MM/DD/YYYY"}`, `{year, month}` or
/// `{year, quarter}`) as the form's own period boxes; `None` when `typed`
/// already names the boxes.
pub(super) fn period_parts(
    code: &str,
    parts: &[(String, PeriodPart)],
    typed: &Map<String, Value>,
) -> Option<Map<String, Value>> {
    let number = |key: &str| typed.get(key).and_then(Value::as_u64);
    let answer = if let Some(date) = typed.get("date") {
        let whole = [("date".to_string(), PeriodPart::Date)];
        let date = Map::from_iter([("date".to_string(), date.clone())]);
        let day = read_typed_period(code, &whole, &date);
        if real_day(&day).is_none() {
            return Some(Map::new());
        }
        day
    } else {
        TypedPeriod {
            year: Some(u16::try_from(number("year")?).ok()?),
            month: number("month").and_then(|month| u8::try_from(month).ok()),
            quarter: number("quarter").and_then(|quarter| u8::try_from(quarter).ok()),
            ..TypedPeriod::default()
        }
    };
    Some(boxes_of(code, parts, &answer))
}

pub(super) fn boxes_of(
    code: &str,
    parts: &[(String, PeriodPart)],
    period: &TypedPeriod,
) -> Map<String, Value> {
    parts
        .iter()
        .filter_map(|(key, part)| {
            let text = match part {
                PeriodPart::Year if field_length(code, key) == Some(2) => {
                    format!("{:02}", period.year? % 100)
                }
                PeriodPart::Year => period.year?.to_string(),
                PeriodPart::Month => format!("{:02}", period.month?),
                PeriodPart::YearEndMonth => format!("{:02}", period.year_end_month?),
                PeriodPart::Day => format!("{:02}", period.day?),
                PeriodPart::Quarter(quarter) => (period.quarter? == *quarter).to_string(),
                PeriodPart::Date => {
                    format!("{:02}/{:02}/{}", period.month?, period.day?, period.year?)
                }
            };
            Some((key.clone(), Value::from(text)))
        })
        .collect()
}

/// The forms whose item 1 date names the return: typing another one moves
/// the return to that day.
const DATED_BY_ITEM_1: [&str; 5] = ["2000OT", "2200AN", "2200C", "2200S", "2552"];

/// Item 1's boxes while the return is a Draft: open, so its date can be
/// typed or put right there. Empty for every other return, and for an
/// amended one, which keeps the date its filed version has.
pub(super) fn open_item_1(db: &Database, kind: AgentFormKind, draft: &Value) -> Vec<String> {
    let amended = || match filed_original(db, kind, draft) {
        Ok(original) => !original.is_null(),
        Err(error) => {
            tracing::warn!("reading the return's filed version failed: {error}");
            true
        }
    };
    if !DATED_BY_ITEM_1.contains(&kind.form_code())
        || !agent::identity(kind, draft).is_ok_and(|id| id.status == FilingStatus::Draft)
        || amended()
    {
        return Vec::new();
    }
    sample_period_parts(kind)
        .into_iter()
        .map(|(key, _)| key)
        .collect()
}

/// Whether the filer has given `draft` no date yet.
fn undated(kind: AgentFormKind, parts: &[(String, PeriodPart)], draft: &Value) -> bool {
    if kind.form_code().starts_with("2200") {
        // Its day is filled in by the app until the filer types one.
        draft["trigger_date_model"] == true && draft["trigger_date_entered"] != true
    } else {
        day_of(kind, parts, draft).is_none()
    }
}

/// What the form's own check says about the date in item 1 of `draft` (a day
/// after today, a year the form is not for); `None` when it takes the date.
pub(super) fn date_refusal(
    kind: AgentFormKind,
    parts: &[(String, PeriodPart)],
    draft: &Value,
) -> Result<Option<String>, String> {
    let mut checked = draft.clone();
    let errors = agent::validate(kind, &mut checked)?;
    Ok(errors
        .into_iter()
        .find(|(field, _)| {
            agent::error_keys(kind, field)
                .iter()
                .any(|key| parts.iter().any(|(part, _)| part == key))
        })
        .map(|(_, message)| message.trim().to_string()))
}

/// The calendar day the return's own period boxes hold.
fn day_of(
    kind: AgentFormKind,
    parts: &[(String, PeriodPart)],
    draft: &Value,
) -> Option<chrono::NaiveDate> {
    let values = values_json(kind, draft).ok()?;
    real_day(&read_typed_period(
        kind.form_code(),
        parts,
        values.as_object()?,
    ))
}

fn real_day(period: &TypedPeriod) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::from_ymd_opt(
        i32::from(period.year?),
        u32::from(period.month?),
        u32::from(period.day?),
    )
}

/// Take the date typed in an open item 1 ([`open_item_1`]) out of `edits` and
/// into `draft`, which becomes that day's return with every other answer it
/// has. Answers the boxes it refuses, each with the reason: no real day,
/// another year (its facts are that year's), a day whose return is already
/// saved, or a date the form's own check refuses ([`date_refusal`]).
pub(super) fn write_item_1(
    db: &Database,
    kind: AgentFormKind,
    draft: &mut Value,
    edits: &mut Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let code = kind.form_code();
    let open = open_item_1(db, kind, draft);
    let typed: Map<String, Value> = edits
        .iter()
        .filter(|(key, _)| open.contains(key))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    if typed.is_empty() {
        return Ok(Map::new());
    }
    edits.retain(|key, _| !typed.contains_key(key));
    let parts = sample_period_parts(kind);
    let no_date_yet = undated(kind, &parts, draft);
    let blank = typed
        .values()
        .all(|value| value.as_str().is_some_and(|text| text.trim().is_empty()));
    if blank && no_date_yet {
        return Ok(Map::new());
    }
    let mut shown = values_json(kind, draft)?;
    let boxes = shown.as_object_mut().ok_or("the return shows no boxes")?;
    boxes.extend(typed.clone());
    let period = read_typed_period(code, &parts, boxes);
    // One date: beside parts the app filled in, only all of it typed counts.
    let whole = !blank
        && (!no_date_yet
            || parts.iter().all(|(key, _)| typed.contains_key(key))
            || day_of(kind, &parts, draft).is_none());
    let year = agent::identity(kind, draft)?.taxable_year;
    let refuse = |why: String| {
        // One date, one message: on its first box, as every split date's.
        Ok(parts
            .iter()
            .map(|(key, _)| key)
            .find(|key| typed.contains_key(*key))
            .map(|key| (key.clone(), Value::from(why)))
            .into_iter()
            .collect())
    };
    let Some(day) = real_day(&period).filter(|_| whole) else {
        return refuse(DATE_ERROR.to_string());
    };
    if period.year != Some(year) {
        return refuse(format!(
            "This return is for {year}. Start a return for another year with New return."
        ));
    }
    let mut dated = draft.clone();
    write_typed_period(kind, &parts, &period, &mut dated)?;
    if let Some(stored) = stored_for_period(db, kind, &dated)?
        && (stored["id"].is_null() || stored["id"] != draft["id"])
    {
        // A month's return is in the way of every day of it: its own day is named.
        let day = day_of(kind, &parts, &stored).unwrap_or(day);
        return refuse(format!(
            "A {code} return for {} is already saved. Open that one, or type another date.",
            day.format("%m/%d/%Y")
        ));
    }
    if let Some(why) = date_refusal(kind, &parts, &dated)? {
        return refuse(why);
    }
    for (key, _) in &parts {
        mark_trigger_date(kind, &mut dated, key);
    }
    *draft = dated;
    Ok(Map::new())
}

/// Whether `draft` is the stored Draft `id` whose item 1 date names it: a save
/// moves that row to the day it holds now.
pub(super) fn dates_the_stored_draft(
    db: &Database,
    kind: AgentFormKind,
    id: i64,
    draft: &Value,
) -> Result<bool, String> {
    let Some((_, stored)) = db
        .draft_summary_and_json(id)
        .map_err(|error| error.to_string())?
    else {
        return Ok(false);
    };
    let stored: Value = serde_json::from_str(&stored).map_err(|error| error.to_string())?;
    Ok(created_at(&stored).is_some()
        && created_at(&stored) == created_at(draft)
        && stored["tin"] == draft["tin"]
        && !open_item_1(db, kind, &stored).is_empty())
}
