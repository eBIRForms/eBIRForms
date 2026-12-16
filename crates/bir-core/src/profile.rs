//! Taxpayer profile management.

use crate::naming::Tin;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum TaxpayerType {
    #[default]
    Individual,
    Corporation,
    Partnership,
    Cooperative,
    Estate,
    Trust,
}

/// Refined tax classification that drives filing behavior.
///
/// This is a refinement of `TaxpayerType` — it specifies *how* the taxpayer
/// files (which forms are required, which ATC/tax rules apply), whereas
/// `TaxpayerType` specifies *what kind* of entity they are.
///
/// For Individual taxpayers, the user picks one of:
///   - `PurelyCompensation` (salary only)
///   - `SelfEmployed` (freelancer, professional, sole proprietor)
///   - `MixedIncome` (both salary AND business)
///
/// For non-Individual types, the classification is auto-derived from the
/// `TaxpayerType` (see `TaxpayerProfile::effective_classification()`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaxClassification {
    /// Individual with only employment income — files 1700/1701 only.
    PurelyCompensation,
    /// Self-employed professional, freelancer, or sole proprietor.
    /// VAT routing is handled separately by `is_vat_registered`.
    /// 8% election is handled by `TrainLaw8PercentRule`.
    #[serde(alias = "ProfessionalOrFreelancer")]
    #[serde(alias = "SoleProprietorNonVat")]
    #[serde(alias = "SoleProprietorVat")]
    SelfEmployed,
    /// Individual with both compensation and business/professional income.
    MixedIncome,
    /// Corporation or Partnership — files 1702Q, 1702RT.
    Corporation,
    /// Tax-exempt cooperative — files 1702-EX.
    CooperativeExempt,
    /// Taxable cooperative — files 1702-RT.
    CooperativeTaxable,
    /// Mixed-income cooperative — files 1702-MX.
    CooperativeMixed,
    /// Estate or Trust — files 1701/1701Q (same as Individual).
    EstateOrTrust,
}

/// How the app authenticates to the user's mail server.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum EmailAuthMethod {
    /// Standard IMAP LOGIN with an App Password stored in the encrypted DB.
    #[default]
    AppPassword,
    /// Google OAuth2 PKCE flow — refresh tokens stored in the encrypted DB.
    ///
    /// One inbox shared across taxpayer profiles is one credential set.
    GoogleOAuth,
}

/// Canonical inbox key for matching and the `inbox_oauth_tokens` row.
pub fn normalize_inbox_email(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

/// Whether two addresses name the same mailbox for OAuth / IMAP polling.
pub fn inbox_emails_match(left: &str, right: &str) -> bool {
    let left = left.trim();
    let right = right.trim();
    !left.is_empty()
        && !right.is_empty()
        && normalize_inbox_email(left) == normalize_inbox_email(right)
}

/// Ease of Paying Taxes (EOPT) Act Taxpayer Classification Tiers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum EoptTier {
    Micro,
    Small,
    Medium,
    Large,
}

/// Optional Income Tax Elections made by the taxpayer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum IncomeTaxElection {
    /// The taxpayer chose the graduated-rate Item 13 option on 2551Q, but that
    /// form does not identify whether OSD or itemized deductions will be used.
    /// Keep the legally meaningful election without inventing a deduction
    /// method; a later income-tax return may refine it.
    GraduatedUnspecified,
    GraduatedOsd,
    GraduatedItemized,
    EightPercent,
}

/// Categories of Excise Taxes a taxpayer might be liable for.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ExciseTaxCategory {
    Alcohol,
    AutomobilesAndNonEssential,
    Mineral,
    Petroleum,
    Tobacco,
    SweetenedBeverages,
    CoalAndCoke,
}

/// Registration and operational activity status.
///
/// Separates dormant from temporarily inactive from officially closed
/// per FIND-011. Only open registration and tax-type obligations should
/// generate NIL filings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum RegistrationActivityStatus {
    /// Normal active taxpayer.
    #[default]
    Active,
    /// Dormant but operationally registered — may still need NIL filings.
    DormantOperational,
    /// Temporarily inactive — suspended operations.
    TemporarilyInactive,
    /// Officially closed with BIR — no further filing obligations.
    OfficiallyClosed,
}

/// A ledger of historical tax regime elections made by the taxpayer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxElectionHistory {
    pub taxable_year: u16,
    pub election: IncomeTaxElection,
    pub elected_at: chrono::NaiveDateTime,
    pub source_form: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaxProfileVersionStatus {
    Draft,
    /// Migrated or imported profile facts that cannot participate in filing
    /// suggestions until their effective date has been reviewed explicitly.
    NeedsReview,
    Confirmed,
    Archived,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ComplianceSourceMode {
    TemporalSuggestion,
    #[default]
    CorVersioned,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaxProfileVersionSource {
    ManualCor,
    OcrCor,
    UserOverride,
    MigrationBackfill,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegisteredTaxType {
    IncomeTax,
    ValueAddedTax,
    PercentageTax,
    RegistrationFee,
    WithholdingExpanded,
    WithholdingCompensation,
    WithholdingFinal,
    /// VAT and other percentage taxes withheld and remitted on Form 1600.
    /// This is distinct from withholding on employee compensation.
    WithholdingVatAndPercentage,
    ExciseTax,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum VatRegistrationTextClassification {
    VatRegistered,
    NonVat,
    Unknown,
}

/// Classifies explicit VAT-registration language without treating the `VAT`
/// token inside `NON-VAT` as positive evidence.
pub fn classify_vat_registration_text(text: &str) -> VatRegistrationTextClassification {
    let normalized = text
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_uppercase()
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let tokens = normalized.split_whitespace().collect::<Vec<_>>();
    let contains_tokens =
        |needle: &[&str]| tokens.windows(needle.len()).any(|window| window == needle);
    let is_explicitly_non_vat = tokens.contains(&"NONVAT")
        || contains_tokens(&["NON", "VAT"])
        || contains_tokens(&["NOT", "VAT", "REGISTERED"])
        || contains_tokens(&["NOT", "A", "VAT", "REGISTERED"])
        || contains_tokens(&["NOT", "REGISTERED", "FOR", "VAT"])
        || contains_tokens(&["NO", "VAT", "REGISTRATION"])
        || contains_tokens(&["VAT", "REGISTRATION", "NO"]);
    if is_explicitly_non_vat {
        return VatRegistrationTextClassification::NonVat;
    }

    if normalized.contains("VAT REGISTERED")
        || normalized.contains("REGISTERED FOR VAT")
        || normalized.contains("VALUE ADDED TAX REGISTERED")
    {
        VatRegistrationTextClassification::VatRegistered
    } else {
        VatRegistrationTextClassification::Unknown
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CorRegistrationFacts {
    #[serde(default)]
    pub tin: Option<String>,
    #[serde(default)]
    pub registration_date: Option<NaiveDate>,
    #[serde(default)]
    pub registered_name: String,
    #[serde(default)]
    pub trade_name: Option<String>,
    #[serde(default)]
    pub registered_address: String,
    #[serde(default)]
    pub rdo_code: String,
    #[serde(default)]
    pub line_of_business_code: Option<String>,
    #[serde(default)]
    pub line_of_business_description: String,
}
impl_pii_format!(
    CorRegistrationFacts,
    tin,
    registered_name,
    trade_name,
    registered_address,
    line_of_business_description
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorDocumentRef {
    pub id: String,
    pub file_name: String,
    pub stored_path: String,
    #[serde(default)]
    pub uploaded_at: Option<NaiveDateTime>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub document_type: Option<String>,
    #[serde(default)]
    pub extracted_form_codes: Vec<String>,
    #[serde(default)]
    pub ocr_text: Option<String>,
    #[serde(default)]
    pub ocr_confidence: Option<f32>,
    #[serde(default)]
    pub field_bboxes: std::collections::HashMap<String, [u16; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ManualObligationOverrideAction {
    Include,
    Exclude,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManualObligationOverride {
    pub form_code: String,
    pub action: ManualObligationOverrideAction,
    pub reason: String,
    #[serde(default)]
    pub source_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileDeadlineOverride {
    pub id: String,
    pub title: String,
    pub source_reference: String,
    pub affected_form_codes: Vec<String>,
    pub original_deadline: NaiveDate,
    pub adjusted_deadline: NaiveDate,
    #[serde(default)]
    pub reason: Option<String>,
}

/// Effective-dated COR/manual profile configuration.
///
/// The flat `TaxpayerProfile` fields are kept for compatibility and form
/// prefills. Dashboard compliance resolves through confirmed versions first.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxProfileVersion {
    pub id: String,
    pub label: String,
    pub status: TaxProfileVersionStatus,
    pub source: TaxProfileVersionSource,
    #[serde(default)]
    pub effective_from: Option<NaiveDate>,
    #[serde(default)]
    pub effective_until: Option<NaiveDate>,
    #[serde(default)]
    pub needs_effective_date_review: bool,
    pub cor: CorRegistrationFacts,
    #[serde(default)]
    pub registered_tax_types: Vec<RegisteredTaxType>,
    pub taxpayer_type: TaxpayerType,
    #[serde(default)]
    pub tax_classification: Option<TaxClassification>,
    #[serde(default)]
    pub eopt_tier: Option<EoptTier>,
    #[serde(default)]
    pub is_vat_registered: bool,
    #[serde(default)]
    pub is_gpp_partner: bool,
    #[serde(default)]
    pub withholds_compensation: bool,
    #[serde(default)]
    pub withholds_expanded: bool,
    #[serde(default)]
    pub withholds_final: bool,
    #[serde(default)]
    pub is_top_withholding_agent: bool,
    #[serde(default)]
    pub is_government_withholding_entity: bool,
    #[serde(default)]
    pub excise_tax_categories: Vec<ExciseTaxCategory>,
    #[serde(default)]
    pub registration_activity_status: RegistrationActivityStatus,
    #[serde(default)]
    pub evidence: Vec<CorDocumentRef>,
    #[serde(default)]
    pub obligation_overrides: Vec<ManualObligationOverride>,
    #[serde(default)]
    pub deadline_overrides: Vec<ProfileDeadlineOverride>,
}

/// Exact timeline change that will occur when a newer profile version is
/// confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxProfileVersionAutoCloseConsequence {
    pub version_id: String,
    pub version_label: String,
    pub effective_from: Option<NaiveDate>,
    pub effective_until: NaiveDate,
}

/// Immutable confirmation plan used to disclose and then apply a profile
/// timeline change without letting the warning drift from the mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxProfileVersionConfirmationPlan {
    pub version_id: String,
    pub version_label: String,
    pub effective_from: NaiveDate,
    pub auto_close_consequences: Vec<TaxProfileVersionAutoCloseConsequence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaxProfileResolutionIssueKind {
    UndatedConfirmedVersion,
    InvalidEffectiveRange,
    OverlappingConfirmedVersions,
    NoEffectiveVersionForPeriod,
    AmbiguousEffectiveVersionsForPeriod,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaxProfileResolutionIssue {
    pub kind: TaxProfileResolutionIssueKind,
    pub version_ids: Vec<String>,
    pub message: String,
}

/// Confirmed, unambiguous profile segments that apply to one taxable year.
///
/// Confirmed versions without an effective start date and overlapping
/// timelines are reported and excluded instead of being guessed into the
/// year.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedTaxProfileForYear {
    pub taxable_year: u16,
    pub effective_segments: Vec<TaxProfileVersion>,
    pub issues: Vec<TaxProfileResolutionIssue>,
}

impl ResolvedTaxProfileForYear {
    pub fn has_blocking_issues(&self) -> bool {
        !self.issues.is_empty()
    }
}

/// The first fact a taxable year lacks before its income-tax election can
/// be recorded ([`TaxpayerProfile::eligible_for_income_tax_election_in_year`]).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IncomeTaxElectionGap {
    /// The year's income type is self-employed or mixed income.
    Ready,
    /// The taxpayer is not an individual.
    NotIndividual,
    /// An individual, but the year's income type is not business income
    /// (purely compensation, or not set).
    NotBusinessIncome,
}

/// What a screen needs to say before it offers the annual income-tax
/// election for one taxable year.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IncomeTaxElectionReadiness {
    pub taxable_year: u16,
    pub gap: IncomeTaxElectionGap,
    pub taxpayer_type: Option<TaxpayerType>,
    /// The year's income type, when it is set.
    pub classification: Option<TaxClassification>,
    /// Kept for the screens that read it; the year facts hold no start date
    /// for the income type, so always `None`.
    pub since: Option<NaiveDate>,
    /// Kept for the screens that read it; any date may be confirmed, so
    /// always `None`.
    pub new_registration_after: Option<NaiveDate>,
    /// Kept for the screens that read it; always empty.
    pub issues: Vec<String>,
}

impl IncomeTaxElectionReadiness {
    pub fn is_ready(&self) -> bool {
        self.gap == IncomeTaxElectionGap::Ready
    }
}

/// One confirmed profile segment resolved for an exact filing period.
///
/// Forms must consume this result instead of the compatibility fields on
/// [`TaxpayerProfile`]. A period with no complete segment, multiple segments,
/// or any unresolved timeline issue deliberately has no effective segment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedTaxProfileForPeriod {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub effective_segment: Option<TaxProfileVersion>,
    pub issues: Vec<TaxProfileResolutionIssue>,
}

impl ResolvedTaxProfileForPeriod {
    pub fn has_blocking_issues(&self) -> bool {
        self.effective_segment.is_none() || !self.issues.is_empty()
    }
}

fn deserialize_copy<'de, D>(deserializer: D) -> Result<Option<bir_submit::TinCopy>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|value| bir_submit::TinCopy::parse_wire(&value)))
}

/// Taxpayer profile stored in encrypted SQLite.
#[derive(Clone, Serialize, Deserialize)]
pub struct TaxpayerProfile {
    pub id: Option<i64>,
    pub full_name: String,
    pub tin: Tin,
    pub rdo_code: String,
    pub line_of_business: String,
    pub registered_address: String,
    pub zip_code: String,
    pub phone: String,
    pub email: String,
    /// The TIN's Buwiz address the account has given for this profile's row
    /// (`<root>@buwiz.com`): the BIR's confirmations arrive there. Written only
    /// by the account sync, never edited on this device, never part of the
    /// profile's own email; `None` while the account carries none for the row.
    #[serde(default)]
    pub confirmation_email: Option<String>,
    /// The account row's copy state for the BIR confirmations, masked hints
    /// only. Written only by the account sync; `None` where the row omits it.
    #[serde(default, deserialize_with = "deserialize_copy")]
    pub copy: Option<bir_submit::TinCopy>,
    pub default_form_type: String,
    #[serde(default)]
    pub taxpayer_type: TaxpayerType,
    #[serde(default)]
    pub is_vat_registered: bool,
    #[serde(default)]
    pub business_start_date: Option<NaiveDate>,
    #[serde(default)]
    pub birth_date: Option<NaiveDate>,

    /// Refined classification that drives form applicability and ATC rules.
    /// Optional — existing profiles default to None until the user configures it.
    #[serde(default)]
    pub tax_classification: Option<TaxClassification>,

    /// Ease of Paying Taxes (EOPT) Act Tier (Micro, Small, Medium, Large)
    #[serde(default)]
    pub eopt_tier: Option<EoptTier>,

    /// Special Entity Flags
    #[serde(default)]
    pub is_bmbe: bool,
    #[serde(default)]
    pub is_gpp_partner: bool,
    #[serde(default)]
    pub is_create_msme: bool,
    #[serde(default)]
    pub is_expanded_withholding_agent: bool,

    /// Array of Alphanumeric Tax Codes mapping to the taxpayer's business activities.
    #[serde(default)]
    pub atc_codes: Vec<String>,

    /// Excise tax categories the taxpayer is liable for.
    #[serde(default)]
    pub excise_tax_categories: Vec<ExciseTaxCategory>,

    /// Historical ledger of tax regime elections (OSD vs Itemized vs 8%).
    #[serde(default)]
    pub tax_elections: Vec<TaxElectionHistory>,

    /// Soft delete flag. If true, the profile is archived and can be exported/hard-deleted.
    #[serde(default)]
    pub is_archived: bool,

    /// Profile specific 4-digit PIN hash
    #[serde(default)]
    pub profile_pin_hash: Option<String>,

    /// Profile specific TOTP secret for Authenticator apps
    #[serde(default)]
    pub totp_secret: Option<String>,

    // Email Tracking Settings
    /// Master toggle — whether automatic BIR receipt checking is enabled.
    #[serde(default)]
    pub email_tracking_enabled: bool,
    /// Which authentication method to use (App Password or Google OAuth2).
    #[serde(default)]
    pub email_auth_method: EmailAuthMethod,
    /// Email address used for IMAP login (defaults to profile email if None).
    #[serde(default)]
    pub imap_email: Option<String>,
    /// IMAP server hostname (only needed for App Password mode; defaults to imap.gmail.com).
    #[serde(default)]
    pub imap_host: Option<String>,
    /// IMAP SSL/TLS-on-connect port (only needed for App Password mode; defaults to 993).
    #[serde(default)]
    pub imap_port: Option<u16>,

    /// Toggle to enable/disable test OS notifications every minute.
    #[serde(default)]
    pub test_notification_enabled: bool,

    /// Securely stored App Password (encrypted inside DB)
    #[serde(default)]
    pub imap_app_password: Option<String>,

    /// Random per-install identifier of the current mailbox/host/port/password tuple.
    /// It contains no password material and never leaves the device.
    #[serde(default)]
    pub imap_app_password_credential_id: Option<String>,

    /// The credential identifier Verify last proved. It is compared with the current
    /// random credential identifier; a stale value after any later Save simply does not match.
    #[serde(default)]
    pub imap_app_password_verified_key: Option<String>,

    /// RFC 3339 time when that exact credential was verified.
    #[serde(default)]
    pub imap_app_password_verified_at: Option<String>,

    /// Securely stored OAuth Access Token (encrypted inside DB)
    #[serde(default)]
    pub oauth_access_token: Option<String>,

    /// Securely stored OAuth Refresh Token (encrypted inside DB)
    #[serde(default)]
    pub oauth_refresh_token: Option<String>,

    /// Whether the taxpayer has employees (determines withholding form applicability:
    /// 1601C, 1601E, 1601F, 1602, 1603, 1604CF, 1604E).
    #[serde(default)]
    pub has_employees: bool,

    /// Whether the taxpayer is dormant/no operations (triggers NIL filing for all required forms)
    #[serde(default)]
    pub is_dormant: bool,

    /// Whether a PurelyCompensation earner has exactly one employer (triggers Substituted Filing)
    #[serde(default)]
    pub has_single_employer: bool,

    // ── Granular Withholding Triggers (FIND-009) ──
    /// Withholds compensation taxes from employee salaries.
    #[serde(default)]
    pub withholds_compensation: bool,

    /// Withholds expanded taxes from payments to contractors/suppliers.
    #[serde(default)]
    pub withholds_expanded: bool,

    /// Withholds final taxes on passive income (interest, dividends, etc).
    #[serde(default)]
    pub withholds_final: bool,

    /// Top withholding agent designated by BIR.
    #[serde(default)]
    pub is_top_withholding_agent: bool,

    /// Government entity required to withhold.
    #[serde(default)]
    pub is_government_withholding_entity: bool,

    // ── Registration Activity Status (FIND-011) ──
    /// The taxpayer's current registration/operational status.
    #[serde(default)]
    pub registration_activity_status: RegistrationActivityStatus,

    /// Effective-dated COR/manual profile configuration ledger.
    #[serde(default)]
    pub profile_versions: Vec<TaxProfileVersion>,

    /// Selects whether compliance uses the flat profile/TTCE projection or the
    /// confirmed COR/manual version ledger.
    #[serde(default)]
    pub compliance_source_mode: ComplianceSourceMode,

    /// Per-year Forms Set. SKIP serialization since it is stored in a separate DB table.
    #[serde(skip, default)]
    pub per_year_forms: std::collections::BTreeMap<u16, crate::forms::PerYearFormsSet>,
}

impl std::fmt::Debug for TaxpayerProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Debug output is a logging choke point: it must never become a way to
        // print the taxpayer's identity or credentials. Operational flags stay
        // visible; free-text identity fields and secrets do not.
        f.debug_struct("TaxpayerProfile")
            .field("id", &self.id)
            .field("full_name", &"•••")
            .field("tin", &"•••")
            .field("rdo_code", &self.rdo_code)
            .field("line_of_business", &"•••")
            .field("registered_address", &"•••")
            .field("zip_code", &"•••")
            .field("phone", &"•••")
            .field("email", &"•••")
            .field("default_form_type", &self.default_form_type)
            .field("taxpayer_type", &self.taxpayer_type)
            .field("is_vat_registered", &self.is_vat_registered)
            .field("tax_classification", &self.tax_classification)
            .field("eopt_tier", &self.eopt_tier)
            .field(
                "registration_activity_status",
                &self.registration_activity_status,
            )
            .field("compliance_source_mode", &self.compliance_source_mode)
            .finish_non_exhaustive()
    }
}

/// The TIN root a Buwiz confirmation address belongs to. The account's lent
/// addresses are exactly nine digits at `buwiz.com`; anything else is an
/// ordinary typed address, never a row-owned one.
pub(crate) fn buwiz_lent_root(address: &str) -> Option<&str> {
    let (root, domain) = address.trim().split_once('@')?;
    (root.len() == 9
        && root.bytes().all(|byte| byte.is_ascii_digit())
        && domain.eq_ignore_ascii_case("buwiz.com"))
    .then_some(root)
}

impl TaxpayerProfile {
    fn lent_confirmation_email(&self) -> Option<&str> {
        let full = self.tin.full();
        let root = full.get(..9)?;
        self.confirmation_email
            .as_deref()
            .map(str::trim)
            .filter(|address| buwiz_lent_root(address) == Some(root))
    }

    /// The confirmation email a return carries: the TIN's Buwiz address while
    /// the account gives one for this profile's row, else the profile's own
    /// email. A stored address for any other TIN root is stale and never
    /// substitutes for the person's own email. The one decision every form
    /// writer shares.
    pub fn confirmation_email(&self) -> &str {
        self.lent_confirmation_email().unwrap_or(self.email.trim())
    }

    /// Re-resolve a return's confirmation email when it is queued. An
    /// unedited drafted Buwiz address was profile-derived, so it follows the
    /// row — the row's own current address while one is stored, the profile's
    /// own email once the row stops or the address belongs to another TIN
    /// root. `edited_on_return` is the return's own profile-box provenance:
    /// a value in its edited email box is the person's and is never
    /// overwritten, even when it is a nine-digit `buwiz.com` address.
    pub fn reresolve_confirmation_email(&self, drafted: &str, edited_on_return: bool) -> String {
        if !edited_on_return && buwiz_lent_root(drafted).is_some() {
            self.confirmation_email().to_owned()
        } else {
            drafted.to_owned()
        }
    }

    pub fn forms_set_for_year(&self, year: u16) -> Option<&crate::forms::PerYearFormsSet> {
        self.per_year_forms.get(&year)
    }

    /// Returns the closest earlier year with at least one active form, but only
    /// when the destination year has not been configured yet.
    pub fn closest_prior_forms_year(&self, year: u16) -> Option<u16> {
        if self
            .per_year_forms
            .get(&year)
            .is_some_and(|set| !set.entries.is_empty())
        {
            return None;
        }

        self.per_year_forms
            .range(..year)
            .rev()
            .find_map(|(prior_year, set)| {
                set.entries
                    .iter()
                    .any(crate::forms::FormSetEntry::is_filing_active)
                    .then_some(*prior_year)
            })
    }

    /// Returns active codes from the stored Forms Set only.
    ///
    /// An unconfigured year fails closed with an empty list; callers that need
    /// suggestions must explicitly reconcile and persist a Forms Set first.
    pub fn active_form_codes_for_year(&self, year: u16) -> Vec<String> {
        use std::collections::BTreeSet;

        self.per_year_forms
            .get(&year)
            .into_iter()
            .flat_map(|set| set.entries.iter())
            .filter(|entry| entry.is_filing_active())
            .map(|entry| crate::forms::registry::canonical_form_code(&entry.form_code))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Returns the effective TaxClassification for the rule engine.
    ///
    /// For Individual taxpayers, this returns the user-selected classification.
    /// For non-Individual types, it auto-derives from the TaxpayerType.
    pub fn effective_classification(&self) -> Option<TaxClassification> {
        match self.taxpayer_type {
            TaxpayerType::Individual => self.tax_classification.clone(),
            TaxpayerType::Corporation | TaxpayerType::Partnership => {
                Some(TaxClassification::Corporation)
            }
            TaxpayerType::Cooperative => {
                // Use user-specified coop sub-type, or default to Taxable
                match self.tax_classification {
                    Some(ref c)
                        if matches!(
                            c,
                            TaxClassification::CooperativeExempt
                                | TaxClassification::CooperativeTaxable
                                | TaxClassification::CooperativeMixed
                        ) =>
                    {
                        Some(c.clone())
                    }
                    _ => Some(TaxClassification::CooperativeTaxable),
                }
            }
            TaxpayerType::Estate | TaxpayerType::Trust => Some(TaxClassification::EstateOrTrust),
        }
    }

    /// Returns true if the 8% flat rate election is active for the given taxable year.
    /// Checks the historical `tax_elections` ledger (populated by migration v4 for old profiles).
    pub fn has_8_percent_election(&self, year: u16) -> bool {
        self.tax_elections.iter().any(|h| {
            h.taxable_year == year && matches!(h.election, IncomeTaxElection::EightPercent)
        })
    }

    /// The recorded income-tax election for a taxable year, if any.
    pub fn income_tax_election_for_year(&self, year: u16) -> Option<IncomeTaxElection> {
        self.tax_elections
            .iter()
            .find(|history| history.taxable_year == year)
            .map(|history| history.election.clone())
    }

    /// Whether the taxpayer may manage an annual income-tax election
    /// (8% flat rate, graduated + OSD, …) for the given taxable year: an
    /// Individual whose income type is Self-Employed or Mixed Income. The
    /// income type is a per-year fact, so call this on the year's profile
    /// ([`crate::db::Database::get_profile_for_year`]).
    pub fn eligible_for_income_tax_election_in_year(&self, _year: u16) -> bool {
        self.taxpayer_type == TaxpayerType::Individual
            && matches!(
                self.tax_classification,
                Some(TaxClassification::SelfEmployed) | Some(TaxClassification::MixedIncome)
            )
    }

    /// Why [`Self::eligible_for_income_tax_election_in_year`] answers as it
    /// does, for a screen that must not offer an election it would refuse.
    /// `gap` is [`IncomeTaxElectionGap::Ready`] exactly when the year is
    /// eligible; otherwise it names the missing fact. Read-only.
    pub fn income_tax_election_readiness(&self, year: u16) -> IncomeTaxElectionReadiness {
        let gap = if self.eligible_for_income_tax_election_in_year(year) {
            IncomeTaxElectionGap::Ready
        } else if self.taxpayer_type != TaxpayerType::Individual {
            IncomeTaxElectionGap::NotIndividual
        } else {
            IncomeTaxElectionGap::NotBusinessIncome
        };
        IncomeTaxElectionReadiness {
            taxable_year: year,
            gap,
            taxpayer_type: Some(self.taxpayer_type.clone()),
            classification: self.tax_classification.clone(),
            since: None,
            new_registration_after: None,
            issues: Vec::new(),
        }
    }

    /// Returns true if email tracking is active.
    pub fn is_email_tracking_active(&self) -> bool {
        self.email_tracking_enabled
    }

    /// Mailbox used for BIR confirmation tracking, if one is configured.
    ///
    /// Prefers a non-empty IMAP login, then the profile email. Empty values
    /// are treated as unknown rather than invented.
    pub fn tracking_mailbox(&self) -> Option<&str> {
        let imap = self
            .imap_email
            .as_deref()
            .map(str::trim)
            .filter(|email| !email.is_empty());
        imap.or_else(|| {
            let email = self.email.trim();
            if email.is_empty() { None } else { Some(email) }
        })
    }

    /// Inbox used for IMAP / Gmail OAuth login.
    ///
    /// Several taxpayer profiles can share one mailbox. Tokens and polling
    /// key off this address (`imap_email`, else the taxpayer `email`), not
    /// the profile list order.
    pub fn inbox_email(&self) -> &str {
        self.tracking_mailbox().unwrap_or("")
    }

    /// Whether this profile currently holds a refresh token the poller can try.
    ///
    /// An empty string is treated as disconnected. A non-empty value can still
    /// be revoked at Google; reconnect must replace it rather than keep it.
    pub fn has_usable_oauth_refresh(&self) -> bool {
        self.oauth_refresh_token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty())
    }

    /// A fingerprint-free identifier of the current app-password credential tuple. The id is random;
    /// the database save rotates it when mailbox, host, port or password changes.
    pub fn imap_app_password_credential_key(&self) -> Option<String> {
        if self.email_auth_method != EmailAuthMethod::AppPassword {
            return None;
        }
        self.imap_app_password
            .as_deref()
            .filter(|password| !password.is_empty())?;
        if normalize_inbox_email(self.inbox_email()).is_empty() {
            return None;
        }
        self.imap_app_password_credential_id.clone()
    }

    /// Ensure this profile has a random credential identifier. Used when a profile is first saved
    /// and by tests that exercise the credential before persistence.
    pub fn ensure_imap_app_password_credential_key(&mut self) -> Option<String> {
        if self.email_auth_method != EmailAuthMethod::AppPassword
            || self
                .imap_app_password
                .as_deref()
                .is_none_or(|password| password.is_empty())
            || normalize_inbox_email(self.inbox_email()).is_empty()
        {
            self.imap_app_password_credential_id = None;
            self.imap_app_password_verified_key = None;
            self.imap_app_password_verified_at = None;
            return None;
        }
        if self.imap_app_password_credential_id.is_none() {
            self.imap_app_password_credential_id = Some(uuid::Uuid::new_v4().to_string());
        }
        self.imap_app_password_credential_id.clone()
    }

    pub(crate) fn imap_app_password_tuple_matches(&self, other: &Self) -> bool {
        let tuple = |profile: &Self| {
            (
                normalize_inbox_email(profile.inbox_email()),
                profile
                    .imap_host
                    .as_deref()
                    .unwrap_or("imap.gmail.com")
                    .trim()
                    .to_ascii_lowercase(),
                profile.imap_port.unwrap_or(993),
                profile.imap_app_password.clone(),
                profile.email_auth_method.clone(),
            )
        };
        tuple(self) == tuple(other)
    }

    /// Rotate the random credential id when the credential tuple changed. Verification of the
    /// old tuple never carries onto the replacement.
    pub(crate) fn sync_imap_app_password_credential_identity(&mut self, existing: Option<&Self>) {
        if self.email_auth_method != EmailAuthMethod::AppPassword
            || self
                .imap_app_password
                .as_deref()
                .is_none_or(|password| password.is_empty())
            || normalize_inbox_email(self.inbox_email()).is_empty()
        {
            self.imap_app_password_credential_id = None;
            self.imap_app_password_verified_key = None;
            self.imap_app_password_verified_at = None;
            return;
        }
        if let Some(existing) =
            existing.filter(|existing| self.imap_app_password_tuple_matches(existing))
        {
            if self.imap_app_password_credential_id.is_none() {
                self.imap_app_password_credential_id
                    .clone_from(&existing.imap_app_password_credential_id);
            }
            self.ensure_imap_app_password_credential_key();
            return;
        }
        if existing.is_some() {
            self.imap_app_password_credential_id = Some(uuid::Uuid::new_v4().to_string());
            self.imap_app_password_verified_key = None;
            self.imap_app_password_verified_at = None;
        } else {
            self.ensure_imap_app_password_credential_key();
        }
    }

    /// Whether the current app-password credential is the exact one Verify proved.
    pub fn has_verified_imap_app_password(&self) -> bool {
        let current = self.imap_app_password_credential_key();
        current.is_some() && current == self.imap_app_password_verified_key
    }

    /// Mark the credential fingerprint `key` verified now, when it still is this profile's current one.
    pub fn mark_imap_app_password_verified(
        &mut self,
        key: &str,
        at: chrono::DateTime<chrono::Utc>,
    ) -> bool {
        if self.imap_app_password_credential_key().as_deref() == Some(key) {
            self.imap_app_password_verified_key = Some(key.to_string());
            self.imap_app_password_verified_at = Some(at.to_rfc3339());
            return true;
        }
        false
    }

    /// Returns BIR form codes applicable to this taxpayer.
    ///
    /// This resolves the taxpayer's dynamic forms list based on tax
    /// classification, VAT status, and employee status.
    ///
    /// Uses the current year. Prefer `applicable_forms_for_year(year)` when
    /// the target year is known.
    pub fn applicable_forms(&self) -> Vec<String> {
        crate::integration::applicable_forms_for_profile(self)
    }

    /// Returns BIR form codes applicable to this taxpayer for a specific year.
    pub fn applicable_forms_for_year(&self, year: u16) -> Vec<String> {
        crate::integration::applicable_forms_for_profile_and_year(self, year)
    }

    pub fn ensure_profile_version_ledger(&mut self) {
        if self.profile_versions.is_empty() {
            self.profile_versions
                .push(TaxProfileVersion::from_profile_backfill(self));
        }
        self.normalize_profile_version_review_statuses();
    }

    /// Normalize legacy undated migration backfills into an explicit
    /// fail-closed review state.
    ///
    /// Early profile-ledger builds serialized these records as `Confirmed`
    /// while also setting `needs_effective_date_review`. The status is the
    /// authority used by obligation resolution, so the boolean alone was not
    /// sufficient to keep the record out of confirmed-profile UI and APIs.
    pub(crate) fn normalize_profile_version_review_statuses(&mut self) -> bool {
        let mut changed = false;
        for version in &mut self.profile_versions {
            if version.source == TaxProfileVersionSource::MigrationBackfill
                && version.effective_from.is_none()
                && version.status != TaxProfileVersionStatus::Archived
            {
                if version.status != TaxProfileVersionStatus::NeedsReview {
                    version.status = TaxProfileVersionStatus::NeedsReview;
                    changed = true;
                }
                if !version.needs_effective_date_review {
                    version.needs_effective_date_review = true;
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn compliance_mode(&self) -> ComplianceSourceMode {
        self.compliance_source_mode.clone()
    }

    pub fn confirmed_profile_versions(&self) -> Vec<TaxProfileVersion> {
        let mut versions: Vec<_> = self
            .profile_versions
            .iter()
            .filter(|version| version.status == TaxProfileVersionStatus::Confirmed)
            .cloned()
            .collect();

        versions.sort_by(|a, b| {
            a.effective_from
                .cmp(&b.effective_from)
                .then(a.id.cmp(&b.id))
        });
        versions
    }

    pub fn active_profile_versions_for_period(
        &self,
        period_start: NaiveDate,
        period_end: NaiveDate,
    ) -> Vec<TaxProfileVersion> {
        let versions = self
            .confirmed_profile_versions()
            .into_iter()
            .filter(|version| version.overlaps_period(period_start, period_end))
            .collect::<Vec<_>>();

        if versions.windows(2).any(|pair| {
            pair[0]
                .effective_until
                .is_none_or(|end| end >= pair[1].effective_from.unwrap_or(period_start))
        }) {
            Vec::new()
        } else {
            versions
        }
    }

    pub fn active_profile_versions_for_year(&self, year: u16) -> Vec<TaxProfileVersion> {
        self.resolve_tax_profile_for_year(year).effective_segments
    }

    pub fn resolve_tax_profile_for_year(&self, year: u16) -> ResolvedTaxProfileForYear {
        let year_start = NaiveDate::from_ymd_opt(i32::from(year), 1, 1)
            .expect("u16 taxable year is representable by chrono");
        let year_end = NaiveDate::from_ymd_opt(i32::from(year), 12, 31)
            .expect("u16 taxable year is representable by chrono");
        let mut issues = Vec::new();
        let mut segments = Vec::new();

        for version in self.confirmed_profile_versions() {
            let Some(effective_from) = version.effective_from else {
                issues.push(TaxProfileResolutionIssue {
                    kind: TaxProfileResolutionIssueKind::UndatedConfirmedVersion,
                    version_ids: vec![version.id.clone()],
                    message: format!(
                        "Confirmed profile version '{}' needs an effective start date",
                        version.label
                    ),
                });
                continue;
            };
            if version
                .effective_until
                .is_some_and(|effective_until| effective_until < effective_from)
            {
                issues.push(TaxProfileResolutionIssue {
                    kind: TaxProfileResolutionIssueKind::InvalidEffectiveRange,
                    version_ids: vec![version.id.clone()],
                    message: format!(
                        "Confirmed profile version '{}' ends before it starts",
                        version.label
                    ),
                });
                continue;
            }
            if effective_from <= year_end
                && version
                    .effective_until
                    .is_none_or(|effective_until| effective_until >= year_start)
            {
                segments.push(version);
            }
        }

        segments.sort_by(|left, right| {
            left.effective_from
                .cmp(&right.effective_from)
                .then(left.id.cmp(&right.id))
        });
        let mut overlapping_ids = BTreeSet::new();
        for pair in segments.windows(2) {
            let previous = &pair[0];
            let next = &pair[1];
            let next_start = next
                .effective_from
                .expect("dated versions are required before sorting");
            if previous
                .effective_until
                .is_none_or(|previous_end| previous_end >= next_start)
            {
                overlapping_ids.insert(previous.id.clone());
                overlapping_ids.insert(next.id.clone());
                issues.push(TaxProfileResolutionIssue {
                    kind: TaxProfileResolutionIssueKind::OverlappingConfirmedVersions,
                    version_ids: vec![previous.id.clone(), next.id.clone()],
                    message: format!(
                        "Confirmed profile versions '{}' and '{}' overlap",
                        previous.label, next.label
                    ),
                });
            }
        }
        segments.retain(|version| !overlapping_ids.contains(&version.id));

        ResolvedTaxProfileForYear {
            taxable_year: year,
            effective_segments: segments,
            issues,
        }
    }

    /// Resolve exactly one confirmed profile version for a filing period.
    ///
    /// The yearly resolver remains the timeline authority. This narrower
    /// resolver combines every calendar year touched by a fiscal period and
    /// then requires one stored, confirmed version to cover the entire period.
    /// Synthetic flat-profile fallbacks are intentionally excluded.
    pub fn resolve_tax_profile_for_period(
        &self,
        period_start: NaiveDate,
        period_end: NaiveDate,
    ) -> ResolvedTaxProfileForPeriod {
        let mut issues = Vec::new();
        let mut segments = Vec::new();
        let stored_confirmed_ids = self
            .profile_versions
            .iter()
            .filter(|version| version.status == TaxProfileVersionStatus::Confirmed)
            .map(|version| version.id.as_str())
            .collect::<BTreeSet<_>>();

        if period_start <= period_end {
            for calendar_year in period_start.year()..=period_end.year() {
                let Ok(year) = u16::try_from(calendar_year) else {
                    continue;
                };
                let resolved = self.resolve_tax_profile_for_year(year);
                for issue in resolved.issues {
                    let applies_to_period = match issue.kind {
                        TaxProfileResolutionIssueKind::OverlappingConfirmedVersions => {
                            issue.version_ids.iter().all(|version_id| {
                                self.profile_versions
                                    .iter()
                                    .find(|version| version.id == *version_id)
                                    .is_some_and(|version| {
                                        version.overlaps_period(period_start, period_end)
                                    })
                            })
                        }
                        _ => true,
                    };
                    if applies_to_period && !issues.contains(&issue) {
                        issues.push(issue);
                    }
                }
            }
        }

        for segment in self.profile_versions.iter().filter(|version| {
            stored_confirmed_ids.contains(version.id.as_str())
                && version.overlaps_period(period_start, period_end)
        }) {
            if !segments
                .iter()
                .any(|existing: &TaxProfileVersion| existing.id == segment.id)
            {
                segments.push(segment.clone());
            }
        }

        segments.sort_by(|left, right| {
            left.effective_from
                .cmp(&right.effective_from)
                .then(left.id.cmp(&right.id))
        });

        let covering_segments = segments
            .iter()
            .filter(|version| {
                version
                    .effective_from
                    .is_some_and(|start| start <= period_start)
                    && version.effective_until.is_none_or(|end| end >= period_end)
            })
            .cloned()
            .collect::<Vec<_>>();

        if segments.len() > 1 || covering_segments.len() > 1 {
            issues.push(TaxProfileResolutionIssue {
                kind: TaxProfileResolutionIssueKind::AmbiguousEffectiveVersionsForPeriod,
                version_ids: segments.iter().map(|version| version.id.clone()).collect(),
                message: format!(
                    "Multiple confirmed taxpayer-profile versions touch the filing period {period_start} through {period_end}"
                ),
            });
        } else if covering_segments.is_empty() {
            issues.push(TaxProfileResolutionIssue {
                kind: TaxProfileResolutionIssueKind::NoEffectiveVersionForPeriod,
                version_ids: segments.iter().map(|version| version.id.clone()).collect(),
                message: format!(
                    "No confirmed taxpayer-profile version covers the complete filing period {period_start} through {period_end}"
                ),
            });
        }

        let effective_segment = if issues.is_empty() && covering_segments.len() == 1 {
            covering_segments.into_iter().next()
        } else {
            None
        };

        ResolvedTaxProfileForPeriod {
            period_start,
            period_end,
            effective_segment,
            issues,
        }
    }

    pub fn current_cor_version(&self, as_of_year: u16) -> Option<TaxProfileVersion> {
        self.active_profile_versions_for_year(as_of_year)
            .into_iter()
            .rfind(|version| version.source != TaxProfileVersionSource::MigrationBackfill)
    }

    pub fn preview_obligations_for_year(
        &self,
        year: u16,
    ) -> crate::integration::ResolvedProfileObligations {
        crate::integration::resolve_profile_obligations_for_year(self, year)
    }

    pub fn profile_version_confirmation_plan(
        &self,
        version_id: &str,
        effective_from: NaiveDate,
    ) -> Option<TaxProfileVersionConfirmationPlan> {
        let version = self
            .profile_versions
            .iter()
            .find(|version| version.id == version_id)?;
        let effective_until = effective_from.checked_sub_signed(Duration::days(1))?;
        let auto_close_consequences = self
            .profile_versions
            .iter()
            .filter(|prior| {
                prior.id != version_id
                    && prior.status == TaxProfileVersionStatus::Confirmed
                    && prior.effective_until.is_none()
                    && (prior.source == TaxProfileVersionSource::MigrationBackfill
                        || prior
                            .effective_from
                            .is_none_or(|start| start < effective_from))
            })
            .map(|prior| TaxProfileVersionAutoCloseConsequence {
                version_id: prior.id.clone(),
                version_label: prior.label.clone(),
                effective_from: prior.effective_from,
                effective_until,
            })
            .collect();

        Some(TaxProfileVersionConfirmationPlan {
            version_id: version.id.clone(),
            version_label: version.label.clone(),
            effective_from,
            auto_close_consequences,
        })
    }

    pub fn apply_profile_version_confirmation_plan(
        &mut self,
        plan: &TaxProfileVersionConfirmationPlan,
    ) -> bool {
        let Some(current_plan) =
            self.profile_version_confirmation_plan(&plan.version_id, plan.effective_from)
        else {
            return false;
        };
        if &current_plan != plan {
            return false;
        }

        for consequence in &plan.auto_close_consequences {
            let Some(version) = self
                .profile_versions
                .iter_mut()
                .find(|version| version.id == consequence.version_id)
            else {
                return false;
            };
            version.effective_until = Some(consequence.effective_until);
        }

        let Some(version) = self
            .profile_versions
            .iter_mut()
            .find(|version| version.id == plan.version_id)
        else {
            return false;
        };
        version.status = TaxProfileVersionStatus::Confirmed;
        version.effective_from = Some(plan.effective_from);
        version.effective_until = None;
        version.needs_effective_date_review = false;
        self.compliance_source_mode = ComplianceSourceMode::CorVersioned;
        true
    }

    pub fn set_profile_version_confirmed(
        &mut self,
        version_id: &str,
        effective_from: NaiveDate,
    ) -> bool {
        let Some(plan) = self.profile_version_confirmation_plan(version_id, effective_from) else {
            return false;
        };
        self.apply_profile_version_confirmation_plan(&plan)
    }

    /// The earliest business start known for the branch: the flat field,
    /// every certificate version's registration date, and the year's facts
    /// the user may have corrected. A business that is re-issued a
    /// certificate mid-life (a transfer or a change of tax types) gets a
    /// version whose date is the segment's start, not the business's —
    /// filtering deadlines with anything later than the earliest would
    /// hide periods the business owes.
    pub fn earliest_business_start(
        &self,
        year_facts_start: Option<NaiveDate>,
    ) -> Option<NaiveDate> {
        let mut start = self.business_start_date;
        for version in &self.profile_versions {
            if let Some(date) = version.cor.registration_date {
                start = Some(start.map_or(date, |known| known.min(date)));
            }
        }
        if let Some(date) = year_facts_start {
            start = Some(start.map_or(date, |known| known.min(date)));
        }
        start
    }

    pub fn projection_for_version(&self, version: &TaxProfileVersion) -> TaxpayerProfile {
        let mut projected = self.clone();
        projected.full_name = version.cor.registered_name.clone();
        projected.rdo_code = version.cor.rdo_code.clone();
        projected.line_of_business = version.cor.line_of_business_description.clone();
        projected.registered_address = version.cor.registered_address.clone();
        projected.business_start_date = version.cor.registration_date;
        projected.taxpayer_type = version.taxpayer_type.clone();
        projected.tax_classification = version.tax_classification.clone();
        projected.eopt_tier = version.eopt_tier.clone();
        projected.is_vat_registered = version.is_vat_registered;
        projected.is_gpp_partner = version.is_gpp_partner;
        projected.withholds_compensation = version.withholds_compensation;
        projected.has_employees = version.withholds_compensation;
        projected.withholds_expanded = version.withholds_expanded;
        projected.is_expanded_withholding_agent = version.withholds_expanded
            || version.is_top_withholding_agent
            || version.is_government_withholding_entity;
        projected.withholds_final = version.withholds_final;
        projected.is_top_withholding_agent = version.is_top_withholding_agent;
        projected.is_government_withholding_entity = version.is_government_withholding_entity;
        projected.excise_tax_categories = version.excise_tax_categories.clone();
        projected.registration_activity_status = version.registration_activity_status.clone();
        projected.profile_versions = Vec::new();
        projected.compliance_source_mode = ComplianceSourceMode::CorVersioned;
        projected
    }

    pub fn inferred_registered_tax_types(&self) -> Vec<RegisteredTaxType> {
        let mut tax_types = Vec::new();
        tax_types.push(RegisteredTaxType::IncomeTax);

        let has_business_activity = !matches!(
            self.effective_classification(),
            Some(TaxClassification::PurelyCompensation)
        );

        if has_business_activity {
            if self.is_vat_registered {
                tax_types.push(RegisteredTaxType::ValueAddedTax);
            } else {
                tax_types.push(RegisteredTaxType::PercentageTax);
            }
            tax_types.push(RegisteredTaxType::RegistrationFee);
        }

        if self.withholds_compensation || self.has_employees {
            tax_types.push(RegisteredTaxType::WithholdingCompensation);
        }
        if self.withholds_expanded
            || self.is_expanded_withholding_agent
            || self.is_top_withholding_agent
            || self.is_government_withholding_entity
        {
            tax_types.push(RegisteredTaxType::WithholdingExpanded);
        }
        if self.withholds_final {
            tax_types.push(RegisteredTaxType::WithholdingFinal);
        }
        if !self.excise_tax_categories.is_empty() {
            tax_types.push(RegisteredTaxType::ExciseTax);
        }

        tax_types.sort();
        tax_types.dedup();
        tax_types
    }
}

impl TaxProfileVersion {
    pub fn from_profile_backfill(profile: &TaxpayerProfile) -> Self {
        let effective_from = profile.business_start_date;
        Self {
            id: "legacy-current-profile".to_string(),
            label: "Current profile".to_string(),
            status: if effective_from.is_some() {
                TaxProfileVersionStatus::Confirmed
            } else {
                TaxProfileVersionStatus::NeedsReview
            },
            source: TaxProfileVersionSource::MigrationBackfill,
            effective_from,
            effective_until: None,
            needs_effective_date_review: effective_from.is_none(),
            cor: CorRegistrationFacts {
                tin: Some(profile.tin.formatted()),
                registration_date: effective_from,
                registered_name: profile.full_name.clone(),
                trade_name: None,
                registered_address: profile.registered_address.clone(),
                rdo_code: profile.rdo_code.clone(),
                line_of_business_code: None,
                line_of_business_description: profile.line_of_business.clone(),
            },
            registered_tax_types: profile.inferred_registered_tax_types(),
            taxpayer_type: profile.taxpayer_type.clone(),
            tax_classification: profile.tax_classification.clone(),
            eopt_tier: profile.eopt_tier.clone(),
            is_vat_registered: profile.is_vat_registered,
            is_gpp_partner: profile.is_gpp_partner,
            withholds_compensation: profile.withholds_compensation || profile.has_employees,
            withholds_expanded: profile.withholds_expanded
                || profile.is_expanded_withholding_agent
                || profile.is_top_withholding_agent
                || profile.is_government_withholding_entity,
            withholds_final: profile.withholds_final,
            is_top_withholding_agent: profile.is_top_withholding_agent,
            is_government_withholding_entity: profile.is_government_withholding_entity,
            excise_tax_categories: profile.excise_tax_categories.clone(),
            registration_activity_status: profile.registration_activity_status.clone(),
            evidence: Vec::new(),
            obligation_overrides: Vec::new(),
            deadline_overrides: Vec::new(),
        }
    }

    pub fn overlaps_period(&self, period_start: NaiveDate, period_end: NaiveDate) -> bool {
        if self.status != TaxProfileVersionStatus::Confirmed {
            return false;
        }

        let Some(effective_from) = self.effective_from else {
            return false;
        };
        if self
            .effective_until
            .is_some_and(|effective_until| effective_until < effective_from)
        {
            return false;
        }

        let starts_before_period_ends = effective_from <= period_end;
        let ends_after_period_starts = self
            .effective_until
            .is_none_or(|effective_until| effective_until >= period_start);

        starts_before_period_ends && ends_after_period_starts
    }
}

/// The serialized keys of a profile's host-only credential fields, in the order
/// [`ProfileCredentials`] holds them: the authenticator secret, the inbox
/// app password, the Google access and refresh tokens, and the PIN hash.
///
/// Each is host state with a writer of its own. A profile record that
/// leaves the host has none of these keys: the shell's page reads profiles
/// without them, and a profile export writes none of them. A profile import
/// never stores the file's.
pub const PROFILE_CREDENTIAL_KEYS: [&str; 8] = [
    "totp_secret",
    "imap_app_password",
    "oauth_access_token",
    "oauth_refresh_token",
    "profile_pin_hash",
    "imap_app_password_credential_id",
    "imap_app_password_verified_key",
    "imap_app_password_verified_at",
];

/// A profile's host-only credential fields while they are out of it, in
/// [`PROFILE_CREDENTIAL_KEYS`] order.
///
/// They are moved, never copied: [`TaxpayerProfile::take_credentials`]
/// moves them out and [`TaxpayerProfile::put_credentials`] moves them into
/// a profile, so whichever profile ends up holding them has the only copy
/// and wipes it when it drops. A value still held here is wiped when this
/// drops. There is no `Clone` or `Debug`, so no copy or log line can carry
/// one.
#[derive(Default)]
pub struct ProfileCredentials([Option<String>; 8]);

impl Drop for ProfileCredentials {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Overwrite every credential in `values`, in place.
fn wipe<'a>(values: impl IntoIterator<Item = &'a mut Option<String>>) {
    use zeroize::Zeroize;
    for value in values.into_iter().flatten() {
        value.zeroize();
    }
}

impl TaxpayerProfile {
    /// The profile's host-only credential fields, in [`PROFILE_CREDENTIAL_KEYS`] order.
    /// Taking, putting and wiping all go through this one list, so none is skipped.
    fn credential_fields(&mut self) -> [&mut Option<String>; 8] {
        [
            &mut self.totp_secret,
            &mut self.imap_app_password,
            &mut self.oauth_access_token,
            &mut self.oauth_refresh_token,
            &mut self.profile_pin_hash,
            &mut self.imap_app_password_credential_id,
            &mut self.imap_app_password_verified_key,
            &mut self.imap_app_password_verified_at,
        ]
    }

    /// Move the profile's credentials out, leaving it none.
    pub fn take_credentials(&mut self) -> ProfileCredentials {
        ProfileCredentials(self.credential_fields().map(Option::take))
    }

    /// Move `credentials` in, in place of the profile's own, which are
    /// wiped. Putting [`ProfileCredentials::default`] clears all five.
    pub fn put_credentials(&mut self, mut credentials: ProfileCredentials) {
        for (field, value) in self.credential_fields().into_iter().zip(&mut credentials.0) {
            std::mem::swap(field, value);
        }
        // `credentials` now holds the replaced values and wipes them as it
        // drops.
    }

    /// The profile as a JSON record without the credential keys (removed,
    /// not written as null). The values are out of the profile while the
    /// record is built, so none can leave even under a key
    /// [`PROFILE_CREDENTIAL_KEYS`] does not name, and back in before this
    /// returns.
    pub fn record_without_credentials(&mut self) -> serde_json::Result<serde_json::Value> {
        let credentials = self.take_credentials();
        let record = serde_json::to_value(&*self);
        self.put_credentials(credentials);
        let mut record = record?;
        if let Some(fields) = record.as_object_mut() {
            for key in PROFILE_CREDENTIAL_KEYS {
                fields.remove(key);
            }
        }
        Ok(record)
    }

    /// Overwrite every credential the profile holds, in place. `Drop` runs
    /// this.
    fn wipe_credentials(&mut self) {
        wipe(self.credential_fields());
    }
}

impl Drop for TaxpayerProfile {
    fn drop(&mut self) {
        self.wipe_credentials();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_profile() -> TaxpayerProfile {
        serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": "Flat compatibility name",
            "tin": {
                "segment1": "123",
                "segment2": "456",
                "segment3": "789",
                "branch": "000"
            },
            "rdo_code": "000",
            "line_of_business": "Services",
            "registered_address": "Flat compatibility address",
            "zip_code": "1000",
            "phone": "09170000000",
            "email": "flat@example.com",
            "default_form_type": "2551Qv2018"
        }))
        .expect("minimal profile fixture must deserialize")
    }

    fn production_source(source: &str) -> &str {
        source.split("#[cfg(test)]").next().unwrap_or(source)
    }

    fn profile_logging_leaks(source: &str) -> Vec<String> {
        let mut leaks = Vec::new();
        let source = production_source(source);
        for marker in [
            "trace!",
            "debug!",
            "info!",
            "warn!",
            "error!",
            "tracing::trace!",
            "tracing::debug!",
            "tracing::info!",
            "tracing::warn!",
            "tracing::error!",
        ] {
            let mut from = 0;
            while let Some(at) = source[from..].find(marker).map(|found| from + found) {
                let end = (at + 900).min(source.len());
                let window = &source[at..end];
                for bad in [
                    "?profile",
                    "?taxpayer_profile",
                    "profile.full_name",
                    "taxpayer_profile.full_name",
                ] {
                    if window.contains(bad) {
                        leaks.push(format!("{bad} near byte {at}"));
                    }
                }
                from = at + marker.len();
            }
        }
        leaks.sort();
        leaks.dedup();
        leaks
    }

    #[test]
    fn taxpayer_profile_debug_never_exposes_identity_fields() {
        let profile = test_profile();
        let debug = format!("{profile:?}");
        for secret in [
            "Flat compatibility name",
            "Flat compatibility address",
            "123456789000",
            "123-456-789",
        ] {
            assert!(!debug.contains(secret), "{secret} in {debug}");
        }
        assert!(debug.contains("full_name: \"•••\""), "{debug}");
        assert!(debug.contains("tin: \"•••\""), "{debug}");
    }

    #[test]
    fn profile_logging_policy_finds_name_fields_and_debugged_profiles() {
        let bad_profile = concat!(
            "tracing::info!(",
            "profile = ?",
            "profile, ",
            "\"loaded\"",
            ");"
        );
        let bad_name = concat!(
            "tracing::warn!(",
            "name = %profile.",
            "full_name, ",
            "\"loaded\"",
            ");"
        );
        assert!(!profile_logging_leaks(bad_profile).is_empty());
        assert!(!profile_logging_leaks(bad_name).is_empty());
    }

    #[test]
    fn no_tracing_macro_logs_a_profile_or_a_name_field() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|path| path.parent())
            .expect("workspace root")
            .to_path_buf();
        let mut leaks = Vec::new();
        for dir in [
            root.join("crates/bir-core/src"),
            root.join("crates/bir-app-api/src"),
            root.join("crates/bir-cli/src"),
            root.join("nsh/src"),
        ] {
            let mut stack = vec![dir];
            while let Some(dir) = stack.pop() {
                for entry in std::fs::read_dir(&dir)
                    .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
                {
                    let path = entry.expect("source entry").path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.extension().is_some_and(|ext| ext == "rs") {
                        let source = std::fs::read_to_string(&path)
                            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                        for leak in profile_logging_leaks(&source) {
                            leaks.push(format!("{}: {leak}", path.display()));
                        }
                    }
                }
            }
        }
        assert!(leaks.is_empty(), "{}", leaks.join("\n"));
    }

    #[test]
    fn tracking_mailbox_prefers_imap_and_omits_empty() {
        let mut profile = test_profile();
        assert_eq!(profile.tracking_mailbox(), Some("flat@example.com"));
        profile.imap_email = Some("  receipts@example.com  ".into());
        assert_eq!(profile.tracking_mailbox(), Some("receipts@example.com"));
        profile.imap_email = Some("   ".into());
        profile.email = "  ".into();
        assert_eq!(profile.tracking_mailbox(), None);
    }

    /// The wipe `Drop` runs overwrites all host-only credential fields, the TOTP secret
    /// included. A failure names the field, never its value.
    #[test]
    fn the_drop_wipe_covers_every_credential() {
        let mut profile = test_profile();
        profile.totp_secret = Some("wipe-totp-K7Q2".into());
        profile.imap_app_password = Some("wipe-pass-W9X4".into());
        profile.oauth_access_token = Some("wipe-access-M3R8".into());
        profile.oauth_refresh_token = Some("wipe-refresh-T5V1".into());
        profile.profile_pin_hash = Some("wipe-pin-hash-H6N3".into());
        profile.wipe_credentials();
        for (field, value) in [
            ("totp_secret", &profile.totp_secret),
            ("imap_app_password", &profile.imap_app_password),
            ("oauth_access_token", &profile.oauth_access_token),
            ("oauth_refresh_token", &profile.oauth_refresh_token),
            ("profile_pin_hash", &profile.profile_pin_hash),
        ] {
            assert!(value.as_deref() == Some(""), "{field} was not wiped");
        }
    }

    /// `PROFILE_CREDENTIAL_KEYS` names the five fields in the order the
    /// helpers move them; `record_without_credentials` leaves out every key
    /// and value while the profile keeps all five; `take_credentials` leaves
    /// none behind and `put_credentials` moves them, in order, in place of
    /// another profile's. A failure names the key, never a value.
    #[test]
    fn the_credential_helpers_move_the_five_named_fields() {
        const CREDENTIALS: [&str; 8] = [
            "keys-totp-K7Q2",
            "keys-pass-W9X4",
            "keys-access-M3R8",
            "keys-refresh-T5V1",
            "keys-pin-hash-H6N3",
            "keys-credential-id-C1D2",
            "keys-verified-key-V1E2",
            "keys-verified-at-R1F2",
        ];
        let mut profile = test_profile();
        profile.totp_secret = Some(CREDENTIALS[0].into());
        profile.imap_app_password = Some(CREDENTIALS[1].into());
        profile.oauth_access_token = Some(CREDENTIALS[2].into());
        profile.oauth_refresh_token = Some(CREDENTIALS[3].into());
        profile.profile_pin_hash = Some(CREDENTIALS[4].into());
        profile.imap_app_password_credential_id = Some(CREDENTIALS[5].into());
        profile.imap_app_password_verified_key = Some(CREDENTIALS[6].into());
        profile.imap_app_password_verified_at = Some(CREDENTIALS[7].into());
        let record = serde_json::to_value(&profile).unwrap();
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(CREDENTIALS) {
            assert!(record[key] == value, "{key} does not name its credential");
        }

        let without = profile.record_without_credentials().unwrap();
        let raw = without.to_string();
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(CREDENTIALS) {
            assert!(without.get(key).is_none(), "the record has the {key} key");
            assert!(!raw.contains(value), "the record has the {key} value");
        }
        assert_eq!(without["full_name"], "Flat compatibility name");
        assert!(
            serde_json::to_value(&profile).unwrap() == record,
            "building the record changed the profile"
        );

        let taken = profile.take_credentials();
        let emptied = serde_json::to_value(&profile).unwrap();
        for key in PROFILE_CREDENTIAL_KEYS {
            assert!(emptied[key].is_null(), "take left the {key}");
        }
        let mut other = test_profile();
        other.totp_secret = Some("keys-replaced".into());
        other.put_credentials(taken);
        let moved = serde_json::to_value(&other).unwrap();
        for (key, value) in PROFILE_CREDENTIAL_KEYS.into_iter().zip(CREDENTIALS) {
            assert!(moved[key] == value, "put did not move the {key}");
        }

        other.put_credentials(ProfileCredentials::default());
        let cleared = serde_json::to_value(&other).unwrap();
        for key in PROFILE_CREDENTIAL_KEYS {
            assert!(cleared[key].is_null(), "putting none left the {key}");
        }
    }

    fn confirmed_version(
        profile: &TaxpayerProfile,
        id: &str,
        name: &str,
        effective_from: Option<NaiveDate>,
        effective_until: Option<NaiveDate>,
    ) -> TaxProfileVersion {
        let mut version = TaxProfileVersion::from_profile_backfill(profile);
        version.id = id.to_string();
        version.label = name.to_string();
        version.source = TaxProfileVersionSource::ManualCor;
        version.status = TaxProfileVersionStatus::Confirmed;
        version.effective_from = effective_from;
        version.effective_until = effective_until;
        version.needs_effective_date_review = effective_from.is_none();
        version.cor.registered_name = name.to_string();
        version
    }

    fn draft_version(profile: &TaxpayerProfile, id: &str, name: &str) -> TaxProfileVersion {
        let mut version = TaxProfileVersion::from_profile_backfill(profile);
        version.id = id.to_string();
        version.label = name.to_string();
        version.source = TaxProfileVersionSource::ManualCor;
        version.status = TaxProfileVersionStatus::Draft;
        version.effective_from = None;
        version.effective_until = None;
        version.needs_effective_date_review = true;
        version.cor.registered_name = name.to_string();
        version
    }

    #[test]
    fn undated_backfill_is_explicitly_needs_review_and_not_confirmed() {
        let mut profile = test_profile();
        profile.business_start_date = None;
        profile.profile_versions.clear();

        profile.ensure_profile_version_ledger();

        assert_eq!(profile.profile_versions.len(), 1);
        assert_eq!(
            profile.profile_versions[0].status,
            TaxProfileVersionStatus::NeedsReview
        );
        assert!(profile.profile_versions[0].needs_effective_date_review);
        assert!(profile.confirmed_profile_versions().is_empty());
        assert_eq!(
            serde_json::to_string(&profile.profile_versions[0].status).unwrap(),
            "\"NeedsReview\""
        );
    }

    #[test]
    fn legacy_undated_confirmed_backfill_normalizes_to_needs_review() {
        let mut profile = test_profile();
        profile.business_start_date = None;
        let mut legacy_version = TaxProfileVersion::from_profile_backfill(&profile);
        legacy_version.status = TaxProfileVersionStatus::Confirmed;
        legacy_version.needs_effective_date_review = false;
        profile.profile_versions = vec![legacy_version];

        profile.ensure_profile_version_ledger();

        assert_eq!(
            profile.profile_versions[0].status,
            TaxProfileVersionStatus::NeedsReview
        );
        assert!(profile.profile_versions[0].needs_effective_date_review);
        assert!(
            profile
                .resolve_tax_profile_for_year(2026)
                .effective_segments
                .is_empty()
        );
    }

    /// The year's income type decides, read from the year's profile (the
    /// year facts laid over the flat fields); dated versions are ignored,
    /// whatever their state.
    #[test]
    fn election_eligibility_reads_the_years_income_type_not_the_versions() {
        let mut profile = test_profile();
        profile.taxpayer_type = TaxpayerType::Individual;
        let mut compensation = confirmed_version(
            &profile,
            "compensation",
            "Compensation COR",
            NaiveDate::from_ymd_opt(2025, 1, 1),
            None,
        );
        compensation.tax_classification = Some(TaxClassification::PurelyCompensation);
        let overlapping = confirmed_version(
            &profile,
            "overlapping",
            "Overlapping COR",
            NaiveDate::from_ymd_opt(2026, 1, 1),
            None,
        );
        profile.profile_versions = vec![compensation, overlapping];
        for (classification, eligible) in [
            (None, false),
            (Some(TaxClassification::PurelyCompensation), false),
            (Some(TaxClassification::SelfEmployed), true),
            (Some(TaxClassification::MixedIncome), true),
        ] {
            profile.tax_classification = classification.clone();
            assert_eq!(
                profile.eligible_for_income_tax_election_in_year(2026),
                eligible,
                "{classification:?}"
            );
        }
        profile.taxpayer_type = TaxpayerType::Corporation;
        assert!(!profile.eligible_for_income_tax_election_in_year(2026));
    }

    #[test]
    fn election_readiness_is_ready_exactly_when_the_year_is_eligible() {
        let mut profile = test_profile();
        profile.profile_versions.clear();
        let cases = [
            (
                TaxpayerType::Individual,
                None,
                IncomeTaxElectionGap::NotBusinessIncome,
            ),
            (
                TaxpayerType::Individual,
                Some(TaxClassification::PurelyCompensation),
                IncomeTaxElectionGap::NotBusinessIncome,
            ),
            (
                TaxpayerType::Individual,
                Some(TaxClassification::SelfEmployed),
                IncomeTaxElectionGap::Ready,
            ),
            (
                TaxpayerType::Corporation,
                Some(TaxClassification::Corporation),
                IncomeTaxElectionGap::NotIndividual,
            ),
        ];
        for (taxpayer_type, classification, gap) in cases {
            profile.taxpayer_type = taxpayer_type.clone();
            profile.tax_classification = classification.clone();
            let readiness = profile.income_tax_election_readiness(2026);
            assert_eq!(readiness.gap, gap, "{classification:?}");
            assert_eq!(
                readiness.is_ready(),
                profile.eligible_for_income_tax_election_in_year(2026)
            );
            assert_eq!(readiness.classification, classification);
            assert_eq!(readiness.taxpayer_type, Some(taxpayer_type));
            assert_eq!(readiness.new_registration_after, None);
            assert!(readiness.issues.is_empty());
        }
        assert_eq!(
            serde_json::to_value(IncomeTaxElectionGap::NotBusinessIncome).unwrap(),
            "not_business_income"
        );
    }

    #[test]
    fn confirmation_plan_reports_the_exact_auto_close_consequence() {
        let mut profile = test_profile();
        profile.profile_versions = vec![
            confirmed_version(
                &profile,
                "prior",
                "Prior COR",
                NaiveDate::from_ymd_opt(2025, 1, 1),
                None,
            ),
            draft_version(&profile, "replacement", "Replacement COR"),
        ];

        let effective_from = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let plan = profile
            .profile_version_confirmation_plan("replacement", effective_from)
            .unwrap();

        assert_eq!(
            plan,
            TaxProfileVersionConfirmationPlan {
                version_id: "replacement".to_string(),
                version_label: "Replacement COR".to_string(),
                effective_from,
                auto_close_consequences: vec![TaxProfileVersionAutoCloseConsequence {
                    version_id: "prior".to_string(),
                    version_label: "Prior COR".to_string(),
                    effective_from: NaiveDate::from_ymd_opt(2025, 1, 1),
                    effective_until: NaiveDate::from_ymd_opt(2026, 6, 30).unwrap(),
                }],
            }
        );
    }

    #[test]
    fn building_a_confirmation_plan_leaves_profile_state_unchanged() {
        let mut profile = test_profile();
        profile.profile_versions = vec![
            confirmed_version(
                &profile,
                "prior",
                "Prior COR",
                NaiveDate::from_ymd_opt(2025, 1, 1),
                None,
            ),
            draft_version(&profile, "replacement", "Replacement COR"),
        ];
        let before = serde_json::to_value(&profile).unwrap();

        let _ = profile.profile_version_confirmation_plan(
            "replacement",
            NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        );

        assert_eq!(serde_json::to_value(&profile).unwrap(), before);
    }

    #[test]
    fn applying_a_stale_confirmation_plan_fails_without_mutating_state() {
        let mut profile = test_profile();
        profile.profile_versions = vec![
            confirmed_version(
                &profile,
                "prior",
                "Prior COR",
                NaiveDate::from_ymd_opt(2025, 1, 1),
                None,
            ),
            draft_version(&profile, "replacement", "Replacement COR"),
        ];
        let plan = profile
            .profile_version_confirmation_plan(
                "replacement",
                NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            )
            .unwrap();
        profile.profile_versions[0].label = "Edited while dialog was open".to_string();
        let before = serde_json::to_value(&profile).unwrap();

        let applied = profile.apply_profile_version_confirmation_plan(&plan);

        assert_eq!(
            (applied, serde_json::to_value(&profile).unwrap()),
            (false, before)
        );
    }

    #[test]
    fn confirming_a_missing_version_does_not_close_the_current_version() {
        let mut profile = test_profile();
        profile.profile_versions = vec![confirmed_version(
            &profile,
            "prior",
            "Prior COR",
            NaiveDate::from_ymd_opt(2025, 1, 1),
            None,
        )];
        let before = serde_json::to_value(&profile).unwrap();

        let applied = profile
            .set_profile_version_confirmed("missing", NaiveDate::from_ymd_opt(2026, 7, 1).unwrap());

        assert_eq!(
            (applied, serde_json::to_value(&profile).unwrap()),
            (false, before)
        );
    }

    #[test]
    fn vat_text_classification_prefers_non_vat_negation() {
        for text in [
            "Taxpayer classification: NON-VAT registered",
            "Taxpayer classification: NONVAT",
            "NOT VAT REGISTERED",
            "NOT A VAT REGISTERED TAXPAYER",
            "NOT REGISTERED FOR VAT",
            "VAT REGISTRATION: NO",
            "NO VAT REGISTRATION",
        ] {
            assert_eq!(
                classify_vat_registration_text(text),
                VatRegistrationTextClassification::NonVat,
                "{text:?} must be treated as explicit non-VAT evidence"
            );
        }
    }

    #[test]
    fn vat_text_classification_requires_explicit_positive_phrase() {
        assert_eq!(
            classify_vat_registration_text("Monthly remittance return of VAT withheld"),
            VatRegistrationTextClassification::Unknown
        );
    }

    #[test]
    fn vat_text_classification_accepts_explicit_registration_only() {
        for text in [
            "VAT REGISTERED",
            "REGISTERED FOR VAT",
            "VALUE ADDED TAX REGISTERED",
        ] {
            assert_eq!(
                classify_vat_registration_text(text),
                VatRegistrationTextClassification::VatRegistered,
                "{text:?} is explicit positive VAT-registration evidence"
            );
        }
    }

    #[test]
    fn exact_period_resolution_selects_sequential_mid_year_versions() {
        let mut profile = test_profile();
        profile.profile_versions = vec![
            confirmed_version(
                &profile,
                "first-half",
                "First Half Taxpayer",
                NaiveDate::from_ymd_opt(2026, 1, 1),
                NaiveDate::from_ymd_opt(2026, 6, 30),
            ),
            confirmed_version(
                &profile,
                "second-half",
                "Second Half Taxpayer",
                NaiveDate::from_ymd_opt(2026, 7, 1),
                None,
            ),
        ];

        let q1 = profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );
        let q3 = profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 9, 30).unwrap(),
        );

        assert!(!q1.has_blocking_issues());
        assert_eq!(
            q1.effective_segment
                .as_ref()
                .map(|version| version.id.as_str()),
            Some("first-half")
        );
        assert!(!q3.has_blocking_issues());
        assert_eq!(
            q3.effective_segment
                .as_ref()
                .map(|version| version.id.as_str()),
            Some("second-half")
        );
    }

    #[test]
    fn exact_period_resolution_rejects_a_version_change_inside_the_quarter() {
        let mut profile = test_profile();
        profile.profile_versions = vec![
            confirmed_version(
                &profile,
                "before-change",
                "Before Change",
                NaiveDate::from_ymd_opt(2026, 1, 1),
                NaiveDate::from_ymd_opt(2026, 5, 14),
            ),
            confirmed_version(
                &profile,
                "after-change",
                "After Change",
                NaiveDate::from_ymd_opt(2026, 5, 15),
                None,
            ),
        ];

        let resolved = profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 6, 30).unwrap(),
        );

        assert!(resolved.effective_segment.is_none());
        assert!(resolved.issues.iter().any(|issue| {
            issue.kind == TaxProfileResolutionIssueKind::AmbiguousEffectiveVersionsForPeriod
        }));
    }

    #[test]
    fn exact_period_resolution_never_uses_a_synthetic_flat_profile() {
        let mut profile = test_profile();
        profile.compliance_source_mode = ComplianceSourceMode::TemporalSuggestion;
        profile.business_start_date = NaiveDate::from_ymd_opt(2020, 1, 1);

        let resolved = profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );

        assert!(resolved.effective_segment.is_none());
        assert!(resolved.issues.iter().any(|issue| {
            issue.kind == TaxProfileResolutionIssueKind::NoEffectiveVersionForPeriod
        }));
    }

    #[test]
    fn confirmed_versions_never_synthesize_the_flat_profile() {
        let mut profile = test_profile();
        profile.compliance_source_mode = ComplianceSourceMode::TemporalSuggestion;
        profile.business_start_date = NaiveDate::from_ymd_opt(2020, 1, 1);

        assert!(profile.profile_versions.is_empty());
        assert!(profile.confirmed_profile_versions().is_empty());

        profile.ensure_profile_version_ledger();
        assert_eq!(profile.confirmed_profile_versions().len(), 1);
        assert_eq!(
            profile.confirmed_profile_versions()[0].id,
            "legacy-current-profile"
        );

        // Backfill is an explicit, idempotent migration boundary rather than
        // a hidden projection performed by every resolver call.
        profile.ensure_profile_version_ledger();
        assert_eq!(profile.profile_versions.len(), 1);
    }

    #[test]
    fn exact_period_resolution_propagates_undated_and_overlapping_timeline_issues() {
        let mut undated_profile = test_profile();
        undated_profile.profile_versions = vec![confirmed_version(
            &undated_profile,
            "undated",
            "Undated COR",
            None,
            None,
        )];
        let undated = undated_profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );
        assert!(undated.effective_segment.is_none());
        assert!(
            undated.issues.iter().any(|issue| {
                issue.kind == TaxProfileResolutionIssueKind::UndatedConfirmedVersion
            })
        );

        let mut overlapping_profile = test_profile();
        overlapping_profile.profile_versions = vec![
            confirmed_version(
                &overlapping_profile,
                "one",
                "One",
                NaiveDate::from_ymd_opt(2025, 1, 1),
                NaiveDate::from_ymd_opt(2026, 2, 15),
            ),
            confirmed_version(
                &overlapping_profile,
                "two",
                "Two",
                NaiveDate::from_ymd_opt(2026, 2, 1),
                None,
            ),
        ];
        let overlapping = overlapping_profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        );
        assert!(overlapping.effective_segment.is_none());
        assert!(overlapping.issues.iter().any(|issue| {
            issue.kind == TaxProfileResolutionIssueKind::OverlappingConfirmedVersions
        }));

        let after_overlap = overlapping_profile.resolve_tax_profile_for_period(
            NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 9, 30).unwrap(),
        );
        assert!(!after_overlap.has_blocking_issues());
        assert_eq!(
            after_overlap
                .effective_segment
                .as_ref()
                .map(|version| version.id.as_str()),
            Some("two")
        );
    }

    #[test]
    fn a_stored_lent_address_counts_only_for_the_profiles_own_tin_root() {
        let mut profile = test_profile();
        profile.email = "filer@example.com".into();
        profile.confirmation_email = Some("987654321@buwiz.com".into());
        assert_eq!(profile.confirmation_email(), "filer@example.com");
        assert_eq!(
            profile.reresolve_confirmation_email("987654321@buwiz.com", false),
            "filer@example.com"
        );

        profile.confirmation_email = Some("123456789@buwiz.com".into());
        assert_eq!(profile.confirmation_email(), "123456789@buwiz.com");
        assert_eq!(
            profile.reresolve_confirmation_email("123456789@buwiz.com", false),
            "123456789@buwiz.com"
        );
        assert_eq!(
            profile.reresolve_confirmation_email("typed@example.com", false),
            "typed@example.com",
            "a typed non-Buwiz address is never overwritten"
        );
        assert_eq!(
            profile.reresolve_confirmation_email("987654321@buwiz.com", true),
            "987654321@buwiz.com",
            "a Buwiz address in the return's edited email box is never overwritten"
        );
    }

    #[test]
    fn inbox_email_prefers_imap_over_taxpayer_email() {
        let mut profile = test_profile();
        profile.email = "jane@example.com".to_string();
        profile.imap_email = None;
        assert_eq!(profile.inbox_email(), "jane@example.com");

        profile.imap_email = Some("  filer@example.com  ".to_string());
        assert_eq!(profile.inbox_email(), "filer@example.com");
        assert!(inbox_emails_match(
            profile.inbox_email(),
            "Filer@Example.com"
        ));
        assert!(!profile.has_usable_oauth_refresh());
        profile.oauth_refresh_token = Some("   ".to_string());
        assert!(!profile.has_usable_oauth_refresh());
        profile.oauth_refresh_token = Some("refresh-good".to_string());
        assert!(profile.has_usable_oauth_refresh());
    }
}
