//! The lettered pages ("Page 2-A") a return's added rows print on, for the
//! line under the box where the filer counts the attachments.
//!
//! The labels come from the code that prints them
//! ([`bir_sheet::overflow_page_labels`]) over the print map of the draft the
//! page holds. They are told to the filer and nothing else: no value, error,
//! saved draft or filed XML reads them.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{SampleMark, print_fields};
use bir_core::forms::FilingStatus;
use bir_core::forms::agent::AgentFormKind;

/// The box of each form where the filer types how many sheets are attached.
/// 0619E, 0619F, 2307 and 2550Q print none.
const COUNT_BOXES: &[(&str, &str)] = &[
    ("0605", "frm0605:txtNoOfSheets"),
    ("1600PT", "frm1600PT:txtPg1I4NoOfSheets"),
    ("1600VT", "frm1600VT:txtPg1I4NoOfSheets"),
    ("1600WP", "frm1600WP:txtSheets"),
    ("1601C", "frm1601c:txtSheets"),
    ("1601EQ", "frm1601EQ:txtNoSheets"),
    ("1601FQ", "frm1601FQ:txtSheets"),
    ("1602Q", "frm1602Q:txtSheets"),
    ("1603Q", "frm1603Q:txtSheets"),
    ("1604C", "frm1604c:txtSheets"),
    ("1604E", "frm1604e:txtSheets"),
    ("1604F", "frm1604f:txtSheets"),
    ("1606", "frm1606:txtSheets"),
    ("1700", "frm1700:txtPg1I37NumberOfAttachments"),
    ("1701", "frm1701:txtPg1I33NumberOfAttachments"),
    ("1701A", "frm1701A:txtNumberAttachments"),
    ("1701MS", "frm1701MS:txtPg1I33NumberOfAttachments"),
    ("1701Q", "frm1701q:txtSheets"),
    ("1702EX", "frm1702EX:txtPg1P2I23NumOfAttachments"),
    ("1702MX", "frm1702MX:txtPg1P2I23NumOfAttachments"),
    ("1702Q", "frm1702q:txtSheets"),
    ("1702RT", "frm1702RT:txtPg1Pt2PagesFilled"),
    ("1706", "frm1706:txtSheets"),
    ("1707", "frm1707:txtPg1I4NoOfSheets"),
    ("1707A", "frm1707Av2021:txtI3Sheets"),
    ("1800", "frm1800v2018:txtSheets"),
    ("1801", "frm1801v2018:txtSheets"),
    ("2000", "frm2000:txtSheets"),
    ("2000OT", "frm2000OT:txtSheets"),
    ("2200A", "frm2200Av2020:txtSheets"),
    ("2200AN", "frm2200ANv2018:txtSheets"),
    ("2200C", "frm2200C:txtPg1I4NoSheets"),
    ("2200M", "frm2200M:txtPg1I3NoSheets"),
    ("2200P", "frm2200P:txtPg1I3NoSheets"),
    ("2200S", "frm2200S:txtSheets"),
    ("2200T", "frm2200Tv2020:txtSheets"),
    ("2550M", "frm2550m:txtSheets"),
    ("2552", "frm2552:txtPg1I3NoOfSheets"),
    ("2553", "frm2553:txtSheets"),
];

/// The count box the line stands under. 2551Q has none here: its Item 5
/// counts BIR's own Schedule 1 continuation sheets, which Check requires.
pub(super) fn count_box(form_code: &str) -> Option<&'static str> {
    COUNT_BOXES
        .iter()
        .find_map(|(code, key)| (*code == form_code).then_some(*key))
}

/// `{key, labels}` when the Draft's added rows print on lettered pages, else
/// null. A sample's held boxes count as blank, as they print.
pub(super) fn answer(
    kind: AgentFormKind,
    status: &FilingStatus,
    draft: &Value,
    sample: Option<&SampleMark>,
) -> Value {
    let code = kind.form_code();
    if *status != FilingStatus::Draft {
        return Value::Null;
    }
    let (Some(key), Some(slug)) = (count_box(code), crate::bir_module::print_slug_for(code)) else {
        return Value::Null;
    };
    let mut fields: BTreeMap<String, String> = match print_fields(kind, draft) {
        Ok(printed) => printed.fields,
        Err(error) => {
            tracing::warn!(
                "{code}: no print map for the extra pages: {}",
                error.message()
            );
            return Value::Null;
        }
    };
    if let Some(mark) = sample {
        mark.hold_blank(&mut fields);
    }
    match bir_sheet::overflow_page_labels(slug, &fields) {
        Ok(labels) if !labels.is_empty() => json!({ "key": key, "labels": labels }),
        Ok(_) => Value::Null,
        Err(error) => {
            tracing::warn!("{code}: no page labels for the extra pages: {error}");
            Value::Null
        }
    }
}
