//! BIR Form 2307, January 2018 (ENCS) — Certificate of Creditable Tax Withheld
//! at Source.
//!
//! The certificate is handed to the payee; it is never filed with the BIR, so
//! the draft has no XML, no queue, no submit path and no deadline. It joins
//! the generic open/save dispatch only so the certificate opens, fills, saves
//! and (later) prints like every other form; every filing entry point refuses
//! it (see `NEVER_FILED`).
//!
//! Source of truth: the official two-page PDF, barcode `2307 01/18ENCS`
//! (provenance in `crates/bir-core/tests/official-source/2307-2018-source.json`).
//! The printed layout fixes exactly ten rows per Part III section.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use chrono::Datelike;

use super::queueable::SubmissionLifecycle;
use super::{FilingPeriod, FormValidator, TypedBirForm};
use crate::profile::TaxpayerProfile;

pub const FORM_CODE: &str = "2307";
pub const FORM_REVISION: &str = "2018";
/// Internal exact identity in the other forms' style. No official XML form
/// type exists: the certificate is never transmitted.
pub const FORM_TYPE_ID: &str = "2307v2018";
pub const FORM_VERSION_LABEL: &str = "January 2018 (ENCS)";
pub const QUEUE_SUBMISSION_SUPPORTED: bool = false;
/// sha256 of the official `2307 Jan 2018 ENCS v3.pdf` from the BIR's CDN.
pub const OFFICIAL_FORM_SHA256: &str =
    "eca9476c5f6346939b973e693d35d635f6dd82519b87092c717c21965b0b90f9";

/// The printed table fixes ten rows in each Part III section.
pub const ROWS_PER_SECTION: usize = 10;

/// The refusal every filing entry point answers for the certificate.
pub const NEVER_FILED_REASON: &str =
    "2307 is a certificate handed to the payee; it is never filed with the BIR";

/// One Part III row: description, ATC, the amount of income payment in each
/// month of the quarter, the row's total, and the tax withheld for the
/// quarter. `None` amounts are officially blank cells; `Some(0.0)` is an
/// explicitly entered zero.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Form2307Row {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub atc: String,
    #[serde(default)]
    pub month1: Option<f64>,
    #[serde(default)]
    pub month2: Option<f64>,
    #[serde(default)]
    pub month3: Option<f64>,
    /// Sum of the three month columns; recomputed, never entered.
    #[serde(default)]
    pub total: f64,
    #[serde(default)]
    pub tax_withheld: Option<f64>,
}

impl Form2307Row {
    pub fn is_empty(&self) -> bool {
        self.description.trim().is_empty()
            && self.atc.trim().is_empty()
            && self.month1.is_none()
            && self.month2.is_none()
            && self.month3.is_none()
            && self.tax_withheld.is_none()
    }
}

/// One signatory block. The payor signs first; the payee signs the CONFORME.
/// Both blocks print the same boxes: the signature-over-printed-name line
/// (which carries the title/designation and TIN), the tax agent accreditation
/// or attorney's roll number, and its dates of issue and expiry. Dates are
/// manual `MM/DD/YYYY` text, as the other forms carry them.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Form2307Signatory {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub title_or_designation: String,
    #[serde(default)]
    pub tin: String,
    #[serde(default)]
    pub tax_agent_accreditation_number: String,
    #[serde(default)]
    pub tax_agent_date_of_issue: String,
    #[serde(default)]
    pub tax_agent_date_of_expiry: String,
}

/// One section's computed totals: the sum of each month column, the sum of
/// the row totals, and the sum of the tax withheld.
#[derive(Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Form2307SectionTotals {
    #[serde(default)]
    pub month1: f64,
    #[serde(default)]
    pub month2: f64,
    #[serde(default)]
    pub month3: f64,
    #[serde(default)]
    pub total: f64,
    #[serde(default)]
    pub tax_withheld: f64,
}

/// Complete typed draft for exact identity `2307v2018`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Form2307Draft {
    pub id: Option<i64>,

    // Storage identity: the payor (the certificate's issuer) owns the draft.
    // Open-ended slot, as 0605 numbers several payments of one year: several
    // certificates of one quarter (different payees) each keep their own.
    pub tin: String,
    pub taxable_year: u16,
    pub slot: u8,

    // Item 1 — For the Period, as its six printed boxes (MM/DD/YYYY each).
    #[serde(default)]
    pub period_from_month: Option<u8>,
    #[serde(default)]
    pub period_from_day: Option<u8>,
    #[serde(default)]
    pub period_from_year: Option<u16>,
    #[serde(default)]
    pub period_to_month: Option<u8>,
    #[serde(default)]
    pub period_to_day: Option<u8>,
    #[serde(default)]
    pub period_to_year: Option<u16>,

    // Part I — Payee. Free entry on every certificate. The TIN keeps the
    // app's segment convention (three digits per segment; the branch digits
    // as one segment), as the other forms' TIN boxes do.
    #[serde(default)]
    pub payee_tin1: String,
    #[serde(default)]
    pub payee_tin2: String,
    #[serde(default)]
    pub payee_tin3: String,
    #[serde(default)]
    pub payee_tin_branch: String,
    #[serde(default)]
    pub payee_name: String,
    #[serde(default)]
    pub payee_registered_address: String,
    #[serde(default)]
    pub payee_zip_code: String,
    #[serde(default)]
    pub payee_foreign_address: String,

    // Part II — Payor, prefilled from the profile. The payor TIN is the
    // draft's own `tin` (profile-locked on the page, as on the other forms).
    #[serde(default)]
    pub payor_name: String,
    #[serde(default)]
    pub payor_registered_address: String,
    #[serde(default)]
    pub payor_zip_code: String,

    // Part III — Income Payments Subject to Expanded Withholding Tax, then
    // Money Payments Subject to Withholding of Business Tax (Government &
    // Private). Exactly ROWS_PER_SECTION rows each; the totals are computed.
    #[serde(default = "Form2307Draft::empty_rows")]
    pub expanded_rows: Vec<Form2307Row>,
    #[serde(default)]
    pub expanded_totals: Form2307SectionTotals,
    #[serde(default = "Form2307Draft::empty_rows")]
    pub business_rows: Vec<Form2307Row>,
    #[serde(default)]
    pub business_totals: Form2307SectionTotals,

    // The signature blocks: the payor's, then the CONFORME payee's.
    #[serde(default)]
    pub payor_signatory: Form2307Signatory,
    #[serde(default)]
    pub payee_signatory: Form2307Signatory,

    /// Queue-email backing store the trait asks for: the certificate has no
    /// email box and never files, so this stays empty and is never saved.
    /// `serde(skip)` keeps it out of every serialized draft.
    #[serde(skip)]
    pub submission_email: String,

    /// Draft status only: the certificate never leaves it. Flattened so the
    /// generic open/save machinery reads the keys it expects.
    #[serde(flatten)]
    pub lifecycle: SubmissionLifecycle,
}
impl_masked_format!(
    Form2307Draft,
    tin,
    payee_tin1,
    payee_tin2,
    payee_tin3,
    payee_tin_branch,
    payee_name,
    payee_registered_address,
    payee_zip_code,
    payee_foreign_address,
    payor_name,
    payor_registered_address,
    payor_zip_code;
    id,
    taxable_year,
    slot
);

impl Form2307Draft {
    fn empty_rows() -> Vec<Form2307Row> {
        vec![Form2307Row::default(); ROWS_PER_SECTION]
    }

    /// A certificate with no profile behind it (the integration filler):
    /// every box blank, ten rows per section, slot 1.
    pub fn new_blank() -> Self {
        Self {
            id: None,
            tin: String::new(),
            taxable_year: 0,
            slot: 1,
            period_from_month: None,
            period_from_day: None,
            period_from_year: None,
            period_to_month: None,
            period_to_day: None,
            period_to_year: None,
            payee_tin1: String::new(),
            payee_tin2: String::new(),
            payee_tin3: String::new(),
            payee_tin_branch: String::new(),
            payee_name: String::new(),
            payee_registered_address: String::new(),
            payee_zip_code: String::new(),
            payee_foreign_address: String::new(),
            payor_name: String::new(),
            payor_registered_address: String::new(),
            payor_zip_code: String::new(),
            expanded_rows: Self::empty_rows(),
            expanded_totals: Form2307SectionTotals::default(),
            business_rows: Self::empty_rows(),
            business_totals: Form2307SectionTotals::default(),
            payor_signatory: Form2307Signatory::default(),
            payee_signatory: Form2307Signatory::default(),
            submission_email: String::new(),
            lifecycle: SubmissionLifecycle::default(),
        }
    }

    pub fn new_from_profile(profile: &TaxpayerProfile, year: u16, slot: u8) -> Self {
        let mut draft = Self {
            id: None,
            tin: profile.tin.full(),
            taxable_year: year,
            slot,
            period_from_month: None,
            period_from_day: None,
            period_from_year: None,
            period_to_month: None,
            period_to_day: None,
            period_to_year: None,
            payee_tin1: String::new(),
            payee_tin2: String::new(),
            payee_tin3: String::new(),
            payee_tin_branch: String::new(),
            payee_name: String::new(),
            payee_registered_address: String::new(),
            payee_zip_code: String::new(),
            payee_foreign_address: String::new(),
            payor_name: profile.full_name.clone(),
            payor_registered_address: profile.registered_address.clone(),
            payor_zip_code: profile.zip_code.clone(),
            expanded_rows: Self::empty_rows(),
            expanded_totals: Form2307SectionTotals::default(),
            business_rows: Self::empty_rows(),
            business_totals: Form2307SectionTotals::default(),
            payor_signatory: Form2307Signatory::default(),
            payee_signatory: Form2307Signatory::default(),
            submission_email: String::new(),
            lifecycle: SubmissionLifecycle::default(),
        };
        draft.recompute();
        draft
    }

    /// The period From as a calendar date when all three boxes are filled.
    pub fn period_from(&self) -> Option<chrono::NaiveDate> {
        date_from_parts(
            self.period_from_month,
            self.period_from_day,
            self.period_from_year,
        )
    }

    /// The period To as a calendar date when all three boxes are filled.
    pub fn period_to(&self) -> Option<chrono::NaiveDate> {
        date_from_parts(
            self.period_to_month,
            self.period_to_day,
            self.period_to_year,
        )
    }

    /// Write the period From/To as the quarter of `date` (its first and last
    /// day), and tell which month column of the quarter `date` falls in
    /// (1, 2 or 3). The quarter is the calendar quarter of the year.
    pub fn set_period_to_quarter_of(&mut self, date: chrono::NaiveDate) -> u8 {
        let quarter_first_month = ((date.month() - 1) / 3) * 3 + 1;
        let first = chrono::NaiveDate::from_ymd_opt(date.year(), quarter_first_month, 1)
            .expect("month 1-12 day 1 is always a date");
        let last_month = quarter_first_month + 2;
        let first_of_next = if last_month == 12 {
            chrono::NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)
        } else {
            chrono::NaiveDate::from_ymd_opt(date.year(), last_month + 1, 1)
        }
        .expect("month 1-12 day 1 is always a date");
        let last = first_of_next - chrono::Duration::days(1);
        self.period_from_month = Some(first.month() as u8);
        self.period_from_day = Some(first.day() as u8);
        self.period_from_year = Some(first.year() as u16);
        self.period_to_month = Some(last.month() as u8);
        self.period_to_day = Some(last.day() as u8);
        self.period_to_year = Some(last.year() as u16);
        (date.month() - quarter_first_month + 1) as u8
    }

    /// Row totals and both sections' column totals. Deterministic: it never
    /// rewrites the lifecycle timestamps, as the other forms' recomputes.
    pub fn recompute(&mut self) {
        recompute_section(&mut self.expanded_rows, &mut self.expanded_totals);
        recompute_section(&mut self.business_rows, &mut self.business_totals);
    }

    /// The payee TIN as one compact digit string (segments concatenated),
    /// blank segments simply contributing nothing.
    pub fn payee_tin_compact(&self) -> String {
        format!(
            "{}{}{}{}",
            self.payee_tin1, self.payee_tin2, self.payee_tin3, self.payee_tin_branch
        )
    }

    pub fn is_editable(&self) -> bool {
        self.lifecycle.is_editable()
    }
}

fn date_from_parts(
    month: Option<u8>,
    day: Option<u8>,
    year: Option<u16>,
) -> Option<chrono::NaiveDate> {
    match (month, day, year) {
        (Some(month), Some(day), Some(year)) => {
            chrono::NaiveDate::from_ymd_opt(i32::from(year), u32::from(month), u32::from(day))
        }
        _ => None,
    }
}

fn recompute_section(rows: &mut [Form2307Row], totals: &mut Form2307SectionTotals) {
    totals.month1 = 0.0;
    totals.month2 = 0.0;
    totals.month3 = 0.0;
    totals.total = 0.0;
    totals.tax_withheld = 0.0;
    for row in rows.iter_mut() {
        row.total =
            row.month1.unwrap_or(0.0) + row.month2.unwrap_or(0.0) + row.month3.unwrap_or(0.0);
        totals.month1 += row.month1.unwrap_or(0.0);
        totals.month2 += row.month2.unwrap_or(0.0);
        totals.month3 += row.month3.unwrap_or(0.0);
        totals.total += row.total;
        totals.tax_withheld += row.tax_withheld.unwrap_or(0.0);
    }
}

impl FormValidator for Form2307Draft {
    /// The certificate's own consistency rules. The printed form states no
    /// validation, so these are only the dates its boxes must form: each
    /// period end is either all blank or a real date, and a complete To does
    /// not precede a complete From.
    fn validate(&self) -> Vec<(String, String)> {
        let mut errors = Vec::new();
        let from_partial = self.period_from_month.is_some()
            || self.period_from_day.is_some()
            || self.period_from_year.is_some();
        if from_partial && self.period_from().is_none() {
            errors.push((
                "period_from".to_string(),
                "For the Period From is not a complete MM/DD/YYYY date".to_string(),
            ));
        }
        let to_partial = [self.period_to_month, self.period_to_day]
            .iter()
            .any(|part| part.is_some())
            || self.period_to_year.is_some();
        if to_partial && self.period_to().is_none() {
            errors.push((
                "period_to".to_string(),
                "For the Period To is not a complete MM/DD/YYYY date".to_string(),
            ));
        }
        if let (Some(from), Some(to)) = (self.period_from(), self.period_to()) {
            if to < from {
                errors.push((
                    "period_to".to_string(),
                    "For the Period To is before its From".to_string(),
                ));
            }
        }
        errors
    }
}

impl TypedBirForm for Form2307Draft {
    fn form_code(&self) -> &'static str {
        FORM_CODE
    }

    fn form_type_id(&self) -> &'static str {
        FORM_TYPE_ID
    }

    fn filing_period(&self) -> FilingPeriod {
        FilingPeriod::OpenEnded(u32::from(self.slot))
    }

    fn recompute(&mut self) {
        Form2307Draft::recompute(self);
    }

    fn to_bir_field_map(&self) -> BTreeMap<String, String> {
        self.stored_field_map()
    }
}

impl Form2307Draft {
    /// The writer-keyed map the sheet fills: the stored values, with item 1's
    /// months and days in two digits, one for each of the MM and DD boxes.
    pub fn to_print_field_map(&self) -> BTreeMap<String, String> {
        let mut fields = self.stored_field_map();
        for key in [
            "frm2307:txtPeriodFromMonth",
            "frm2307:txtPeriodFromDay",
            "frm2307:txtPeriodToMonth",
            "frm2307:txtPeriodToDay",
        ] {
            if let Some(part) = fields.get_mut(key) {
                *part = format!("{part:0>2}");
            }
        }
        fields
    }

    /// The draft's values under the sheet's keys, as the page and the
    /// assistant read them: item 1's months and days are plain numbers. Every
    /// key the page writes is here under the same name, so the page and the
    /// sheet can never drift apart.
    fn stored_field_map(&self) -> BTreeMap<String, String> {
        let mut fields = BTreeMap::new();
        macro_rules! put {
            ($key:expr, $value:expr) => {
                fields.insert(($key).to_string(), ($value).to_string())
            };
        }
        macro_rules! put_amount {
            ($key:expr, $value:expr) => {
                if let Some(value) = $value {
                    fields.insert(($key).to_string(), format_amount(value));
                }
            };
        }
        macro_rules! put_part {
            ($key:expr, $value:expr) => {
                if let Some(value) = $value {
                    fields.insert(($key).to_string(), value.to_string());
                }
            };
        }
        put_part!("frm2307:txtPeriodFromMonth", self.period_from_month);
        put_part!("frm2307:txtPeriodFromDay", self.period_from_day);
        if let Some(year) = self.period_from_year {
            put!("frm2307:txtPeriodFromYear", year.to_string());
        }
        put_part!("frm2307:txtPeriodToMonth", self.period_to_month);
        put_part!("frm2307:txtPeriodToDay", self.period_to_day);
        if let Some(year) = self.period_to_year {
            put!("frm2307:txtPeriodToYear", year.to_string());
        }
        put!("frm2307:txtPayeeTIN1", self.payee_tin1.clone());
        put!("frm2307:txtPayeeTIN2", self.payee_tin2.clone());
        put!("frm2307:txtPayeeTIN3", self.payee_tin3.clone());
        let payee_tin_filled = [&self.payee_tin1, &self.payee_tin2, &self.payee_tin3]
            .iter()
            .all(|part| part.chars().any(|ch| ch.is_ascii_digit()));
        if payee_tin_filled {
            put!(
                "frm2307:txtPayeeBranchCode",
                format!("{:0>5}", self.payee_tin_branch.trim())
            );
        }
        put!("frm2307:txtPayeeName", self.payee_name.clone());
        put!(
            "frm2307:txtPayeeAddress",
            self.payee_registered_address.clone()
        );
        put!("frm2307:txtPayeeZip", self.payee_zip_code.clone());
        put!(
            "frm2307:txtPayeeForeignAddress",
            self.payee_foreign_address.clone()
        );
        // The payor TIN prints in segments split from the draft's TIN, the
        // same reading the other forms' sheets take of it.
        let digits: String = self.tin.chars().filter(char::is_ascii_digit).collect();
        let at = |start: usize, len: usize| -> String {
            digits.get(start..start + len).unwrap_or("").to_string()
        };
        put!("frm2307:txtPayorTIN1", at(0, 3));
        put!("frm2307:txtPayorTIN2", at(3, 3));
        put!("frm2307:txtPayorTIN3", at(6, 3));
        // The branch is every digit after the ninth, zero-padded left to
        // the comb's five slots as `split_tin` writes it: 3 digits of a
        // 12-digit TIN, up to 5 of a 14-digit one, `00000` for a 9-digit
        // head-office TIN.
        if digits.len() >= 9 {
            put!(
                "frm2307:txtPayorBranchCode",
                format!("{:0>5}", digits.get(9..).unwrap_or(""))
            );
        }
        // The continuation pages' header reads the filer's own TIN from the
        // shared derived key, as every form's print map offers it: the full
        // digit string, branch included.
        if digits.len() >= 9 {
            put!("derived:tin", digits.clone());
        }
        put!("frm2307:txtPayorName", self.payor_name.clone());
        put!(
            "frm2307:txtPayorAddress",
            self.payor_registered_address.clone()
        );
        put!("frm2307:txtPayorZip", self.payor_zip_code.clone());
        for (rows, prefix) in [(&self.expanded_rows, "Exp"), (&self.business_rows, "Bus")] {
            for (index, row) in rows.iter().enumerate() {
                let n = index + 1;
                put!(&format!("frm2307:txt{prefix}Desc{n}"), row.description);
                put!(&format!("frm2307:txt{prefix}ATC{n}"), row.atc);
                put_amount!(&format!("frm2307:txt{prefix}Month1{n}"), row.month1);
                put_amount!(&format!("frm2307:txt{prefix}Month2{n}"), row.month2);
                put_amount!(&format!("frm2307:txt{prefix}Month3{n}"), row.month3);
                if row.total != 0.0 {
                    put!(
                        &format!("frm2307:txt{prefix}Total{n}"),
                        format_amount(row.total)
                    );
                }
                put_amount!(&format!("frm2307:txt{prefix}Tax{n}"), row.tax_withheld);
            }
        }
        for (totals, prefix) in [
            (&self.expanded_totals, "Exp"),
            (&self.business_totals, "Bus"),
        ] {
            if totals.month1 != 0.0 {
                put!(
                    &format!("frm2307:txt{prefix}TotalMonth1"),
                    format_amount(totals.month1)
                );
            }
            if totals.month2 != 0.0 {
                put!(
                    &format!("frm2307:txt{prefix}TotalMonth2"),
                    format_amount(totals.month2)
                );
            }
            if totals.month3 != 0.0 {
                put!(
                    &format!("frm2307:txt{prefix}TotalMonth3"),
                    format_amount(totals.month3)
                );
            }
            if totals.total != 0.0 {
                put!(
                    &format!("frm2307:txt{prefix}GrandTotal"),
                    format_amount(totals.total)
                );
            }
            if totals.tax_withheld != 0.0 {
                put!(
                    &format!("frm2307:txt{prefix}TotalTax"),
                    format_amount(totals.tax_withheld)
                );
            }
        }
        for (signatory, party) in [
            (&self.payor_signatory, "Payor"),
            (&self.payee_signatory, "Payee"),
        ] {
            put!(&format!("frm2307:txt{party}SignatoryName"), signatory.name);
            put!(
                &format!("frm2307:txt{party}SignatoryTitle"),
                signatory.title_or_designation
            );
            put!(&format!("frm2307:txt{party}SignatoryTIN"), signatory.tin);
            put!(
                &format!("frm2307:txt{party}SignatoryTaxAgentNo"),
                signatory.tax_agent_accreditation_number
            );
            put!(
                &format!("frm2307:txt{party}SignatoryDateIssue"),
                signatory.tax_agent_date_of_issue
            );
            put!(
                &format!("frm2307:txt{party}SignatoryDateExpiry"),
                signatory.tax_agent_date_of_expiry
            );
        }
        // The sheet's signature boxes take the printed name, the title and
        // the TIN together on one line, and each tax-agent date splits over
        // its three MM/DD/YYYY combs: the print map shapes both here, under
        // the derived: keys writer-cells.json joins them from.
        for (signatory, party) in [
            (&self.payor_signatory, "payor"),
            (&self.payee_signatory, "payee"),
        ] {
            let line = [
                signatory.name.trim(),
                signatory.title_or_designation.trim(),
                signatory.tin.trim(),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
            put!(&format!("derived:{party}_signature_line"), line);
            for (which, stored) in [
                ("issue", &signatory.tax_agent_date_of_issue),
                ("expiry", &signatory.tax_agent_date_of_expiry),
            ] {
                let (mm, dd, yyyy) = split_date_parts(stored);
                put!(&format!("derived:{party}_{which}_mm"), mm);
                put!(&format!("derived:{party}_{which}_dd"), dd);
                put!(&format!("derived:{party}_{which}_yyyy"), yyyy);
            }
        }
        fields
    }
}

/// `(MM, DD, YYYY)` of a typed tax-agent date: the digit runs in order,
/// or an 8-digit run read as MMDDYYYY. Each part is zero-padded to its
/// comb's width only when it has digits, so an empty or unreadable date
/// yields three empty parts and nothing prints in its combs.
fn split_date_parts(stored: &str) -> (String, String, String) {
    let mut runs: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in stored.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_digit() {
            current.push(ch);
        } else if !current.is_empty() {
            runs.push(std::mem::take(&mut current));
        }
    }
    let (mm, dd, yyyy) = match runs.as_slice() {
        [mm, dd, yyyy, ..] => (mm.clone(), dd.clone(), yyyy.clone()),
        [mm, dd] => (mm.clone(), dd.clone(), String::new()),
        [one] if one.len() == 8 => (
            one[..2].to_string(),
            one[2..4].to_string(),
            one[4..].to_string(),
        ),
        _ => (String::new(), String::new(), String::new()),
    };
    let pad = |part: String, width: usize| {
        if part.is_empty() {
            part
        } else {
            format!("{:0>width$}", part, width = width)
        }
    };
    (pad(mm, 2), pad(dd, 2), pad(yyyy, 4))
}

/// Money as the sheet prints it: the official grouped text (1,234.56),
/// the same shaping every other form's print field map carries.
fn format_amount(value: f64) -> String {
    crate::official_xml::official_amount(value)
}

impl super::queueable::QueueableForm for Form2307Draft {
    const FORM_CODE: &'static str = FORM_CODE;
    const FORM_TYPE: &'static str = FORM_TYPE_ID;
    /// No official XML layout exists: the certificate is never transmitted.
    /// The id names the January 2018 revision for the frozen print sheet.
    const LAYOUT_ID: &'static str = "2307-v2018";
    const NEVER_FILED: bool = true;

    fn lifecycle(&self) -> &SubmissionLifecycle {
        &self.lifecycle
    }
    fn lifecycle_mut(&mut self) -> &mut SubmissionLifecycle {
        &mut self.lifecycle
    }
    fn draft_id(&self) -> Option<i64> {
        self.id
    }
    fn set_draft_id(&mut self, id: Option<i64>) {
        self.id = id;
    }
    fn tin(&self) -> &str {
        &self.tin
    }
    fn taxable_year(&self) -> u16 {
        self.taxable_year
    }
    fn filing_period(&self) -> FilingPeriod {
        FilingPeriod::OpenEnded(u32::from(self.slot))
    }
    /// The certificate never names a filing; the period boxes are the only
    /// honest period code it has.
    fn period_code(&self) -> String {
        match (self.period_from(), self.period_to()) {
            (Some(from), Some(to)) => format!(
                "{:02}{:02}{:04}-{:02}{:02}{:04}",
                from.month(),
                from.day(),
                from.year(),
                to.month(),
                to.day(),
                to.year()
            ),
            _ => String::new(),
        }
    }
    fn parse_period_code(_code: &str) -> Option<(u16, FilingPeriod)> {
        None
    }
    /// The certificate carries no email box: the backing field stays empty
    /// and is never used, since the certificate never files.
    fn submission_email(&self) -> &str {
        &self.submission_email
    }
    /// Same dead value, mutable only because the trait asks for it: queueing
    /// refuses the certificate before any profile re-resolution could run.
    fn submission_email_mut(&mut self) -> &mut String {
        &mut self.submission_email
    }
    fn compute(&mut self) {
        self.recompute();
    }
    fn validate(&self) -> Vec<(String, String)> {
        <Self as FormValidator>::validate(self)
    }
    /// No official XML control ids exist. The writer-keyed map is the only
    /// keyed map the certificate has; nothing filing-side may consume it,
    /// because every filing entry point refuses the form first.
    fn field_map(&self) -> BTreeMap<String, String> {
        self.stored_field_map()
    }
    fn print_field_map(&self) -> BTreeMap<String, String> {
        self.to_print_field_map()
    }
    /// The visible non-filing guard: even a caller that somehow reaches the
    /// generic queue path gets the refusal, never a payload.
    fn queue(
        &mut self,
        _source: crate::filing_queue::QueueAuthSource,
    ) -> Result<(), Vec<(String, String)>> {
        Err(vec![("status".to_string(), NEVER_FILED_REASON.to_string())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::queueable::QueueableForm;

    fn test_profile() -> TaxpayerProfile {
        serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "PAYOR CORPORATION",
            "tin": {
                "segment1": "123",
                "segment2": "456",
                "segment3": "788",
                "branch": "00000"
            },
            "rdo_code": "018",
            "line_of_business": "SOFTWARE DEVELOPMENT",
            "registered_address": "PAYOR ADDRESS",
            "zip_code": "2200",
            "phone": "09123456789",
            "email": "payor@example.com",
            "default_form_type": "2307v2018",
            "taxpayer_type": "Corporation"
        }))
        .expect("test profile must deserialize")
    }

    #[test]
    fn exact_identity_and_never_filed_marker() {
        let draft = Form2307Draft::new_from_profile(&test_profile(), 2026, 1);
        assert_eq!(TypedBirForm::form_type_id(&draft), "2307v2018");
        assert_eq!(FORM_VERSION_LABEL, "January 2018 (ENCS)");
        assert!(Form2307Draft::NEVER_FILED);
        assert!(!QUEUE_SUBMISSION_SUPPORTED);
        assert_eq!(
            TypedBirForm::filing_period(&draft),
            FilingPeriod::OpenEnded(1)
        );
    }

    #[test]
    fn new_from_profile_prefills_the_payor_side_only() {
        let draft = Form2307Draft::new_from_profile(&test_profile(), 2026, 2);
        assert_eq!(draft.payor_name, "PAYOR CORPORATION");
        assert_eq!(draft.payor_registered_address, "PAYOR ADDRESS");
        assert_eq!(draft.payor_zip_code, "2200");
        assert_eq!(draft.tin, "12345678800000");
        assert_eq!(draft.slot, 2);
        assert!(draft.payee_name.is_empty());
        assert_eq!(draft.expanded_rows.len(), ROWS_PER_SECTION);
        assert_eq!(draft.business_rows.len(), ROWS_PER_SECTION);
    }

    #[test]
    fn recompute_derives_row_totals_and_section_totals() {
        let mut draft = Form2307Draft::new_blank();
        draft.expanded_rows[0].month1 = Some(100.0);
        draft.expanded_rows[0].month2 = Some(200.0);
        draft.expanded_rows[0].month3 = Some(300.0);
        draft.expanded_rows[0].tax_withheld = Some(60.0);
        draft.expanded_rows[2].month2 = Some(50.0);
        draft.expanded_rows[2].tax_withheld = Some(5.0);
        draft.business_rows[9].month3 = Some(1_000.0);
        draft.business_rows[9].tax_withheld = Some(100.0);
        draft.lifecycle.updated_at = "fixed".to_string();
        draft.recompute();
        assert_eq!(draft.expanded_rows[0].total, 600.0);
        assert_eq!(draft.expanded_rows[2].total, 50.0);
        assert_eq!(draft.expanded_totals.month1, 100.0);
        assert_eq!(draft.expanded_totals.month2, 250.0);
        assert_eq!(draft.expanded_totals.month3, 300.0);
        assert_eq!(draft.expanded_totals.total, 650.0);
        assert_eq!(draft.expanded_totals.tax_withheld, 65.0);
        assert_eq!(draft.business_totals.month3, 1_000.0);
        assert_eq!(draft.business_totals.total, 1_000.0);
        assert_eq!(draft.business_totals.tax_withheld, 100.0);
        assert_eq!(draft.lifecycle.updated_at, "fixed");
    }

    #[test]
    fn period_boxes_validate_as_dates() {
        let mut draft = Form2307Draft::new_blank();
        assert!(
            FormValidator::validate(&draft).is_empty(),
            "all blank is fine"
        );
        draft.period_from_month = Some(4);
        assert!(
            !FormValidator::validate(&draft).is_empty(),
            "a partial From is an error"
        );
        draft.set_period_to_quarter_of(chrono::NaiveDate::from_ymd_opt(2026, 5, 20).unwrap());
        assert!(FormValidator::validate(&draft).is_empty());
        assert_eq!(draft.period_from_month, Some(4));
        assert_eq!(draft.period_from_day, Some(1));
        assert_eq!(draft.period_from_year, Some(2026));
        assert_eq!(draft.period_to_month, Some(6));
        assert_eq!(draft.period_to_day, Some(30));
        assert_eq!(draft.period_to_year, Some(2026));
        // To before From is an error.
        draft.period_to_month = Some(1);
        draft.period_to_day = Some(1);
        assert!(
            FormValidator::validate(&draft)
                .iter()
                .any(|(field, _)| field == "period_to")
        );
    }

    #[test]
    fn a_certificate_is_never_queued_and_saves_no_email() {
        let mut draft = Form2307Draft::new_from_profile(&test_profile(), 2026, 1);
        // (a) queueing refuses the certificate, as every filing entry point must.
        let refusal = draft
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .expect_err("a certificate can never queue");
        assert!(
            refusal.iter().any(|(_, msg)| msg == NEVER_FILED_REASON),
            "the refusal carries the certificate reason"
        );
        // (b) the dead queue-email backing field never serializes: it is not
        // a key of the stored JSON, however empty it is.
        let stored = serde_json::to_value(&draft).expect("a draft serializes");
        assert!(
            stored.get("submission_email").is_none(),
            "no submission_email key in the stored JSON: {stored}"
        );
        // A stored draft round-trips without it: reopening and re-saving
        // keeps the key absent, and the runtime value stays empty.
        let reopened: Form2307Draft =
            serde_json::from_value(stored.clone()).expect("a stored draft reopens");
        assert!(reopened.submission_email.is_empty());
        let restored = serde_json::to_value(&reopened).expect("a reopened draft serializes");
        assert!(restored.get("submission_email").is_none());
    }

    #[test]
    fn queue_refuses_with_the_certificate_reason() {
        let mut draft = Form2307Draft::new_from_profile(&test_profile(), 2026, 1);
        let refusal = draft
            .queue(crate::filing_queue::QueueAuthSource::Gui)
            .expect_err("a certificate can never queue");
        assert!(
            refusal
                .iter()
                .any(|(_, message)| message == NEVER_FILED_REASON),
            "the refusal must be the visible certificate reason: {refusal:?}"
        );
    }

    #[test]
    fn print_map_covers_every_field_group_once() {
        let mut draft = Form2307Draft::new_blank();
        draft.set_period_to_quarter_of(chrono::NaiveDate::from_ymd_opt(2026, 2, 10).unwrap());
        draft.payee_tin1 = "999".to_string();
        draft.payee_name = "PAYEE INC".to_string();
        draft.expanded_rows[0].month1 = Some(10.0);
        draft.expanded_rows[0].tax_withheld = Some(1.0);
        draft.recompute();
        let map = draft.to_print_field_map();
        assert_eq!(
            map.get("frm2307:txtPeriodFromMonth").map(String::as_str),
            Some("01")
        );
        assert_eq!(
            map.get("frm2307:txtPayeeTIN1").map(String::as_str),
            Some("999")
        );
        assert_eq!(
            map.get("frm2307:txtPayeeName").map(String::as_str),
            Some("PAYEE INC")
        );
        assert_eq!(
            map.get("frm2307:txtExpMonth11").map(String::as_str),
            Some("10.00")
        );
        assert_eq!(
            map.get("frm2307:txtExpTotal1").map(String::as_str),
            Some("10.00")
        );
        assert_eq!(
            map.get("frm2307:txtExpTotalMonth1").map(String::as_str),
            Some("10.00")
        );
        assert_eq!(
            map.get("frm2307:txtExpGrandTotal").map(String::as_str),
            Some("10.00")
        );
        assert_eq!(
            map.get("frm2307:txtExpTotalTax").map(String::as_str),
            Some("1.00")
        );
    }

    /// 01/01/2026 to 03/31/2026 fills every MM and DD box of the paper; the
    /// page and the assistant read the numbers the draft stores.
    #[test]
    fn the_period_prints_two_digits_a_month_and_a_day() {
        let mut draft = Form2307Draft::new_blank();
        let period = |map: &BTreeMap<String, String>| {
            [
                "FromMonth",
                "FromDay",
                "FromYear",
                "ToMonth",
                "ToDay",
                "ToYear",
            ]
            .map(|part| map.get(&format!("frm2307:txtPeriod{part}")).cloned())
        };
        assert_eq!(period(&draft.to_print_field_map()), [const { None }; 6]);
        draft.set_period_to_quarter_of(chrono::NaiveDate::from_ymd_opt(2026, 2, 10).unwrap());
        assert_eq!(
            period(&draft.to_print_field_map()),
            ["01", "01", "2026", "03", "31", "2026"].map(|part| Some(part.to_string()))
        );
        assert_eq!(
            period(&QueueableForm::field_map(&draft)),
            ["1", "1", "2026", "3", "31", "2026"].map(|part| Some(part.to_string()))
        );
    }

    #[test]
    fn print_map_reads_the_branch_of_a_12_digit_payor_tin() {
        let mut draft = Form2307Draft::new_blank();
        // The engine's TIN shape: 9 digits plus the 3-digit branch.
        draft.tin = "123456789001".to_string();
        let map = draft.to_print_field_map();
        assert_eq!(
            map.get("frm2307:txtPayorTIN1").map(String::as_str),
            Some("123")
        );
        assert_eq!(
            map.get("frm2307:txtPayorTIN3").map(String::as_str),
            Some("789")
        );
        assert_eq!(
            map.get("frm2307:txtPayorBranchCode").map(String::as_str),
            Some("00001"),
            "a 12-digit TIN's branch prints zero-padded to the comb's 5 slots"
        );
        // And the 14-digit profile shape keeps its 5-digit branch.
        draft.tin = "12345678900042".to_string();
        let map = draft.to_print_field_map();
        assert_eq!(
            map.get("frm2307:txtPayorBranchCode").map(String::as_str),
            Some("00042")
        );
    }

    #[test]
    fn print_map_zero_pads_the_branch_comb_to_5_slots_for_every_tin_length() {
        let mut draft = Form2307Draft::new_blank();
        // Nothing typed: neither branch box prints anything.
        let blank = draft.to_print_field_map();
        assert!(!blank.contains_key("frm2307:txtPayorBranchCode"));
        assert!(!blank.contains_key("frm2307:txtPayeeBranchCode"));
        // 9 digits, a head-office TIN with no branch: five zeroes.
        draft.tin = "123456789".to_string();
        assert_eq!(
            draft
                .to_print_field_map()
                .get("frm2307:txtPayorBranchCode")
                .map(String::as_str),
            Some("00000")
        );
        // 12 digits: the 3-digit branch left-pads into the 5 slots.
        draft.tin = "123456789001".to_string();
        assert_eq!(
            draft
                .to_print_field_map()
                .get("frm2307:txtPayorBranchCode")
                .map(String::as_str),
            Some("00001")
        );
        // 14 digits: the 5-digit branch already fills the comb.
        draft.tin = "12345678900042".to_string();
        assert_eq!(
            draft
                .to_print_field_map()
                .get("frm2307:txtPayorBranchCode")
                .map(String::as_str),
            Some("00042")
        );
        // The payee's branch pads the same way, once its TIN's three parts
        // carry digits: before that nothing prints in the box at all.
        assert!(
            !draft
                .to_print_field_map()
                .contains_key("frm2307:txtPayeeBranchCode")
        );
        draft.payee_tin1 = "111".to_string();
        draft.payee_tin2 = "222".to_string();
        draft.payee_tin3 = "333".to_string();
        draft.payee_tin_branch = "7".to_string();
        assert_eq!(
            draft
                .to_print_field_map()
                .get("frm2307:txtPayeeBranchCode")
                .map(String::as_str),
            Some("00007")
        );
    }

    #[test]
    fn print_map_shapes_the_signature_lines_and_tax_agent_date_combs() {
        let mut draft = Form2307Draft::new_blank();
        draft.payor_signatory.name = "MARIA CLARA".to_string();
        draft.payor_signatory.title_or_designation = "TREASURER".to_string();
        draft.payor_signatory.tin = "12345678900001".to_string();
        draft.payor_signatory.tax_agent_date_of_issue = "01/02/2026".to_string();
        draft.payor_signatory.tax_agent_date_of_expiry = "12312028".to_string();
        let map = draft.to_print_field_map();
        assert_eq!(
            map.get("derived:payor_signature_line").map(String::as_str),
            Some("MARIA CLARA, TREASURER, 12345678900001")
        );
        assert_eq!(
            map.get("derived:payor_issue_mm").map(String::as_str),
            Some("01")
        );
        assert_eq!(
            map.get("derived:payor_issue_yyyy").map(String::as_str),
            Some("2026")
        );
        assert_eq!(
            map.get("derived:payor_expiry_mm").map(String::as_str),
            Some("12")
        );
        assert_eq!(
            map.get("derived:payor_expiry_dd").map(String::as_str),
            Some("31")
        );
        assert_eq!(
            map.get("derived:payor_expiry_yyyy").map(String::as_str),
            Some("2028")
        );
    }

    #[test]
    fn print_map_writes_signatory_tax_agent_and_accreditation_dates() {
        let mut draft = Form2307Draft::new_blank();
        draft.payor_signatory.tax_agent_accreditation_number = "TA-PAYOR-001".to_string();
        draft.payor_signatory.tax_agent_date_of_issue = "01/15/2025".to_string();
        draft.payor_signatory.tax_agent_date_of_expiry = "01/15/2028".to_string();
        draft.payee_signatory.tax_agent_accreditation_number = "TA-PAYEE-002".to_string();
        draft.payee_signatory.tax_agent_date_of_issue = "02/20/2025".to_string();
        draft.payee_signatory.tax_agent_date_of_expiry = "02/20/2028".to_string();

        let map = draft.to_print_field_map();
        assert_eq!(
            map.get("frm2307:txtPayorSignatoryTaxAgentNo")
                .map(String::as_str),
            Some("TA-PAYOR-001")
        );
        assert_eq!(
            map.get("frm2307:txtPayorSignatoryDateIssue")
                .map(String::as_str),
            Some("01/15/2025")
        );
        assert_eq!(
            map.get("frm2307:txtPayorSignatoryDateExpiry")
                .map(String::as_str),
            Some("01/15/2028")
        );
        assert_eq!(
            map.get("frm2307:txtPayeeSignatoryTaxAgentNo")
                .map(String::as_str),
            Some("TA-PAYEE-002")
        );
        assert_eq!(
            map.get("frm2307:txtPayeeSignatoryDateIssue")
                .map(String::as_str),
            Some("02/20/2025")
        );
        assert_eq!(
            map.get("frm2307:txtPayeeSignatoryDateExpiry")
                .map(String::as_str),
            Some("02/20/2028")
        );
    }

    /// The exact derived keys the print map may shape: the two signature
    /// lines, the four tax-agent date combs in MM/DD/YYYY parts and the
    /// continuation header's TIN. Anything else is a writer mistake the
    /// keys test must catch, so this list is exhaustive on purpose.
    fn derived_keys() -> std::collections::BTreeSet<&'static str> {
        [
            "derived:tin",
            "derived:payor_signature_line",
            "derived:payee_signature_line",
            "derived:payor_issue_mm",
            "derived:payor_issue_dd",
            "derived:payor_issue_yyyy",
            "derived:payor_expiry_mm",
            "derived:payor_expiry_dd",
            "derived:payor_expiry_yyyy",
            "derived:payee_issue_mm",
            "derived:payee_issue_dd",
            "derived:payee_issue_yyyy",
            "derived:payee_expiry_mm",
            "derived:payee_expiry_dd",
            "derived:payee_expiry_yyyy",
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn print_map_keys_all_exist_in_fields_json() {
        let mut draft = Form2307Draft::new_from_profile(&test_profile(), 2026, 1);
        draft.set_period_to_quarter_of(chrono::NaiveDate::from_ymd_opt(2026, 2, 10).unwrap());
        draft.payee_tin1 = "222".to_string();
        draft.payee_tin2 = "333".to_string();
        draft.payee_tin3 = "444".to_string();
        draft.payee_tin_branch = "00001".to_string();
        draft.payee_name = "PAYEE INC".to_string();
        draft.payee_registered_address = "PAYEE ADDRESS".to_string();
        draft.payee_zip_code = "1000".to_string();
        draft.payee_foreign_address = "FOREIGN ADDRESS".to_string();
        for row in draft
            .expanded_rows
            .iter_mut()
            .chain(draft.business_rows.iter_mut())
        {
            row.description = "DESC".to_string();
            row.atc = "WC010".to_string();
            row.month1 = Some(10.0);
            row.month2 = Some(20.0);
            row.month3 = Some(30.0);
            row.tax_withheld = Some(6.0);
        }
        for signatory in [&mut draft.payor_signatory, &mut draft.payee_signatory] {
            signatory.name = "SIGNER".to_string();
            signatory.title_or_designation = "OFFICER".to_string();
            signatory.tin = "111-222-333".to_string();
            signatory.tax_agent_accreditation_number = "TA-001".to_string();
            signatory.tax_agent_date_of_issue = "01/01/2025".to_string();
            signatory.tax_agent_date_of_expiry = "01/01/2028".to_string();
        }
        draft.recompute();

        let fields_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../rules/forms/2307-v2018/fields.json");
        let raw = std::fs::read_to_string(&fields_path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", fields_path.display()));
        let doc: serde_json::Value =
            serde_json::from_str(&raw).expect("2307 fields.json must parse");
        let known_keys: std::collections::BTreeSet<String> = doc["fields"]
            .as_array()
            .expect("fields must be an array")
            .iter()
            .filter_map(|entry| entry["field_key"].as_str().map(str::to_string))
            .collect();

        let emitted = draft.to_print_field_map();
        let stray: Vec<&String> = emitted
            .keys()
            .filter(|key| {
                if key.starts_with("derived:") {
                    !derived_keys().contains(key.as_str())
                } else {
                    !known_keys.contains(*key)
                }
            })
            .collect();
        assert!(
            stray.is_empty(),
            "2307 writer emitted keys missing from rules/forms/2307-v2018/fields.json: {stray:?}"
        );
    }
}
