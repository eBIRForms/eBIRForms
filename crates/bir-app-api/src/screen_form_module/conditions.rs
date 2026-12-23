//! Boxes another answer turns off (rule 6): the page fades them and says
//! what turns them on; they come alive when the condition holds. The checks
//! themselves are not touched.
//!
//! Which boxes another answer can turn off is the official corpus's
//! `enabled_when` (`rules/forms/<package>/fields.json`, read only), copied
//! for the boxes the page shows into `forms/conditions.json` by the
//! ignored test `write_conditions`; `conditions_match_the_rules_corpus`
//! keeps the copy in step. The corpus text is for developers (it records
//! official defects too), so the page never shows it: each condition has a
//! short reviewed tag in `forms/condition-labels.json` ("Needs item 13 =
//! Yes"), which says what the form's own computation needs where that is
//! more than the corpus says (0619F's items also need taxes withheld).
//!
//! Whether a box is off right now is the form's own computation: the host
//! types a value into it on a copy of the draft, recomputes, and the box is
//! off when the computation clears it again (1601C clears Item 28 unless the
//! return is amended). A box that holds a value, or one that takes none of
//! the probe values, is never reported off.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use bir_core::forms::agent::{self, AgentFormKind, Binding, DatePart};
use serde_json::{Map, Value, json};

/// `forms/conditions.json`: form code -> key -> the corpus condition.
fn conditions() -> &'static Value {
    static CONDITIONS: OnceLock<Value> = OnceLock::new();
    CONDITIONS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../forms/conditions.json"))
            .expect("forms/conditions.json is a JSON object")
    })
}

/// `forms/condition-labels.json`: form code -> corpus condition -> the
/// tag the page shows.
fn labels() -> &'static Value {
    static LABELS: OnceLock<Value> = OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../forms/condition-labels.json"))
            .expect("forms/condition-labels.json is a JSON object")
    })
}

/// A value shown as nothing: blank, all zeros (`0.00`, `00`) or unticked.
fn is_blank(shown: &str) -> bool {
    let shown = shown.trim();
    shown == "false" || shown.chars().all(|c| matches!(c, '0' | '.' | ',' | '-'))
}

/// The binding a box writes through: its own, or its radio group's.
fn binding_of(kind: AgentFormKind, key: &str) -> Option<&'static Binding> {
    let def = kind.definition();
    let entry = def.box_def(key)?;
    def.bindings
        .get(key)
        .or_else(|| {
            entry
                .group
                .as_deref()
                .and_then(|group| def.bindings.get(group))
        })
        .map(|bound| &bound.binding)
}

/// The values tried on a box, in order, to see whether the form keeps one:
/// the first one the box takes decides. The tests use the same list.
/// A select's probes are its listed codes (B17 refuses an unlisted code
/// before the binding sees it, so a generic probe would never land).
pub(super) fn probes(kind: AgentFormKind, draft: &Value, key: &str, shown: &str) -> Vec<Value> {
    if let Some(list) = super::catalogs::sel_list(kind, key, draft) {
        let listed: Vec<Value> = list
            .iter()
            .filter(|code| code.as_str() != shown && !is_blank(code.as_str()))
            .take(2)
            .map(|code| json!(code))
            .collect();
        if !listed.is_empty() {
            return listed;
        }
    }
    let grouped = kind
        .definition()
        .box_def(key)
        .is_some_and(|entry| entry.group.is_some());
    match binding_of(kind, key) {
        None => Vec::new(),
        Some(Binding::Amount { .. } | Binding::Whole { .. }) => vec![json!("1"), json!("1000")],
        Some(Binding::Text {
            part: Some(part), ..
        }) => vec![json!(match part {
            DatePart::Month => "01",
            DatePart::Day => "15",
            DatePart::Year => "2020",
        })],
        Some(Binding::Text { date: Some(_), .. }) => vec![json!("01/15/2020")],
        Some(Binding::Text { .. }) => vec![json!("A"), json!("01"), json!("2020")],
        // A radio of a group is ticked by its own key.
        Some(Binding::Choice { .. }) if grouped => vec![json!("true")],
        Some(Binding::Choice { options }) => options
            .iter()
            .map(|option| option.value.as_str())
            .filter(|value| *value != shown && !is_blank(value))
            .take(2)
            .map(|value| json!(value))
            .collect(),
    }
}

/// The tag for a box another answer turns off: the box's own where a
/// condition covers columns that need different answers (1701Q's taxpayer
/// and spouse columns), else its condition's.
fn label(code: &str, key: &str, condition: &Value) -> Value {
    let text = condition.as_str().unwrap_or_default();
    labels()["keys"][code][key]
        .as_str()
        .or_else(|| labels()["conditions"][code][text].as_str())
        .map_or_else(
            || json!("Needs another answer on this form"),
            |label| json!(label),
        )
}

/// The tag of `code`'s box `key` when the corpus gives it a condition
/// (PR 9's and PR 11's host gates refuse a write with it).
pub(super) fn tag(code: &str, key: &str) -> Option<String> {
    let condition = conditions()[code].get(key)?;
    label(code, key, condition).as_str().map(str::to_string)
}

/// Whether the form clears the first probe value typed into `key` alone
/// (PR 11's host gates).
pub(super) fn cleared(kind: AgentFormKind, draft: &Value, key: &str, shown: &str) -> bool {
    off_alone(kind, draft, key, shown)
}

/// Whether `key` — a box the corpus gives a condition — is off on `draft`
/// now, with its tag: the same verdict `off_boxes` reaches for it, for the
/// one key a write is about (B16). Boxes a module gates keep their own
/// refusal reasons, so they are left out here as `off_boxes` leaves them
/// out of the trial.
pub(super) fn off_now(
    kind: AgentFormKind,
    draft: &Value,
    values: &Value,
    key: &str,
) -> Option<String> {
    let code = kind.form_code();
    let list = conditions()[code].as_object()?;
    let condition = list.get(key)?;
    if super::rows_donor_estate::gated_keys(kind)
        .iter()
        .any(|gated| gated == key)
        || super::rows_withholding::gated(kind, draft, key).is_some()
        || super::rows_monthly::gated(kind, draft, key).is_some()
        || super::rows_income_q::gated(kind, draft, key).is_some()
        || super::rows_annual_individual::gated(kind, draft, key)
        || super::rows_annual_individual::open_by_gate(kind, draft, key)
    {
        return None;
    }
    let shown = values[key].as_str().unwrap_or_default();
    if !is_blank(shown) || !off_alone(kind, draft, key, shown) {
        return None;
    }
    label(code, key, condition).as_str().map(str::to_string)
}

/// Fill `edits` on a copy of `draft` the way the page does, recompute, and
/// give each key's shown value, or `None` for a key the copy refused.
fn trial(
    kind: AgentFormKind,
    draft: &Value,
    edits: &[(String, Value)],
) -> BTreeMap<String, Option<String>> {
    let mut copy = draft.clone();
    let mut taken = BTreeMap::new();
    for (key, value) in edits {
        let mut next = copy.clone();
        let ok = super::catalogs::fill(kind, &mut next, key, value, super::catalogs::Lift::Nothing)
            .is_ok();
        if ok {
            copy = next;
        }
        taken.insert(key.clone(), ok);
    }
    let shown = agent::compute(kind, &mut copy)
        .ok()
        .and_then(|()| agent::field_map(kind, &copy).ok())
        .unwrap_or_default();
    taken
        .into_iter()
        .map(|(key, ok)| {
            let value = ok.then(|| shown.get(&key).cloned().unwrap_or_default());
            (key, value)
        })
        .collect()
}

/// Whether one box is off: the first probe it takes is cleared by the form.
fn off_alone(kind: AgentFormKind, draft: &Value, key: &str, shown: &str) -> bool {
    for probe in probes(kind, draft, key, shown) {
        if let Some(Some(after)) = trial(kind, draft, &[(key.to_string(), probe)]).remove(key) {
            return is_blank(&after);
        }
    }
    false
}

/// The boxes of `draft` that another answer turns off right now, each with
/// its tag. `values` is what the page shows for the draft.
///
/// Typed boxes (amounts, numbers, text) are tried together in one trial
/// first: a box the form keeps there is on. Only the ones it clears, and
/// the choices (a choice may be the answer another box waits for), are
/// tried one at a time, which decides.
///
/// Where this could differ from trying each box alone (the tests check
/// that it does not, across many answers on every form):
/// - a typed box in the trial that is itself what another typed box waits
///   for (an amount that turns an item negative, say) would show the other
///   one on although alone it is off; today such boxes are choices, which
///   are never in the trial;
/// - a typed box that one of the trial's boxes turns off would be tried
///   again alone, which only costs time.
pub(super) fn off_boxes(kind: AgentFormKind, draft: &Value, values: &Value) -> Map<String, Value> {
    let mut off = Map::new();
    let code = kind.form_code();
    // 1800 and 1801 (PR 10, rows_donor_estate.rs): boxes the host itself
    // closes while their answer does not hold (it refuses what is typed
    // there) are off whatever they show, with their own tag.
    let donor_estate_gated = super::rows_donor_estate::gated_keys(kind);
    for (key, tag) in super::rows_donor_estate::closed(kind, draft) {
        off.insert(key, json!(tag));
    }
    let Some(list) = conditions()[code].as_object() else {
        // A form without corpus conditions may still have PR 9 or PR 11
        // host gates.
        off.extend(super::rows_as_needed::off(kind, draft, values));
        off.extend(super::rows_excise::off(kind, draft, values));
        return off;
    };
    // A box the host itself closes while its answer does not hold (it
    // refuses what is typed there: rows_withholding.rs, rows_monthly.rs,
    // rows_income_q.rs (1701Q's spouse part and 1702Q's schedules) and
    // rows_annual_individual.rs (PR 7: the annual individual returns' spouse
    // part)) is off whatever it shows: a legacy draft's value there is
    // faded, not hidden.
    let mut gated = std::collections::BTreeSet::new();
    // Draft-recompute gates are true locks now, not the corpus's faded
    // "off" boxes: keeping their off tag would suppress the clearing note
    // the lock carries (the page treats an off tag as the row's wait).
    let recompute_gated: std::collections::BTreeSet<&str> =
        bir_core::forms::agent::gated_rows::keys(kind)
            .into_iter()
            .collect();
    for (key, condition) in list {
        if recompute_gated.contains(key.as_str()) || donor_estate_gated.contains(key) {
            gated.insert(key);
        } else if let Some(closed) = super::rows_withholding::gated(kind, draft, key)
            .or_else(|| super::rows_monthly::gated(kind, draft, key))
        {
            gated.insert(key);
            if closed {
                off.insert(key.clone(), label(code, key, condition));
            }
        } else if let Some(tag) = super::rows_income_q::gated(kind, draft, key) {
            gated.insert(key);
            off.insert(key.clone(), json!(tag));
        } else if super::rows_annual_individual::gated(kind, draft, key) {
            gated.insert(key);
            off.insert(key.clone(), label(code, key, condition));
        } else if super::rows_annual_individual::open_by_gate(kind, draft, key) {
            gated.insert(key);
        }
    }
    let blank: Vec<(&String, &Value, &str)> = list
        .iter()
        .filter(|(key, _)| !gated.contains(key))
        .map(|(key, condition)| (key, condition, values[key].as_str().unwrap_or_default()))
        .filter(|(_, _, shown)| is_blank(shown))
        .collect();
    let typed: Vec<(String, Value)> = blank
        .iter()
        .filter(|(key, _, _)| !matches!(binding_of(kind, key), Some(Binding::Choice { .. })))
        .filter_map(|(key, _, shown)| {
            probes(kind, draft, key, shown)
                .into_iter()
                .next()
                .map(|probe| (key.to_string(), probe))
        })
        .collect();
    let together = trial(kind, draft, &typed);
    for (key, condition, shown) in blank {
        let kept_together = together
            .get(key)
            .is_some_and(|after| after.as_deref().is_some_and(|after| !is_blank(after)));
        if !kept_together && off_alone(kind, draft, key, shown) {
            off.insert(key.clone(), label(code, key, condition));
        }
    }
    // PR 9's host gates refuse a write while shut (the probe above sees a
    // refusal, not a clearing): rows_as_needed.rs says which are off.
    off.extend(super::rows_as_needed::off(kind, draft, values));
    // PR 11's host gates (rows_excise.rs), where the corpus names none.
    for (key, tag) in super::rows_excise::off(kind, draft, values) {
        off.entry(key).or_insert(tag);
    }
    // In the conditions' own order, gated boxes among the rest; a host-gated
    // box the conditions do not list (PR 9's group keys) follows them.
    let mut ordered: Map<String, Value> = list
        .keys()
        .filter_map(|key| off.remove(key).map(|tag| (key.clone(), tag)))
        .collect();
    ordered.extend(off);
    ordered
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// Corpus conditions that describe the official runtime's own states (a
    /// static-disabled box, an ATC modal's slots, the official Edit path,
    /// internal page metadata), not an answer the filer gives: the page
    /// leaves those boxes as they are.
    const NOT_AN_ANSWER: [&str; 13] = [
        "disabled in the static form",
        "statically disabled",
        "never enabled",
        "internal",
        "rendered in the",
        "runtime",
        "modal",
        "ui state",
        "while editing",
        "after successful validate",
        "identity-owned",
        "official edit path",
        "official dependency/state transition",
    ];

    /// Whether a corpus condition is one the filer controls.
    fn is_an_answer(condition: &str) -> bool {
        let lower = condition.to_ascii_lowercase();
        !NOT_AN_ANSWER.iter().any(|phrase| lower.contains(phrase))
    }

    /// The boxes the page draws: fields and table cells that are not
    /// hidden, never a row family's template key (`txtAmt{N>=0}`).
    fn drawn(code: &str) -> std::collections::BTreeSet<String> {
        let form = super::super::schema_entry(code).unwrap();
        let mut keys = std::collections::BTreeSet::new();
        for item in form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten())
        {
            for field in item["f"].as_array().into_iter().flatten() {
                if field["t"] != "hidden" {
                    keys.extend(field["k"].as_str().map(str::to_string));
                }
            }
            for row in item["keys"].as_array().into_iter().flatten() {
                for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                    if item["cols"][c]["t"] != "hidden" {
                        keys.extend(key.as_str().map(str::to_string));
                    }
                }
            }
        }
        keys.retain(|key| !key.contains('{'));
        keys
    }

    /// Conditions the corpus leaves out although the box waits on an answer
    /// (the corpus is read only; each entry carries its evidence). The
    /// condition text is the corpus's own wording for the same gate on a
    /// sibling form.
    const CORPUS_GAPS: [(&str, &str, &str, &str); 1] = [(
        "1601FQ",
        "frm1601FQ:txtTax25",
        "Enabled only when Amended Return Yes is selected.",
        "the tracked inventory (rules/forms/1601fq-v2018/fixtures/\
         runtime-control-inventory-v796.json) records txtTax25 disabled at load \
         (source line 814), and this port's recompute (form_1601fq.rs) zeroes \
         tax_remitted_previous unless the return is amended; 1601EQ's txtTax22 \
         carries this text",
    )];

    /// 1702Q's gates the corpus records only as "Enabled only by the
    /// official dependency/state transition" (PR 5): `(form, key,
    /// condition)`. Each box's own value is cleared or overwritten by
    /// crates/bir-core/src/forms/form_1702q.rs `recompute` while its
    /// condition does not hold:
    /// - Item 5's ATC, Schedules 1, 2 and 4: the port clears them with no ATC
    ///   ("ATCEnableDisableSchedules: no ATC closes Schedules 1, 2 and 4");
    ///   tracked rule record (rules/forms/1702q-v2018c/validations.json
    ///   1702q-change-007) of the untracked official HTA runtime: "Schedule
    ///   1A-only, Schedule 1B-only, or combined Schedules 1-4 are enabled
    ///   according to the exact ATC switch".
    /// - Item 13A: the port clears it while item 13 is No (`if
    ///   !self.tax_relief`); tracked rule record
    ///   (rules/forms/1702q-v2018c/validations.json 1702q-validate-020) of
    ///   the untracked official HTA runtime: "Please specify Special
    ///   Law/International Tax Treaty on Item 13A."
    /// - Schedule 4 item 6: the port zeroes it unless amended (`if
    ///   !self.previously_filed_open()`); tracked rule record
    ///   (rules/forms/1702q-v2018c/validations.json 1702q-change-009) of the
    ///   untracked official HTA runtime: "Schedule 4 Item 6 is reset to 0.00
    ///   and disabled."
    /// - Port behaviour only, not an official rule the tracked corpus
    ///   records: Schedule 1 items 8A/8B, Schedule 2 item 8 and Schedule 4
    ///   items 2-4 are cleared before the 2nd quarter (`if !previous`, from
    ///   `previous_quarters_open`); Schedule 3 items 1-3 are cleared unless
    ///   both item 5 boxes are ticked (`if !self.mcit_open()`) and items 2
    ///   and 3 before their quarter (`if self.quarter < 2` / `< 3`);
    ///   Schedule 2 item 6 is overwritten (not cleared) with 40% of the
    ///   total gross income under OSD (`if self.deduction ==
    ///   Form1702qDeduction::Osd`); item 15 is cleared unless the regular
    ///   tax exceeds the MCIT (`if !self.prior_mcit_open()`).
    const CORPUS_GAPS_PR5: &[(&str, &str, &str)] = &[
        ("1702Q", "frm1702q:Sched1:txtTax1A", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax1B", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax2A", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax2B", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax4A", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax4B", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax6A", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax6B", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax8A", GAP_ATC_LATER_QUARTER),
        ("1702Q", "frm1702q:Sched1:txtTax8B", GAP_ATC_LATER_QUARTER),
        ("1702Q", "frm1702q:Sched1:txtTax10B", GAP_ATC),
        ("1702Q", "frm1702q:Sched1:txtTax12B", GAP_ATC),
        ("1702Q", "frm1702q:Sched2:txtTax1", GAP_ATC),
        ("1702Q", "frm1702q:Sched2:txtTax2", GAP_ATC),
        ("1702Q", "frm1702q:Sched2:txtTax4", GAP_ATC),
        (
            "1702Q",
            "frm1702q:Sched2:txtTax6",
            "Item 5 has an ATC and Item 12 is Itemized Deductions.",
        ),
        ("1702Q", "frm1702q:Sched2:txtTax8", GAP_ATC_LATER_QUARTER),
        ("1702Q", "frm1702q:Sched3:txtTax1", GAP_MCIT),
        (
            "1702Q",
            "frm1702q:Sched3:txtTax2",
            "Both Item 5 boxes are ticked, on a 2nd or 3rd quarter return.",
        ),
        (
            "1702Q",
            "frm1702q:Sched3:txtTax3",
            "Both Item 5 boxes are ticked, on a 3rd quarter return.",
        ),
        ("1702Q", "frm1702q:Sched4:txtTax1", GAP_ATC),
        ("1702Q", "frm1702q:Sched4:txtTax2", GAP_ATC_LATER_QUARTER),
        ("1702Q", "frm1702q:Sched4:txtTax3", GAP_ATC_LATER_QUARTER),
        ("1702Q", "frm1702q:Sched4:txtTax4", GAP_ATC_LATER_QUARTER),
        ("1702Q", "frm1702q:Sched4:txtTax5", GAP_ATC),
        (
            "1702Q",
            "frm1702q:Sched4:txtTax6",
            "Item 5 has an ATC and Item 4 Amended Return is Yes.",
        ),
        ("1702Q", "frm1702q:Sched4:txtOthrTxCrdts0", GAP_ATC),
        ("1702Q", "frm1702q:Sched4:txtOthrTxCrdtAmnt0", GAP_ATC),
        ("1702Q", "frm1702q:Sched4:txtOthrTxCrdts1", GAP_ATC),
        ("1702Q", "frm1702q:Sched4:txtOthrTxCrdtAmnt1", GAP_ATC),
        ("1702Q", "frm1702q:txtTxRlfSpcfy", "Item 13 Yes."),
        (
            "1702Q",
            "frm1702q:txtTax15",
            "The regular income tax (Schedule 2 Item 11) is above the MCIT (Item 12).",
        ),
    ];
    const GAP_ATC: &str = "Item 5 has an ATC.";
    const GAP_ATC_LATER_QUARTER: &str = "Item 5 has an ATC, on a 2nd or 3rd quarter return.";
    const GAP_MCIT: &str = "Both Item 5 boxes are ticked (MCIT and an ATC).";

    /// 1801's gates the corpus leaves out (PR 10): `(form, key, condition)`.
    /// Item 15D's frequency boxes have no `enabled_when` in
    /// rules/forms/1801-v2018/fields.json, but the tracked function
    /// inventory of the untracked official HTA runtime
    /// (rules/forms/1801-v2018/fixtures/calculation-function-inventory-v796.json
    /// `installmentGranted`) lists them with `frm1801v2018:instGranted_1`,
    /// 15D's Yes, and this port's `Form1801Draft::set_installment_granted`
    /// clears the frequency on No. The condition is worded as the corpus
    /// words item 14's ("Item 14 Yes.").
    const CORPUS_GAPS_PR10: &[(&str, &str, &str)] = &[
        ("1801", "frm1801v2018:freq_Mon", "Item 15D Yes."),
        ("1801", "frm1801v2018:freq_Qtr", "Item 15D Yes."),
        ("1801", "frm1801v2018:freq_Semi", "Item 15D Yes."),
        ("1801", "frm1801v2018:freq_Other", "Item 15D Yes."),
    ];

    /// B16's gates the corpus leaves out: `(form, key, condition, evidence)`.
    /// - 0619E item 14 (amount of remittance): the tracked runtime inventory
    ///   (rules/forms/0619e-v2018/fixtures/runtime-control-inventory-v796.json)
    ///   lists it enabled at load, but the port's own computation
    ///   (form_0619e_official.rs `official_recompute`) zeroes it unless item 4
    ///   "any taxes withheld" is Yes, and its validation asks for it only
    ///   then — the official page's own enable/disable is script-side.
    /// - 2551Q item 12's specify select: the same inventory records
    ///   `frm2551Qv2018:txtTaxReliefSpecify` `disabled: true` at load
    ///   (ordinal 28), and this port's field map
    ///   (form_2551q_xml.rs) writes it only while `tax_relief` (item 12 Yes).
    /// - 2000's DS106 number of days: the inventory
    ///   (rules/forms/2000-v2018/fixtures/runtime-control-inventory-v796.json)
    ///   records `frm2000:numOfDays` `disabled: true` at load beside the
    ///   question's radios, and this port's computation (form_2000.rs
    ///   `recompute`) keeps the days only while the answer is Yes.
    const CORPUS_GAPS_B16: &[(&str, &str, &str, &str)] = &[
        (
            "2000",
            "frm2000:numOfDays",
            "DS106 term question Yes.",
            "rules/forms/2000-v2018/fixtures/runtime-control-inventory-v796.json \
             records numOfDays disabled at load; form_2000.rs recompute zeroes \
             ds106_term_days unless ds106_term_under_a_year",
        ),
        (
            "0619E",
            "frm0619E:txtTax14",
            "Item 4 Yes.",
            "rules/forms/0619e-v2018/fixtures/runtime-control-inventory-v796.json \
             lists txtTax14 enabled at load; form_0619e_official.rs \
             official_recompute zeroes item_14_amount_of_remittance unless \
             any_taxes_withheld (item 4 Yes)",
        ),
        (
            "2551Q",
            "frm2551Qv2018:txtTaxReliefSpecify",
            "Item 12 Yes.",
            "rules/forms/2551q-v2018/fixtures/runtime-control-inventory-v796.json \
             records txtTaxReliefSpecify disabled at load; form_2551q_xml.rs \
             writes it only while tax_relief (item 12 Yes)",
        ),
    ];

    /// What `forms/conditions.json` should hold, read from the corpus:
    /// every box the page draws whose `enabled_when` names an answer,
    /// computed boxes left out, and the reviewed [`CORPUS_GAPS`],
    /// [`CORPUS_GAPS_PR5`] and [`CORPUS_GAPS_PR10`].
    pub(crate) fn derived() -> Value {
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let mut out = Map::new();
        for kind in AgentFormKind::all() {
            let code = kind.form_code();
            let def = kind.definition();
            let path = format!("{root}/rules/forms/{}/fields.json", kind.package());
            let corpus: Value = std::fs::read_to_string(&path)
                .ok()
                .and_then(|raw| serde_json::from_str(&raw).ok())
                .unwrap_or_else(|| panic!("{path} reads"));
            let fields = corpus.get("fields").unwrap_or(&corpus);
            let shown = drawn(code);
            let mut keys = Map::new();
            for field in fields.as_array().into_iter().flatten() {
                let (Some(key), Some(condition)) =
                    (field["field_key"].as_str(), field["enabled_when"].as_str())
                else {
                    continue;
                };
                let computed = def.box_def(key).is_some_and(|entry| entry.computed);
                if shown.contains(key) && !computed && is_an_answer(condition) {
                    keys.insert(key.to_string(), json!(condition));
                }
            }
            for (form, key, condition, _evidence) in CORPUS_GAPS {
                if form == code && shown.contains(key) {
                    keys.insert(key.to_string(), json!(condition));
                }
            }
            for (form, key, condition) in CORPUS_GAPS_PR5 {
                if *form == code && shown.contains(*key) {
                    keys.insert(key.to_string(), json!(condition));
                }
            }
            for (form, key, condition) in CORPUS_GAPS_PR10 {
                if *form == code && shown.contains(*key) {
                    keys.insert(key.to_string(), json!(condition));
                }
            }
            // PR 7: the annual individual returns' spouse part, which the
            // corpus records no condition for (1700's 2018 keys are not in its
            // 2013 corpus; 1701, 1701A and 1701MS's spouse boxes carry
            // none). Each is the form's own rule: 1700, 1701A and 1701MS's
            // `recompute` clears the spouse part unless the return is joint
            // (`is_joint`), item 16/17 unless Married, the filing status
            // unless the spouse has income; 1701's field map writes Part IV
            // only while `spouse_column_active` and items 17-18 only for a
            // married filer (form_1701_official.rs `to_official_field_map`).
            for (form, key, condition, _evidence) in CORPUS_GAPS_B16 {
                if *form == code && shown.contains(*key) {
                    keys.insert(key.to_string(), json!(condition));
                }
            }
            for (form, key, condition) in super::super::rows_annual_individual::corpus_gaps() {
                if form == code && shown.contains(key) {
                    keys.insert(key.to_string(), json!(condition));
                }
            }
            if !keys.is_empty() {
                out.insert(code.to_string(), Value::Object(keys));
            }
        }
        Value::Object(out)
    }

    #[test]
    #[ignore = "writes forms/conditions.json from the rules corpus"]
    fn write_conditions() {
        let path = format!("{}/../../forms/conditions.json", env!("CARGO_MANIFEST_DIR"));
        let text = serde_json::to_string(&derived()).expect("json") + "\n";
        std::fs::write(path, text).expect("conditions.json");
    }

    #[test]
    fn conditions_match_the_rules_corpus() {
        assert_eq!(
            conditions(),
            &derived(),
            "forms/conditions.json is stale: run `cargo test -p bir-app-api write_conditions -- --ignored`"
        );
    }

    /// The items a form's print sheet prints ("31", "15B"), read from its
    /// writer-cells captions.
    pub(crate) fn printed_items(code: &str) -> std::collections::BTreeSet<String> {
        let slug = super::super::schema_entry(code).unwrap()["s"]
            .as_str()
            .unwrap()
            .to_string();
        let path = format!(
            "{}/../../html-frozen/{slug}/writer-cells.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let cells: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        ["joins", "money_joins", "xbox_joins", "date_joins"]
            .iter()
            .flat_map(|list| cells[*list].as_array().cloned().unwrap_or_default())
            .filter_map(|join| {
                let caption = join["printed"].as_str()?.trim().to_string();
                let caption = caption
                    .strip_prefix("Item ")
                    .unwrap_or(&caption)
                    .to_string();
                let token: String = caption
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                token
                    .starts_with(|c: char| c.is_ascii_digit())
                    .then(|| token.to_ascii_uppercase())
            })
            .collect()
    }

    /// Every condition has a reviewed tag that names an answer, no tag
    /// carries the corpus's developer notes, every item a tag names is an
    /// item the form prints, and a per-box tag is only for a box with a
    /// condition.
    #[test]
    fn every_condition_has_a_short_tag_for_filers() {
        // PR 5: 1701Q's spouse part opens from Civil Status (decision 11),
        // so no tag says it cannot be entered any more: every tag names
        // what turns its box on.
        let check = |code: &str, tag: &str| {
            assert!(tag.starts_with("Needs "), "{code}: {tag:?}");
            assert!(tag.len() <= 90, "{code}: {tag:?} is long");
            for word in [
                "incorrect",
                "mistaken",
                "contrary",
                "official",
                "edit ",
                "runtime",
                "enabled",
                "disabled",
                "frm",
            ] {
                assert!(
                    !tag.to_ascii_lowercase().contains(word),
                    "{code}: {tag:?} says {word:?}"
                );
            }
            let items = printed_items(code);
            let words: Vec<&str> = tag.split_whitespace().collect();
            for pair in words.windows(2) {
                if pair[0] == "item" {
                    let item = pair[1]
                        .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
                        .to_ascii_uppercase();
                    assert!(
                        items.contains(&item),
                        "{code}: {tag:?} names item {item}, which the form does not print"
                    );
                }
            }
        };
        let mut tags = 0;
        for (code, list) in conditions().as_object().unwrap() {
            for (key, condition) in list.as_object().unwrap() {
                let text = condition.as_str().unwrap();
                let tag = labels()["keys"][code.as_str()][key.as_str()]
                    .as_str()
                    .or_else(|| labels()["conditions"][code.as_str()][text].as_str())
                    .unwrap_or_else(|| panic!("{code}: no tag for {text:?}"));
                tags += 1;
                check(code, tag);
            }
        }
        assert!(tags > 100, "{tags}");
        // No tag for a condition or box the corpus no longer has.
        for (code, list) in labels()["conditions"].as_object().unwrap() {
            let current: Vec<&Value> = conditions()[code.as_str()]
                .as_object()
                .map(|o| o.values().collect())
                .unwrap_or_default();
            for text in list.as_object().unwrap().keys() {
                assert!(
                    current.iter().any(|c| c.as_str() == Some(text)),
                    "{code}: stale tag for {text:?}"
                );
            }
        }
        for (code, list) in labels()["keys"].as_object().unwrap() {
            for key in list.as_object().unwrap().keys() {
                assert!(
                    conditions()[code.as_str()].get(key).is_some(),
                    "{code}: stale tag for {key}"
                );
            }
        }
        // The review's corrections, by hand.
        for (code, text, tag) in [
            (
                "1601EQ",
                "Enabled only when Item 30 is negative; choices are mutually exclusive.",
                "Needs item 31 below zero (an over-remittance)",
            ),
            (
                "1606",
                "Item 36 is negative.",
                "Needs item 18 below zero (an over-remittance)",
            ),
            (
                "1706",
                "Item 20 indicates tax-treaty relief.",
                "Needs item 11 = Yes",
            ),
        ] {
            assert_eq!(labels()["conditions"][code][text], tag, "{code}");
        }
        assert_eq!(
            labels()["keys"]["1701Q"]["frm1701q:txt37A"],
            "Needs the graduated income tax rate and itemized deductions"
        );
        // PR 5: the spouse's column B names the spouse's own answer (item 25),
        // replacing "Spouse details can't be entered on this page yet".
        assert_eq!(
            labels()["keys"]["1701Q"]["frm1701q:txt36B"],
            "Needs item 25 = Graduated Rates"
        );
        assert_eq!(
            labels()["conditions"]["1701Q"]["Normal ATC transitions enable this for a non-compensation spouse; Edit incorrectly enables it even with no spouse."],
            "Needs item 20 other than II011 Compensation Income"
        );
    }
}
