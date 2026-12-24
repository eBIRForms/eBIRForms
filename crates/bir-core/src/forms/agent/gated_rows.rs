//! Gates for schedule and specification boxes whose own recompute clears a
//! typed value while the gate is shut.
//!
//! The gate test is deliberately the form's own compute: a probe is written
//! to the box's bound draft path, the draft is recomputed, and the box is
//! shut exactly when the form clears that probe. That keeps the page, the
//! assistant and a stored draft on the same rule as the official transition
//! instead of maintaining a second copy of every schedule condition. The
//! only exception is 1701's spouse employer-name box: it shares one stored
//! name with the taxpayer's box, so its probe also checks the row owner.
//!
//! A gate whose amounts the official page keeps while it shuts them states
//! its condition itself ([`explicit_closed`]). The schedules that share input
//! tax out by one item's sales are such ([`SalesInputTax`]): emptying the item
//! clears their two amounts in the writer, never in the recompute, so a
//! return that holds one without those sales stays as it is.

use serde_json::{Map, Value, json};
use std::cell::Cell;

thread_local! {
    static PROBE_COMPUTES: Cell<usize> = const { Cell::new(0) };
}

use crate::forms::agent::draft_locks::schedule4_2550m;
use crate::forms::agent::{self, AgentFormKind, Binding};
use crate::forms::form_1701::{Form1701Atc, Form1701Draft, Form1701Party};
use crate::forms::form_1701a::Form1701ADraft;
use crate::forms::form_1701ms::Form1701MsDraft;

#[derive(Clone, Copy)]
struct Gate {
    gate: &'static str,
    lock: &'static str,
    note: &'static str,
    cleared: &'static str,
}

const C1701_EMPLOYER_COMPENSATION: &str =
    "Schedule 1 applies only to compensation income (ATC II011, II013 or II016).";
const C1701_EMPLOYER_OWNER: &str =
    "Schedule 1 row 1 or 2 is marked for the taxpayer or the spouse.";
const C1701_EMPLOYER_TAXPAYER: &str =
    "The taxpayer's ATC is compensation income (ATC II011, II013 or II016).";
const C1701_EMPLOYER_SPOUSE: &str =
    "A joint return and the spouse's ATC is compensation income (ATC II011, II013 or II016).";
const C1701_EIGHT_ANY: &str = "Item 7 or Part IV Item 4 ATC is II015, II016 or II017 (8% IT rate).";
const C1701_FOREIGN: &str = "Part I Item 13 is Yes.";
const C1701_ITEMIZED_A: &str =
    "Item 7 ATC is II012, II013 or II014 and Item 21A is Itemized Deduction.";
const C1701_ITEMIZED_B: &str = "A joint return (Items 16 to 18), Part IV Item 4 is II012, II013 or II014 and Part IV Item 12A is Itemized Deduction.";
const C1701A_JOINT: &str = "A joint return: Item 16 Married, Item 17 Yes and Item 18 Joint Filing.";
const C1701A_AMENDED: &str = "Amended Return Yes.";
const C1701A_JOINT_FOREIGN: &str =
    "A joint return (Items 16 to 18) and the spouse's foreign-tax-credit answer Yes.";
const C1701A_GRADUATED: &str = "The column's ATC is II012, II013 or II014 (graduated rates).";
const C1701A_EIGHT: &str = "The column's ATC is II015, II016 or II017 (8% rate).";
const C1701A_FOREIGN: &str = "Item 13 is Yes.";
const C1701MS_COMPENSATION: &str = "Column A has compensation income at Item 11.";
const C1701MS_B1: &str = "Column A has business income at Item 11 and Graduated, Exempt or Special/Preferential Rate at Item 12.";
const C1701MS_ITEMIZED: &str = "Column A has business income at Item 11 and either Exempt or Special/Preferential Rate at Item 12, or Graduated there with Itemized Deduction at Item 17.";
const C1701MS_RELIEF: &str = "Item 12 column A is Exempt or Special/Preferential Rate.";
const C1701MS_EIGHT: &str =
    "Column A has business income at Item 11 and the 8% income tax rate at Item 12.";
const C1701MS_PREVIOUS: &str = "The return is amended or a short-period return.";
const C1706_CLASS_OTHER: &str = "Item 15 classification is Others.";
const C1706_NOT_FORECLOSURE: &str = "Schedule 2's transaction is not Foreclosure Sale.";
const C1707_TRANSACTION_OTHER: &str = "Item 9 transaction is Others.";
const C1707_INSTALLMENT: &str = "Item 9 transaction is Installment Sale.";
const C1702MX_AMENDED: &str = "Amended Return is Yes.";
const C1702MX_MCIT: &str = "MCIT applies to this return.";
const C1702RT_MCIT: &str = "MCIT applies to this return.";
const C1702RT_AMENDED: &str = "Amended Return is Yes.";
const C2000_OTHER: &str = "Item 11 names a creditor or debtor.";
const C2000_BALANCE: &str = "Amended Return is Yes.";
const C2552_RELIEF: &str = "Item 10 tax relief is Yes.";
const C_NAME_LINES: &str = "The registered name is one box, filled from the tax profile.";
const C_ADDRESS_LINES: &str = "The registered address is one box, filled from the tax profile.";

const G1701_SPOUSE_NAME: Gate = Gate {
    gate: "1701_spouse_employer_name",
    lock: C1701_EMPLOYER_COMPENSATION,
    note: "Schedule 1 is for compensation income of the spouse on a joint return.",
    cleared: "The spouse employer name was cleared: Schedule 1 applies only to compensation income on a joint return.",
};
const G1701_ITEM27_DESC: Gate = Gate {
    gate: "1701_schedule3_item27_description",
    lock: C1701_EIGHT_ANY,
    note: "Schedule 3 item 27 is for the 8% rate.",
    cleared: "The Schedule 3 item 27 description was cleared: it applies only to the 8% rate.",
};
const G1701_FOREIGN: Gate = Gate {
    gate: "1701_foreign_tax_number",
    lock: C1701_FOREIGN,
    note: "Item 14 needs Part I Item 13 Yes.",
    cleared: "The foreign tax number was cleared: Item 13 is not Yes.",
};
const G1701_SCHED5_A: Gate = Gate {
    gate: "1701_schedule5_taxpayer",
    lock: C1701_ITEMIZED_A,
    note: "Schedule 5 needs graduated rates with itemized deductions.",
    cleared: "Schedule 5 was cleared: it applies only to graduated rates with itemized deductions.",
};
const G1701_SCHED5_B: Gate = Gate {
    gate: "1701_schedule5_spouse",
    lock: C1701_ITEMIZED_B,
    note: "Schedule 5 column B needs a joint return, graduated rates and itemized deductions.",
    cleared: "Schedule 5 column B was cleared: it needs a joint return, graduated rates and itemized deductions.",
};
const G1701A_JOINT: Gate = Gate {
    gate: "1701a_joint_column",
    lock: C1701A_JOINT,
    note: "Column B is for a joint return.",
    cleared: "Column B was cleared: it applies only to a joint return.",
};
const G1701A_AMENDED: Gate = Gate {
    gate: "1701a_amended",
    lock: C1701A_AMENDED,
    note: "This credit is for an amended return.",
    cleared: "This credit was cleared: this is not an amended return.",
};
const G1701A_JOINT_FOREIGN: Gate = Gate {
    gate: "1701a_joint_foreign",
    lock: C1701A_JOINT_FOREIGN,
    note: "This credit needs a joint return and the spouse's foreign-tax-credit answer Yes.",
    cleared: "This credit was cleared: it needs a joint return and the spouse's foreign-tax-credit answer Yes.",
};
const G1701A_GRADUATED: Gate = Gate {
    gate: "1701a_graduated_schedule",
    lock: C1701A_GRADUATED,
    note: "This schedule applies only to graduated rates.",
    cleared: "This schedule was cleared: it applies only to graduated rates.",
};
const G1701A_EIGHT: Gate = Gate {
    gate: "1701a_eight_percent_schedule",
    lock: C1701A_EIGHT,
    note: "This schedule applies only to the 8% rate.",
    cleared: "This schedule was cleared: it applies only to the 8% rate.",
};
const G1701A_FOREIGN: Gate = Gate {
    gate: "1701a_foreign_tax_number",
    lock: C1701A_FOREIGN,
    note: "Item 14 needs Item 13 Yes.",
    cleared: "The foreign tax number was cleared: Item 13 is not Yes.",
};
const G1701MS_COMPENSATION: Gate = Gate {
    gate: "1701ms_schedule_a",
    lock: C1701MS_COMPENSATION,
    note: "Schedule A is for compensation income.",
    cleared: "Schedule A was cleared: it applies only to compensation income.",
};
const G1701MS_B1: Gate = Gate {
    gate: "1701ms_schedule_b1",
    lock: C1701MS_B1,
    note: "Schedule B1 needs business income at graduated, exempt or special rates.",
    cleared: "Schedule B1 was cleared: it needs business income at graduated, exempt or special rates.",
};
const G1701MS_ITEMIZED: Gate = Gate {
    gate: "1701ms_itemized",
    lock: C1701MS_ITEMIZED,
    note: "This deduction needs business income at exempt, special or graduated itemized rates.",
    cleared: "This deduction was cleared: it needs business income at exempt, special or graduated itemized rates.",
};
const G1701MS_RELIEF: Gate = Gate {
    gate: "1701ms_relief_items",
    lock: C1701MS_RELIEF,
    note: "Items 13 to 16 are for exempt or special/preferential rate income.",
    cleared: "Items 13 to 16 were cleared: they apply only to exempt or special/preferential rate income.",
};
const G1701MS_EIGHT: Gate = Gate {
    gate: "1701ms_eight_percent_schedule",
    lock: C1701MS_EIGHT,
    note: "Schedule B2 is for the 8% rate.",
    cleared: "Schedule B2 was cleared: it applies only to the 8% rate.",
};
const G1701MS_PREVIOUS: Gate = Gate {
    gate: "1701ms_previous_payment",
    lock: C1701MS_PREVIOUS,
    note: "Part V Item 6 is for an amended or short-period return.",
    cleared: "Part V Item 6 was cleared: the return is not amended or a short-period return.",
};
const G1706_CLASS_OTHER: Gate = Gate {
    gate: "1706_property_class_other",
    lock: C1706_CLASS_OTHER,
    note: "The property-class detail needs Item 15 Others.",
    cleared: "The property-class detail was cleared: Item 15 is not Others.",
};
const G1706_OWN_FMV: Gate = Gate {
    gate: "1706_own_fair_market_value",
    lock: C1706_NOT_FORECLOSURE,
    note: "On a foreclosure sale this comes from Schedule 1.",
    cleared: "The amount typed in Schedule 4 item 1B was cleared: on a foreclosure sale it comes from Schedule 1.",
};
const G1707_TRANSACTION_OTHER: Gate = Gate {
    gate: "1707_transaction_other",
    lock: C1707_TRANSACTION_OTHER,
    note: "The transaction detail needs Item 9 Others.",
    cleared: "The transaction detail was cleared: Item 9 is not Others.",
};
const G1707_INSTALLMENT: Gate = Gate {
    gate: "1707_installment_schedule",
    lock: C1707_INSTALLMENT,
    note: "Schedule 1 is for an installment sale.",
    cleared: "Schedule 1 was cleared: Item 9 is not Installment Sale.",
};
const G1702MX_REGIME: Gate = Gate {
    gate: "1702mx_schedule3_item27",
    lock: C1702MX_AMENDED,
    note: "Schedule 3 item 27 is for an amended return.",
    cleared: "Schedule 3 item 27 was cleared: this is not an amended return.",
};
const G1702MX_MCIT: Gate = Gate {
    gate: "1702mx_schedule9_mcit",
    lock: C1702MX_MCIT,
    note: "Schedule 9 applies only when MCIT applies.",
    cleared: "Schedule 9 was cleared: MCIT does not apply.",
};
const G1702RT_MCIT: Gate = Gate {
    gate: "1702rt_mcit_rows",
    lock: C1702RT_MCIT,
    note: "This MCIT entry applies only when MCIT applies.",
    cleared: "This MCIT entry was cleared: MCIT does not apply.",
};
const G1702RT_AMENDED: Gate = Gate {
    gate: "1702rt_previous_payment",
    lock: C1702RT_AMENDED,
    note: "Item 51 is for an amended return.",
    cleared: "Item 51 was cleared: this is not an amended return.",
};
const G2000_OTHER: Gate = Gate {
    gate: "2000_other_party_name",
    lock: C2000_OTHER,
    note: "The other-party details need Item 11 Creditor or Debtor.",
    cleared: "The other-party details were cleared: Item 11 names no other party.",
};
const G2000_BALANCE: Gate = Gate {
    gate: "2000_balance_carried_over",
    lock: C2000_BALANCE,
    note: "Item 15A is for an amended return.",
    cleared: "Item 15A was cleared: this is not an amended return.",
};
/// The lines a registered name or address goes on over (`profile_lines`).
const G_NAME_LINES: Gate = Gate {
    gate: "registered_name_lines",
    lock: C_NAME_LINES,
    note: "The registered name prints over these lines by itself.",
    cleared: "Item 8 held other text under the registered name. It was removed: the registered name comes from the tax profile.",
};
const G_ADDRESS_LINES: Gate = Gate {
    gate: "registered_address_lines",
    lock: C_ADDRESS_LINES,
    note: "The registered address prints over these lines by itself.",
    cleared: "Item 9 held other text under the registered address. It was removed: the registered address comes from the tax profile.",
};
const G2552_RELIEF: Gate = Gate {
    gate: "2552_tax_relief_specification",
    lock: C2552_RELIEF,
    note: "Item 10A needs Item 10 Yes.",
    cleared: "The tax-relief specification was cleared: Item 10 is not Yes.",
};

/// A schedule that shares input tax out by the sales of one item. The official
/// page takes its two amounts only while that item is above zero, and shows
/// the item again in a box of the schedule that takes no typing. It only
/// shuts the two boxes, so a saved return may hold an amount there that
/// counts in the tax: both stay open while one does, to correct or empty it.
pub struct SalesInputTax {
    form: &'static str,
    /// The item, and its amount in the draft.
    sales: &'static str,
    sales_path: &'static str,
    /// The schedule's box that shows the item again.
    pub copy: &'static str,
    /// The boxes the input tax is typed in, for these sales alone and for no
    /// one sale, and their amounts in the draft.
    pub boxes: [&'static str; 2],
    paths: [&'static str; 2],
    gate: Gate,
}

static SALES_INPUT_TAX: [SalesInputTax; 3] = [
    // showSched4 and showSched5 open the schedule's window only with the item
    // above zero, copy it in and disable the copy (BIR-Form2550M.hta
    // :5158-5179, :5272-5291).
    SalesInputTax {
        form: "2550M",
        sales: "frm2550m:txtTax13A",
        sales_path: "/sales_to_government",
        copy: "txtTaxableSaleSched4",
        boxes: schedule4_2550m::KEYS,
        paths: [
            "/schedule_4/direct_input_tax",
            "/schedule_4/not_direct_input_tax",
        ],
        gate: Gate {
            gate: "2550m_schedule4_input_tax",
            lock: "opens with an amount in Item 13A, Sales to Government.",
            note: "Opens with an amount in Item 13A, Sales to Government.",
            cleared: "The input tax typed in Schedule 4 was cleared: Item 13A, Sales to Government, has no amount.",
        },
    },
    SalesInputTax {
        form: "2550M",
        sales: "frm2550m:txtTax15",
        sales_path: "/exempt_sales",
        copy: "txtTotSaleSched5",
        boxes: ["txtinputtaxSched5", "txtAmountInputnotDirectSched5"],
        paths: [
            "/schedule_5/direct_input_tax",
            "/schedule_5/not_direct_input_tax",
        ],
        gate: Gate {
            gate: "2550m_schedule5_input_tax",
            lock: "opens with an amount in Item 15, Exempt Sales/Receipts.",
            note: "Opens with an amount in Item 15, Exempt Sales/Receipts.",
            cleared: "The input tax typed in Schedule 5 was cleared: Item 15, Exempt Sales/Receipts, has no amount.",
        },
    },
    // enableDataInput opens both boxes while Item 33 is above zero and only
    // greys them otherwise (BIR-Form2550Qv2024.hta :6292-6300).
    SalesInputTax {
        form: "2550Q",
        sales: "frm2550qv2024:exemptSales",
        sales_path: "/part_iv/item_33a_exempt_sales",
        copy: "frm2550qv2024:sched2VatExemptSale",
        boxes: [
            "frm2550qv2024:sched2InputTaxDirect",
            "frm2550qv2024:sched2AmountInputTax",
        ],
        paths: [
            "/schedule_2/input_tax_directly_attributable_to_exempt_sales",
            "/schedule_2/input_tax_not_directly_attributable",
        ],
        gate: Gate {
            gate: "2550q_exempt_input_tax",
            lock: "opens with an amount in Item 33, Exempt Sales.",
            note: "Opens with an amount in Item 33, Exempt Sales.",
            cleared: "The input tax typed in Schedule 2 was cleared: Item 33, Exempt Sales, has no amount.",
        },
    },
];

impl SalesInputTax {
    /// The schedule `key` takes an input tax of.
    pub fn of_box(form: &str, key: &str) -> Option<&'static Self> {
        SALES_INPUT_TAX
            .iter()
            .find(|schedule| schedule.form == form && schedule.boxes.contains(&key))
    }

    /// The schedule whose item is `key`.
    pub fn of_sales(form: &str, key: &str) -> Option<&'static Self> {
        SALES_INPUT_TAX
            .iter()
            .find(|schedule| schedule.form == form && schedule.sales == key)
    }

    /// The schedule a clearing names by its gate.
    pub fn of_gate(gate: &str) -> Option<&'static Self> {
        SALES_INPUT_TAX
            .iter()
            .find(|schedule| schedule.gate.gate == gate)
    }

    /// Every input tax box of `form`.
    pub fn boxes_of(form: &str) -> impl Iterator<Item = &'static str> {
        SALES_INPUT_TAX
            .iter()
            .filter(move |schedule| schedule.form == form)
            .flat_map(|schedule| schedule.boxes)
    }

    /// Whether the item is above zero.
    pub fn has_sales(&self, draft: &Value) -> bool {
        amount(draft, self.sales_path) >= 0.005
    }

    fn closed(&self, draft: &Value) -> bool {
        !self.has_sales(draft)
            && self
                .paths
                .iter()
                .all(|path| amount(draft, path).abs() < 0.005)
    }
}

fn amount(draft: &Value, path: &str) -> f64 {
    draft.pointer(path).and_then(Value::as_f64).unwrap_or(0.0)
}

fn prefixed<'a>(key: &'a str, prefix: &str) -> Option<&'a str> {
    key.strip_prefix(prefix)
}

/// The gate `key` belongs to, or `None` for an ungated box.
fn gate_of(form: &str, key: &str) -> Option<Gate> {
    match key {
        "frm1702RT:txtPg1Pt1I8Name2"
        | "frm1702RT:txtPg1Pt1I8Name3"
        | "frm1702MX:txtPg1Pt1I9RegisteredName2"
        | "frm1702MX:txtPg1Pt1I9RegisteredName3" => return Some(G_NAME_LINES),
        "frm1702RT:txtPg1Pt1I9Address2"
        | "frm1702RT:txtPg1Pt1I9Address3"
        | "frm1702MX:txtPg1Pt1I10RegisteredAddress2"
        | "frm1702MX:txtPg1Pt1I10RegisteredAddress3"
        | "frm1601c:txtAddress2" => return Some(G_ADDRESS_LINES),
        _ => {}
    }
    match form {
        "1701" => {
            if matches!(
                key,
                "frm1701:txtPg2IShed1a_1SName"
                    | "frm1701:txtPg2IShed2a_2SName"
                    | "frm1701:txtPg2IShed1a_1TPName"
                    | "frm1701:txtPg2IShed2a_2TPName"
            ) {
                return Some(G1701_SPOUSE_NAME);
            }
            if key == "frm1701:txtPg3IShed3_27Desc" {
                return Some(G1701_ITEM27_DESC);
            }
            if key == "frm1701:txtPg1I14ForeignTaxNumber" {
                return Some(G1701_FOREIGN);
            }
            let rest = prefixed(key, "frm1701:txtPg3IShed5_")?;
            if rest.starts_with('1') || rest.starts_with('2') {
                return Some(G1701_SCHED5_A);
            }
            if rest.starts_with('4') || rest.starts_with('5') {
                return Some(G1701_SCHED5_B);
            }
            None
        }
        "1701A" => {
            let rest = prefixed(key, "frm1701A:txt")?;
            if rest == "ForeignTaxNumber" {
                return Some(G1701A_FOREIGN);
            }
            if rest == "23B" {
                return Some(G1701A_JOINT);
            }
            if rest == "61B" {
                return Some(G1701A_AMENDED);
            }
            if rest == "62B" {
                return Some(G1701A_JOINT_FOREIGN);
            }
            if matches!(rest, "57B" | "58B" | "59B" | "60B" | "63B") {
                return Some(G1701A_JOINT);
            }
            if matches!(
                rest,
                "36A"
                    | "36B"
                    | "37A"
                    | "37B"
                    | "41A"
                    | "41B"
                    | "41Desc"
                    | "42A"
                    | "42B"
                    | "42Desc"
                    | "43A"
                    | "43B"
            ) {
                return Some(G1701A_GRADUATED);
            }
            if matches!(
                rest,
                "47A"
                    | "47B"
                    | "48A"
                    | "48B"
                    | "50A"
                    | "50B"
                    | "50Desc"
                    | "51A"
                    | "51B"
                    | "51Desc"
                    | "54A"
                    | "54B"
            ) {
                return Some(G1701A_EIGHT);
            }
            None
        }
        "1701MS" => {
            let rest = prefixed(key, "frm1701MS:txt")?;
            match rest {
                "Grossa" => Some(G1701MS_COMPENSATION),
                "SalesRevenueNo5a" | "SalesReturnsNo6a" => Some(G1701MS_B1),
                "CostofSalesNo8a"
                | "AllowableItemizedDeductionsNo10a"
                | "NetOperatingLossNo10a" => Some(G1701MS_ITEMIZED),
                "TaxpayerNo13a" | "TaxpayerNo14a" | "TaxpayerNo15a" | "TaxpayerNo16a"
                | "TaxpayerNo16a1" => Some(G1701MS_RELIEF),
                "SalesRevenuesFeesANo19a" => Some(G1701MS_EIGHT),
                "TaxPaidPreviouslyFiledNo6a" | "TaxPaidPreviouslyFiledNo6b" => {
                    Some(G1701MS_PREVIOUS)
                }
                _ => None,
            }
        }
        "1706" => match key {
            "frm1706:j_id391:_7" => Some(G1706_CLASS_OTHER),
            "frm1706:txtFMVLI" => Some(G1706_OWN_FMV),
            _ => None,
        },
        "1707" => {
            if key == "frm1707:txtPg1I9TransDescSpec" {
                return Some(G1707_TRANSACTION_OTHER);
            }
            let rest = prefixed(key, "frm1707:txtPg2P4Sch1I")?;
            if [
                "1SellPrice",
                "2CostExpense",
                "3AssumMortgage",
                "4NumInstallments",
                "5InstallmentAmt",
                "8DateCollection",
                "9TotCollection",
            ]
            .contains(&rest)
            {
                return Some(G1707_INSTALLMENT);
            }
            None
        }
        "1702MX" => {
            if key.starts_with("frm1702MX:txtPg2Sc3It27") {
                return Some(G1702MX_REGIME);
            }
            if key.starts_with("frm1702MX:txtPg7Sc9I") {
                return Some(G1702MX_MCIT);
            }
            None
        }
        "1702RT" => {
            if key == "frm1702RT:txtPg2Pt4I45IncomeTaxPaymentUnderMCIT"
                || (key.starts_with("frm1702RT:txtPg4Sc4I") && !key.ends_with("C4"))
            {
                return Some(G1702RT_MCIT);
            }
            if key == "frm1702RT:txtPg2Pt4I51TaxPaidInReturn" {
                return Some(G1702RT_AMENDED);
            }
            None
        }
        "2000" => match key {
            "frm2000:txtOtherName" | "frm2000:txtOtherTIN" => Some(G2000_OTHER),
            "frm2000:txtTax15A" => Some(G2000_BALANCE),
            _ => None,
        },
        "2550M" | "2550Q" => SalesInputTax::of_box(form, key).map(|schedule| schedule.gate),
        "2552" if key == "frm2552:txtPg1Pt1I10TaxReliefSpec" => Some(G2552_RELIEF),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum ProbeKind {
    Text,
    Amount,
    Whole,
}

fn binding_path(binding: &Binding) -> Option<(&str, ProbeKind)> {
    match binding {
        Binding::Text { path, .. } => Some((path, ProbeKind::Text)),
        Binding::Amount { path, .. } => Some((path, ProbeKind::Amount)),
        Binding::Whole { path, .. } => Some((path, ProbeKind::Whole)),
        Binding::Choice { .. } => None,
    }
}

fn set_path(root: &mut Value, path: &str, probe: Value) -> bool {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    let Some((last, parents)) = parts.split_last() else {
        return false;
    };
    let mut current = root;
    for part in parents {
        let numeric = part.parse::<usize>().ok();
        current = match (numeric, current) {
            (Some(index), Value::Array(rows)) => {
                if rows.len() <= index {
                    rows.resize(index + 1, Value::Null);
                }
                &mut rows[index]
            }
            (_, Value::Object(map)) => map
                .entry((*part).to_string())
                .or_insert_with(|| Value::Object(Map::new())),
            _ => return false,
        };
    }
    match (last.parse::<usize>().ok(), current) {
        (Some(index), Value::Array(rows)) => {
            if rows.len() <= index {
                rows.resize(index + 1, Value::Null);
            }
            rows[index] = probe;
        }
        (_, Value::Object(map)) => {
            map.insert((*last).to_string(), probe);
        }
        _ => return false,
    }
    true
}

fn nothing(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => {
            let text = text.trim();
            text.is_empty() || text.parse::<f64>().is_ok_and(|n| n.abs() < 0.005)
        }
        Value::Number(n) => n.as_f64().unwrap_or(0.0).abs() < 0.005,
        Value::Bool(on) => !on,
        other => other.as_str().is_none_or(|text| text.trim().is_empty()),
    }
}

fn empty_for_kind(value: &Value, probe_kind: ProbeKind) -> bool {
    match probe_kind {
        ProbeKind::Text => match value {
            Value::Null => true,
            Value::String(text) => text.trim().is_empty(),
            _ => false,
        },
        ProbeKind::Amount | ProbeKind::Whole => nothing(value),
    }
}

/// 1701's spouse employer-name box is open only when its row is marked for
/// a spouse whose ATC is compensation income on a joint return.
fn employer_name_lock_reason(draft: &Value, key: &str) -> Option<&'static str> {
    let Ok(form) = serde_json::from_value::<Form1701Draft>(draft.clone()) else {
        return Some(C1701_EMPLOYER_COMPENSATION);
    };
    let index = if key.contains("Shed1a") { 0 } else { 1 };
    let compensation = |atc| {
        matches!(
            atc,
            Some(Form1701Atc::Ii011 | Form1701Atc::Ii013 | Form1701Atc::Ii016)
        )
    };
    let Some(owner) = form.employers.get(index).and_then(|row| row.owner) else {
        return Some(C1701_EMPLOYER_OWNER);
    };
    match owner {
        Form1701Party::Taxpayer => (!compensation(form.atc)).then_some(C1701_EMPLOYER_TAXPAYER),
        Form1701Party::Spouse => (!(form.spouse_column_active() && compensation(form.spouse.atc)))
            .then_some(C1701_EMPLOYER_SPOUSE),
    }
}

/// Gates whose official runtime condition is explicit. Probing the model's
/// recompute is wrong for these boxes: their values are kept while disabled,
/// so the probe would call the shut box open.
fn explicit_closed(gate: Gate, draft: &Value, key: &str) -> Option<bool> {
    match gate.gate {
        // One text on the first line, whatever the return answers.
        "registered_name_lines" | "registered_address_lines" => Some(true),
        "2000_balance_carried_over" | "1702mx_schedule3_item27" => {
            Some(draft["is_amended"] != true)
        }
        "1701ms_previous_payment" => serde_json::from_value::<Form1701MsDraft>(draft.clone())
            .ok()
            .map(|form| {
                let period_open = form.is_amended || form.is_short_period;
                if key.ends_with("No6b") {
                    !(period_open && form.is_joint())
                } else {
                    !period_open
                }
            }),
        // enableAllControl opens Items 61A/61B on Amended Return Yes without a
        // joint-filing condition (BIR-Form1701A.hta :6061-6064); the spouse
        // column's own joint gate governs the other column-B boxes.
        "1701a_amended" => serde_json::from_value::<Form1701ADraft>(draft.clone())
            .ok()
            .map(|form| !form.is_amended),
        other => SalesInputTax::of_gate(other).map(|schedule| schedule.closed(draft)),
    }
}

/// Whether the form's own recompute clears a valid probe at `key`'s path.
fn probe_closed(kind: AgentFormKind, draft: &Value, key: &str) -> bool {
    let Some(bound) = kind.definition().bindings.get(key) else {
        return false;
    };
    let Some((path, probe_kind)) = binding_path(&bound.binding) else {
        return false;
    };
    let mut copy = draft.clone();
    let probe = match probe_kind {
        ProbeKind::Text => json!("PROBE"),
        ProbeKind::Amount => json!(42.0),
        ProbeKind::Whole => json!(42),
    };
    if !set_path(&mut copy, path, probe) {
        false
    } else {
        PROBE_COMPUTES.with(|count| count.set(count.get() + 1));
        if agent::compute(kind, &mut copy).is_err() {
            false
        } else {
            copy.pointer(path)
                .is_none_or(|value| empty_for_kind(value, probe_kind))
        }
    }
}

fn lock_reason_cached(kind: AgentFormKind, draft: &Value, key: &str) -> Option<&'static str> {
    let gate = gate_of(kind.form_code(), key)?;
    if gate.gate == G1701_SPOUSE_NAME.gate {
        return employer_name_lock_reason(draft, key);
    }
    // 2550M's Schedule 4 is over after its last month, whatever Item 13A holds.
    if kind.form_code() == "2550M"
        && schedule4_2550m::KEYS.contains(&key)
        && let Some(ended) = schedule4_2550m::lock_reason(draft)
    {
        return Some(ended);
    }
    let closed =
        explicit_closed(gate, draft, key).unwrap_or_else(|| probe_closed(kind, draft, key));
    closed.then_some(gate.lock)
}

/// The reviewed lock reason for a shut gated row box.
pub fn lock_reason(kind: AgentFormKind, draft: &Value, key: &str) -> Option<&'static str> {
    lock_reason_cached(kind, draft, key)
}

/// Every gated row key of `form`, for the page's locks.
pub fn keys(kind: AgentFormKind) -> Vec<&'static str> {
    kind.definition()
        .bindings
        .keys()
        .filter_map(|key| gate_of(kind.form_code(), key).map(|_| key.as_str()))
        .collect()
}

/// Add this layer's locks to `locks`.
pub fn relock(
    kind: AgentFormKind,
    draft: &Value,
    locks: &mut Map<String, Value>,
    only: Option<&str>,
) {
    for key in keys(kind) {
        if only.is_some_and(|wanted| wanted != key) {
            continue;
        }
        // Open is silence here, never removal: another layer may own a lock
        // on the same key (a computed total, for example). This layer only
        // adds the gate's reason while the gate is shut.
        if let Some(reason) = lock_reason_cached(kind, draft, key) {
            locks.insert(key.to_string(), json!(reason));
        }
    }
}

/// This layer's locks as a fill leaves them (`null` opens the box).
pub fn live_locks(kind: AgentFormKind, draft: &Value) -> Map<String, Value> {
    let mut locks = Map::new();
    for key in keys(kind) {
        locks.insert(
            key.to_string(),
            lock_reason_cached(kind, draft, key).map_or(Value::Null, |reason| json!(reason)),
        );
    }
    locks
}

/// The longer sentence drawn under a locked box, looked up by the box
/// itself. Reasons are shared across forms, so the reason string is never
/// enough to choose the note.
pub fn lock_note(form: &str, key: &str, reason: &str) -> Option<&'static str> {
    let gate = gate_of(form, key)?;
    if gate.gate == G1701_SPOUSE_NAME.gate {
        return match reason {
            C1701_EMPLOYER_OWNER => {
                Some("Schedule 1 needs the row marked for the taxpayer or the spouse.")
            }
            C1701_EMPLOYER_TAXPAYER => {
                Some("Schedule 1 is for compensation income of the taxpayer.")
            }
            C1701_EMPLOYER_SPOUSE | C1701_EMPLOYER_COMPENSATION => Some(gate.note),
            _ => None,
        };
    }
    // Reasons are shared across forms and layers. A note belongs to this
    // gate only when this gate itself produced that reason; another lock on
    // the same box keeps its own layer's note.
    (reason == gate.lock).then_some(gate.note)
}

/// One clearing a save or fill just made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clearance {
    pub gate: String,
    pub text: String,
    pub keys: Vec<&'static str>,
}

type RowLine = (&'static str, &'static str);
type ClearanceUnit = (String, Gate, Vec<&'static str>, Option<RowLine>);

/// The stable printed-line identity of a row box, never its transient vector
/// index. These schedules have fixed printed lines; when a row moves in a
/// compacting table the identity belongs to the row content, not to the key
/// position it moved into.
fn row_line(form: &str, key: &str) -> Option<(&'static str, &'static str)> {
    match form {
        "1701" => {
            if key.contains("Shed1a_1") {
                return Some(("employer-line-1", "1"));
            }
            if key.contains("Shed2a_2") {
                return Some(("employer-line-2", "2"));
            }
            let rest = key.strip_prefix("frm1701:txtPg3IShed5_")?;
            match rest.chars().next()? {
                '1' => Some(("schedule5-line-1", "1")),
                '2' => Some(("schedule5-line-2", "2")),
                '4' => Some(("schedule5-line-4", "4")),
                '5' => Some(("schedule5-line-5", "5")),
                _ => None,
            }
        }
        "1702MX" => {
            let rest = key.strip_prefix("frm1702MX:txtPg7Sc9I")?;
            match rest.chars().next()? {
                '1' => Some(("mcit-line-1", "1")),
                '2' => Some(("mcit-line-2", "2")),
                '3' => Some(("mcit-line-3", "3")),
                _ => None,
            }
        }
        "1702RT" => {
            let rest = key.strip_prefix("frm1702RT:txtPg4Sc4I")?;
            match rest.chars().next()? {
                '1' => Some(("mcit-line-1", "1")),
                '2' => Some(("mcit-line-2", "2")),
                '3' => Some(("mcit-line-3", "3")),
                _ => None,
            }
        }
        _ => None,
    }
}

fn row_cleared_text(gate: Gate, line: &str, owner: Option<Form1701Party>) -> String {
    match gate.gate {
        "1701_spouse_employer_name" if owner == Some(Form1701Party::Taxpayer) => format!(
            "Employer row {line} was cleared: Schedule 1 applies only to compensation income of the taxpayer."
        ),
        "1701_spouse_employer_name" => format!(
            "Employer row {line} was cleared: Schedule 1 applies only to compensation income on a joint return."
        ),
        "1701_schedule5_taxpayer" | "1701_schedule5_spouse" => format!(
            "Schedule 5 row {line} was cleared: it applies only to graduated rates with itemized deductions."
        ),
        "1702mx_schedule9_mcit" => {
            format!("Schedule 9 row {line} was cleared: MCIT does not apply.")
        }
        "1702rt_mcit_rows" => {
            format!("Schedule 4 row {line} was cleared: MCIT does not apply.")
        }
        _ => format!("{} Row {line}.", gate.cleared),
    }
}

fn employer_row_index(key: &str) -> Option<usize> {
    if key.contains("Shed1a_1") || key.contains("Shed1c_1") {
        Some(0)
    } else if key.contains("Shed2a_2") || key.contains("Shed1c_2") {
        Some(1)
    } else {
        None
    }
}

fn employer_row_content(row: &Value) -> bool {
    row.get("owner").is_some_and(|owner| !owner.is_null())
        || row
            .get("employer_name")
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty())
        || row
            .get("employer_tin")
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty())
        || ["compensation_income", "tax_withheld"].iter().any(|field| {
            row.get(field)
                .and_then(Value::as_f64)
                .is_some_and(|amount| amount.abs() >= 0.005)
        })
}

fn employer_row(draft: &Value, index: usize) -> Option<&Value> {
    draft.get("employers")?.as_array()?.get(index)
}

fn employer_row_name_content(row: &Value) -> bool {
    row.get("employer_name")
        .and_then(Value::as_str)
        .is_some_and(|text| !text.trim().is_empty())
}

fn employer_row_owner(draft: &Value, index: usize) -> Option<Form1701Party> {
    match employer_row(draft, index)?.get("owner")?.as_str()? {
        "Taxpayer" => Some(Form1701Party::Taxpayer),
        "Spouse" => Some(Form1701Party::Spouse),
        _ => None,
    }
}

fn employer_owner_switched(before: &Value, after: &Value, index: usize) -> bool {
    matches!(
        employer_row_owner(before, index),
        Some(Form1701Party::Taxpayer | Form1701Party::Spouse)
    ) && matches!(
        employer_row_owner(after, index),
        Some(Form1701Party::Taxpayer | Form1701Party::Spouse)
    ) && employer_row_owner(before, index) != employer_row_owner(after, index)
}

/// Whether the filer edited the name or address box of this return: its later
/// lines were then part of the one text typed there, not other text.
fn lines_edited(form: &str, gate: Gate, before: &Value) -> bool {
    use crate::forms::profile_lines as lines;
    let keys = match (form, gate.gate == G_NAME_LINES.gate) {
        ("1702RT", true) => lines::NAME_1702RT,
        ("1702RT", false) => lines::ADDRESS_1702RT,
        ("1702MX", true) => lines::NAME_1702MX,
        ("1702MX", false) => lines::ADDRESS_1702MX,
        ("1601C", false) => lines::ADDRESS_1601C,
        _ => return false,
    };
    before["profile_edits"].as_array().is_some_and(|edits| {
        edits
            .iter()
            .filter_map(Value::as_str)
            .any(|edit| keys.contains(&edit))
    })
}

/// Whether `text`, on a later line of a name or address, is still in the
/// return: the first line holds the whole text now, or already held it.
fn on_the_first_line(form: &str, gate: Gate, after: &Value, text: &str) -> bool {
    let name = gate.gate == G_NAME_LINES.gate;
    let path = match form {
        "1702RT" if name => "/registered_name_lines/0",
        "1702RT" => "/registered_address_lines/0",
        _ if name => "/taxpayer_name",
        _ => "/registered_address",
    };
    after
        .pointer(path)
        .and_then(Value::as_str)
        .is_some_and(|whole| whole.to_uppercase().contains(&text.trim().to_uppercase()))
}

/// Registered clearings whose target paths went from held content to blank
/// or zero while their gate is shut after the write. A schedule row is a
/// clearance unit of its own, keyed by its stable printed-line id; scalar
/// boxes of one gate stay one unit.
pub fn clearances(kind: AgentFormKind, before: &Value, after: &Value) -> Vec<Clearance> {
    let mut units: Vec<ClearanceUnit> = Vec::new();
    for key in kind.definition().bindings.keys() {
        let Some(gate) = gate_of(kind.form_code(), key) else {
            continue;
        };
        let line = row_line(kind.form_code(), key);
        let unit_gate = line.map_or_else(
            || gate.gate.to_string(),
            |(row_id, _)| format!("{}:{row_id}", gate.gate),
        );
        if let Some((_, _, keys, _)) = units.iter_mut().find(|(name, _, _, _)| *name == unit_gate) {
            keys.push(key.as_str());
        } else {
            units.push((unit_gate, gate, vec![key.as_str()], line));
        }
    }

    let mut cleared = Vec::new();
    for (unit_gate, gate, keys, line) in units {
        let cleared_keys: Vec<&'static str> = keys
            .iter()
            .copied()
            .filter(|key| {
                if gate.gate == G1701_SPOUSE_NAME.gate
                    && let Some(index) = employer_row_index(key)
                {
                    let switched = employer_owner_switched(before, after, index);
                    let held = if switched {
                        employer_row(before, index).is_some_and(employer_row_name_content)
                    } else {
                        employer_row(before, index).is_some_and(employer_row_content)
                    };
                    let gone = if switched {
                        employer_row(after, index).is_none_or(|row| !employer_row_name_content(row))
                    } else {
                        employer_row(after, index).is_none_or(|row| !employer_row_content(row))
                    };
                    return held
                        && gone
                        && (switched || lock_reason_cached(kind, after, key).is_some());
                }
                let Some(bound) = kind.definition().bindings.get(*key) else {
                    return false;
                };
                let Some((path, probe_kind)) = binding_path(&bound.binding) else {
                    return false;
                };
                let held = before
                    .pointer(path)
                    .is_some_and(|value| !empty_for_kind(value, probe_kind));
                let gone = after
                    .pointer(path)
                    .is_none_or(|value| empty_for_kind(value, probe_kind));
                let form = kind.form_code();
                // The filer's own emptying can shut an input tax box too: only
                // what goes with the item's sales is a clearing.
                if SalesInputTax::of_gate(gate.gate).is_some_and(|schedule| {
                    !schedule.has_sales(before) || schedule.has_sales(after)
                }) {
                    return false;
                }
                if matches!(
                    gate.gate,
                    "registered_name_lines" | "registered_address_lines"
                ) && (lines_edited(form, gate, before)
                    || before
                        .pointer(path)
                        .and_then(Value::as_str)
                        .is_some_and(|text| on_the_first_line(form, gate, after, text)))
                {
                    return false;
                }
                held && gone && lock_reason_cached(kind, after, key).is_some()
            })
            .collect();
        if !cleared_keys.is_empty() {
            let text = line.map_or_else(
                || gate.cleared.to_string(),
                |(_, printed_line)| {
                    let index = keys.first().and_then(|key| employer_row_index(key));
                    if gate.gate == G1701_SPOUSE_NAME.gate
                        && index.is_some_and(|index| employer_owner_switched(before, after, index))
                    {
                        let owner = match index.and_then(|index| employer_row_owner(after, index)) {
                            Some(Form1701Party::Taxpayer) => "taxpayer",
                            _ => "spouse",
                        };
                        format!("Employer row {printed_line}'s employer name was cleared when the row was marked for the {owner}.")
                    } else {
                        let owner = index.and_then(|index| employer_row_owner(before, index));
                        row_cleared_text(gate, printed_line, owner)
                    }
                },
            );
            cleared.push(Clearance {
                gate: unit_gate,
                text,
                keys: cleared_keys,
            });
        }
    }
    cleared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_probe_recomputes_for_each_lookup() {
        let draft = json!({});
        PROBE_COMPUTES.with(|count| count.set(0));
        for _ in 0..2 {
            let _ = lock_reason(
                AgentFormKind::Queueable(crate::forms::queueable::QueueableKind::Form1701A),
                &draft,
                "frm1701A:txtForeignTaxNumber",
            );
        }
        assert_eq!(PROBE_COMPUTES.with(Cell::get), 2);
    }
}
