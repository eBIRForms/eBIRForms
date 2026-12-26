//! BIR form data models, ATC tables, form registry, and typed form traits.

/// This app's explicit cap for the runtime-row schedules whose official
/// sources have no cap. Row 13 is shown only so the filer gets the refusal
/// instead of a silent no-op.
pub const DYNAMIC_SCHEDULE_ROW_LIMIT: usize = 12;
/// The settled sentence the page and the assistant both return at row 13.
pub const DYNAMIC_SCHEDULE_ROW_LIMIT_MESSAGE: &str =
    "This schedule takes up to 12 rows in this version.";

macro_rules! impl_masked_format {
    ($ty:ty, $($field:ident),+ ; $($plain:ident),+ $(,)?) => {
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut debug = f.debug_struct(stringify!($ty));
                $(debug.field(stringify!($field), &"•••");)+
                $(debug.field(stringify!($plain), &self.$plain);)+
                debug.finish_non_exhaustive()
            }
        }
    };
    ($ty:ty, $($field:ident),+ $(,)?) => {
        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let mut debug = f.debug_struct(stringify!($ty));
                $(debug.field(stringify!($field), &"•••");)+
                debug.finish_non_exhaustive()
            }
        }
    };
}

pub mod agent;
pub mod atc;
pub mod calendar_status;
pub mod dry_run;
pub mod event_trigger;
pub mod excise_places;
pub(crate) mod filed_profile;
pub mod form_0605;
pub mod form_0605_official;
pub mod form_0619e;
pub mod form_0619e_official;
pub mod form_0619f;
pub mod form_0619f_official;
pub mod form_1600pt;
pub mod form_1600vt;
pub mod form_1600wp;
pub mod form_1601c;
pub mod form_1601eq;
pub mod form_1601fq;
pub mod form_1602q;
pub mod form_1603q;
pub mod form_1604c;
pub mod form_1604e;
pub mod form_1604f;
pub mod form_1606;
pub mod form_1700;
pub mod form_1701;
pub mod form_1701_official;
pub mod form_1701a;
pub mod form_1701ms;
pub mod form_1701q;
pub mod form_1701q_official;
pub mod form_1702ex;
pub mod form_1702mx;
pub mod form_1702mx_official;
pub mod form_1702q;
pub mod form_1702rt;
pub mod form_1702rt_official;
pub mod form_1706;
pub mod form_1707;
pub mod form_1707a;
pub mod form_1800;
pub mod form_1801;
pub mod form_2000;
pub mod form_2000ot;
pub mod form_2200a;
pub mod form_2200an;
pub mod form_2200c;
pub mod form_2200m;
pub mod form_2200p;
pub mod form_2200s;
pub mod form_2200t;
pub mod form_2307;
pub mod form_2550m;
pub mod form_2550q;
pub mod form_2551q;
pub mod form_2552;
pub mod form_2553;
pub mod forms_set;
pub mod kept_text;
pub mod official_inputs;
pub mod payment_cells;
pub mod penalty_items;
pub mod print_map;
pub mod profile_lines;
pub mod queueable;
pub mod registry;
pub mod support_level;

pub use atc::{ATC_TABLE_2551Q, AtcEntry, AtcRateResolution, find_atc, resolve_2551q_atc_rate};
pub use form_1601c::Form1601CDraft;
pub use form_1701q::Form1701QDraft;
pub use form_2551q::{Form2551QDraft, Schedule1Row};
pub use forms_set::{
    FormCardData, FormSetConflict, FormSetEntry, FormSetReviewStatus, FormSetSource,
    FormSuggestion, FormSuggestionSource, FormsSetReconcileResult, PerYearFormsSet,
    reconcile_forms_set_for_year,
};
#[allow(deprecated)]
// re-exporting deprecated forms_for_taxpayer / forms_for_profile for backward compat only
pub use registry::{
    FORM_REGISTRY, FilingFrequency, FormDefinition, find_form, forms_for_profile,
    forms_for_taxpayer,
};
pub use support_level::{
    FORM_CAPABILITY_REGISTRY, FormCapabilities, FormCapabilityRecord, FormSupportLevel,
    can_open_certification_draft, can_queue_for_submission, find_form_capability,
    find_form_capability_by_id, form_support_level, queue_authorized_form_type_id,
};

pub mod form_0605_xml;
pub mod form_0619e_xml;
pub mod form_0619f_xml;
pub mod form_1601c_xml;
pub mod form_1701_xml;
pub mod form_1701q_xml;
pub mod form_1702mx_xml;
pub mod form_1702rt_xml;
pub mod form_2550q_xml;
pub mod form_2551q_xml;

pub trait FormValidator {
    /// Returns a list of (field_id, error_message)
    fn validate(&self) -> Vec<(String, String)>;
}

use std::collections::BTreeMap;

/// Filing period for a tax form — replaces the ambiguous quarter/month column.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FilingPeriod {
    /// Monthly filing: month 1-12.
    Monthly(u8),
    /// Quarterly filing: quarter 1-4.
    Quarterly(u8),
    /// Annual filing.
    Annual,
    /// Open-ended (filed as needed, e.g., payment forms).
    OpenEnded(u32),
}

impl FilingPeriod {
    /// Convert to a database `period_key` string.
    pub fn to_period_key(&self) -> String {
        match self {
            Self::Monthly(m) => format!("M{m:02}"),
            Self::Quarterly(q) => format!("Q{q}"),
            Self::Annual => "A".to_string(),
            Self::OpenEnded(n) => format!("O{n}"),
        }
    }

    /// Parse from a database `period_key` string.
    pub fn from_period_key(key: &str) -> Option<Self> {
        if key == "A" {
            return Some(Self::Annual);
        }
        if key.is_empty() {
            return None;
        }
        let (prefix, rest) = key.split_at(1);
        let num: u32 = rest.parse().ok()?;
        match prefix {
            "M" if (1..=12).contains(&num) => Some(Self::Monthly(num as u8)),
            "Q" if (1..=4).contains(&num) => Some(Self::Quarterly(num as u8)),
            "O" if num > 0 => Some(Self::OpenEnded(num)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod period_tests {
    use super::FilingPeriod;

    #[test]
    fn period_key_round_trips_supported_periods() {
        for period in [
            FilingPeriod::Monthly(1),
            FilingPeriod::Monthly(12),
            FilingPeriod::Quarterly(1),
            FilingPeriod::Quarterly(4),
            FilingPeriod::Annual,
            FilingPeriod::OpenEnded(17),
        ] {
            let key = period.to_period_key();
            assert_eq!(FilingPeriod::from_period_key(&key), Some(period));
        }
    }

    #[test]
    fn period_key_parser_rejects_empty_and_out_of_range_values() {
        for key in ["", "M00", "M13", "Q0", "Q5", "O0", "X1", "QX"] {
            assert_eq!(FilingPeriod::from_period_key(key), None);
        }
    }
}

/// Unified trait for all typed BIR form implementations.
///
/// Generated forms implement this trait to provide a consistent interface
/// for form code identification, filing period, computation, validation,
/// and BIR XML export.
pub trait TypedBirForm: FormValidator {
    /// BIR form code (e.g., "2551Q", "0605").
    fn form_code(&self) -> &'static str;

    /// Versioned form type ID (e.g., "2551Qv2018", "0605v1999").
    fn form_type_id(&self) -> &'static str;

    /// Filing period for this form instance.
    fn filing_period(&self) -> FilingPeriod;

    /// Recompute all derived fields from user-entered data.
    fn recompute(&mut self);

    /// Convert to BIR field map for XML export and PDF rendering.
    fn to_bir_field_map(&self) -> BTreeMap<String, String>;

    /// Generate BIR pseudo-XML payload.
    fn to_bir_xml(&self) -> String {
        crate::bir_xml::generate_bir_xml(&self.to_bir_field_map())
    }
}

/// Status of a form draft or filed return.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum FilingStatus {
    #[default]
    Draft,
    Queued,
    #[serde(alias = "Filed")]
    Submitted,
    Confirmed,
    Paid,
}

/// Summary record returned by database list queries (no full JSON needed).
#[derive(Clone)]
pub struct FormDraftSummary {
    pub id: i64,
    pub tin: String,
    pub form_code: String,
    pub taxable_year: u16,
    pub quarter: Option<u8>,
    pub month: Option<u8>,
    pub status: FilingStatus,
    pub updated_at: String,
}

impl std::fmt::Debug for FormDraftSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormDraftSummary")
            .field("id", &self.id)
            .field("tin", &crate::logging::tin_for_log(&self.tin))
            .field("form_code", &self.form_code)
            .field("taxable_year", &self.taxable_year)
            .field("quarter", &self.quarter)
            .field("month", &self.month)
            .field("status", &self.status)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

impl FormDraftSummary {
    pub fn quarter_state(&self) -> QuarterState {
        match self.status {
            FilingStatus::Draft => QuarterState::Draft,
            FilingStatus::Queued => QuarterState::Queued,
            FilingStatus::Submitted => QuarterState::Submitted,
            FilingStatus::Confirmed => QuarterState::Confirmed,
            FilingStatus::Paid => QuarterState::Paid,
        }
    }
}

/// Per-quarter filing state for a form card on the dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuarterState {
    NotStarted,
    Draft,
    Queued,
    Submitted,
    Confirmed,
    Paid,
}

/// Aggregated filing progress for a single form in a given year.
#[derive(Debug, Clone)]
pub struct FormFilingProgress {
    pub form_code: String,
    pub taxable_year: u16,
    /// For quarterly forms: index 0 = Q1, 1 = Q2, 2 = Q3, 3 = Q4
    pub quarters: [QuarterState; 4],
    /// For monthly forms: index 0 = Jan, 11 = Dec
    pub months: [QuarterState; 12],
    /// For annual forms
    pub annual_status: QuarterState,
    /// For open-ended forms: total filed this year
    pub open_ended_count: u32,
}

impl FormFilingProgress {
    pub fn new_empty(form_code: &str, year: u16) -> Self {
        Self {
            form_code: form_code.to_string(),
            taxable_year: year,
            quarters: [
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
            ],
            months: [
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
                QuarterState::NotStarted,
            ],
            annual_status: QuarterState::NotStarted,
            open_ended_count: 0,
        }
    }

    /// How many quarters have been filed (for quarterly forms).
    pub fn filed_count(&self) -> u32 {
        self.quarters
            .iter()
            .filter(|q| {
                **q == QuarterState::Queued
                    || **q == QuarterState::Submitted
                    || **q == QuarterState::Confirmed
                    || **q == QuarterState::Paid
            })
            .count() as u32
    }

    /// Next quarter that hasn't been started yet (1-based). Returns None if all 4 submitted/confirmed.
    pub fn next_unfiled_quarter(&self) -> Option<u8> {
        self.quarters
            .iter()
            .enumerate()
            .find(|(_, s)| **s == QuarterState::NotStarted)
            .map(|(i, _)| (i + 1) as u8)
    }

    /// Next quarter that is a draft in progress (1-based).
    pub fn draft_quarter(&self) -> Option<u8> {
        self.quarters
            .iter()
            .enumerate()
            .find(|(_, s)| **s == QuarterState::Draft || **s == QuarterState::Queued)
            .map(|(i, _)| (i + 1) as u8)
    }
}

pub enum FormDraft {
    Form2551Q(Box<Form2551QDraft>),
    Form1601C(Box<Form1601CDraft>),
    Form0605(Box<form_0605::Form0605Draft>),
    Form0619E(Box<form_0619e::Form0619EDraft>),
    Form0619F(Box<form_0619f::Form0619FDraft>),
    Form1701(Box<form_1701::Form1701Draft>),
    Form1701Q(Box<form_1701q::Form1701QDraft>),
    Form1702MX(Box<form_1702mx::Form1702MXDraft>),
    Form1702RT(Box<form_1702rt::Form1702RTDraft>),
    Form2550Q(Box<form_2550q::Form2550QDraft>),
}

impl FormDraft {
    pub fn form_code(&self) -> &'static str {
        match self {
            Self::Form2551Q(_) => "2551Q",
            Self::Form1601C(_) => "1601C",
            Self::Form0605(_) => "0605",
            Self::Form0619E(_) => "0619E",
            Self::Form0619F(_) => "0619F",
            Self::Form1701(_) => "1701",
            Self::Form1701Q(_) => "1701Q",
            Self::Form1702MX(_) => "1702MX",
            Self::Form1702RT(_) => "1702RT",
            Self::Form2550Q(_) => "2550Q",
        }
    }

    pub fn status(&self) -> &FilingStatus {
        match self {
            Self::Form2551Q(f) => &f.status,
            Self::Form1601C(f) => &f.status,
            Self::Form0605(f) => &f.lifecycle.status,
            Self::Form0619E(f) => &f.lifecycle.status,
            Self::Form0619F(f) => &f.lifecycle.status,
            Self::Form1701(f) => &f.lifecycle.status,
            Self::Form1701Q(f) => &f.lifecycle.status,
            Self::Form1702MX(f) => &f.lifecycle.status,
            Self::Form1702RT(f) => &f.lifecycle.status,
            Self::Form2550Q(f) => &f.lifecycle.status,
        }
    }

    pub fn validate(&self) -> Vec<(String, String)> {
        match self {
            Self::Form2551Q(f) => f.validate(),
            Self::Form1601C(f) => f.validate(),
            Self::Form0605(f) => f.validate(),
            Self::Form0619E(f) => f.validate(),
            Self::Form0619F(f) => f.validate(),
            Self::Form1701(f) => f.validate(),
            Self::Form1701Q(f) => f.validate(),
            Self::Form1702MX(f) => f.validate(),
            Self::Form1702RT(f) => f.validate(),
            Self::Form2550Q(f) => f.validate(),
        }
    }
}

/// `true` when the form is a certificate or other document that is never
/// filed with the BIR (2307): every filing entry point — queue, submit,
/// cancel, claim, receipt, deadline — refuses it with
/// [`form_2307::NEVER_FILED_REASON`].
pub fn never_filed(form_code: &str) -> bool {
    queueable::QueueableKind::from_form_code(form_code).is_some_and(|kind| kind.never_filed())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    const FORM_PII_TYPES: &[&str] = &[
        "Form1604fDraft",
        "Form1701Draft",
        "Form1701QDraft",
        "Form2550MAdvancePaymentRow",
        "Form2550MDraft",
        "Form2200SDraft",
        "Form2550QDraft",
        "Form1601CDraft",
        "Form2551QDraft",
        "Form1702qDraft",
        "Form1702RTDraft",
        "Form1604cDraft",
        "Form1603QDraft",
        "Form1600VtScheduleRow",
        "Form1600VtDraft",
        "Form1706Draft",
        "Form1602QDraft",
        "Form1600WpScheduleRow",
        "Form1600WpDraft",
        "Form1801Draft",
        "Form0619FDraft",
        "Form2200ADraft",
        "Form1600PtScheduleRow",
        "Form1600PtDraft",
        "Form1601EqDraft",
        "Form1702MXDraft",
        "Form1800Donee",
        "Form1800Draft",
        "Form1601FqDraft",
        "Form1606Draft",
        "Form1707Party",
        "Form1707Draft",
        "Form1700Draft",
        "Form2200CDraft",
        "Form1700Employer",
        "Form1700Spouse",
        "Form1701EmployerRow",
        "Form1701ASpouse",
        "Form2307Draft",
        "Form2550QAdvanceVatRow",
        "FormDraftSummary",
        "Form1701ADraft",
        "Form2200ANDraft",
        "Form2000OTDraft",
        "Form1702ExDraft",
        "Form2000Draft",
        "Form1707ADraft",
        "Form1701Spouse",
        "Form0619EDraft",
        "Form0605Draft",
        "Form2200MDraft",
        "Form2553Draft",
        "Form1701MsSpouseInfo",
        "Form1701MsDraft",
        "Form1604eDraft",
        "Form2200TDraft",
        "Form2552Draft",
        "Form2200PDraft",
    ];

    #[test]
    fn form_pii_types_are_never_debug_printed() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/forms");
        let mut offenders = BTreeSet::new();
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for ty in FORM_PII_TYPES {
                if let Some(type_at) = source.find(&format!("struct {ty}")) {
                    let before = &source[..type_at];
                    let derive_at = before.rfind("#[derive(").unwrap_or(0);
                    let derive = &before[derive_at..];
                    if derive.contains("Debug") {
                        offenders.insert(*ty);
                    }
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "taxpayer form data types must not derive Debug: {offenders:?}"
        );
    }
}
