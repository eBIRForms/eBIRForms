//! The "Details of Payment" boxes some pages leave open to the filer
//! (1801 v2018, 2200A and 2200T v2020: `cashBank` ... `othersAmt`). The
//! page uploads them as typed (raw codec, no handler), so a draft keeps the
//! text as typed and writes it back to the same controls. An amount is typed
//! as an amount: its box takes no other text, and Check asks for one.

use serde::{Deserialize, Serialize};

/// Each row's amount: its draft field, and its item as the three sheets
/// number and print it.
const AMOUNTS: [(&str, &str); 4] = [
    ("payment.cash_amount", "Item 25, Cash/Bank Debit Memo"),
    ("payment.check_amount", "Item 26, Check"),
    ("payment.tax_amount", "Item 27, Tax Debit Memo"),
    ("payment.others_amount", "Item 28, Others"),
];

/// Whether a box bound to `path` (`/payment/cash_amount`) is one of the four
/// amounts.
pub fn is_amount(path: &str) -> bool {
    let field = path.trim_start_matches('/').replace('/', ".");
    AMOUNTS.iter().any(|(amount, _)| *amount == field)
}

/// Whether an amount box takes `text`: nothing, or digits with commas between
/// them and at most one point.
pub fn takes_amount(text: &str) -> bool {
    let text = text.trim();
    let digits = text.bytes().filter(u8::is_ascii_digit).count();
    let points = text.matches('.').count();
    let spacing = text.matches([',', ' ']).count();
    text.is_empty() || (digits > 0 && points <= 1 && digits + points + spacing == text.len())
}

/// Cash/bank debit memo, check, tax debit memo and others rows.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaymentCells {
    pub cash_bank: String,
    pub cash_number: String,
    pub cash_date: String,
    pub cash_amount: String,
    pub check_bank: String,
    pub check_number: String,
    pub check_date: String,
    pub check_amount: String,
    pub tax_number: String,
    pub tax_date: String,
    pub tax_amount: String,
    pub others_details: String,
    pub others_bank: String,
    pub others_number: String,
    pub others_date: String,
    pub others_amount: String,
}

impl PaymentCells {
    /// What Check says about an amount that is none, by draft field.
    pub fn amount_errors(&self) -> impl Iterator<Item = (String, String)> {
        let typed = [
            &self.cash_amount,
            &self.check_amount,
            &self.tax_amount,
            &self.others_amount,
        ];
        AMOUNTS
            .iter()
            .zip(typed)
            .filter(|(_, text)| !takes_amount(text))
            .map(|((field, item), _)| {
                (
                    field.to_string(),
                    format!("Enter the amount of {item}, in numbers, such as 1,000.00."),
                )
            })
    }

    /// `(control id, value)` for each box. `prefix` is the form's control
    /// prefix (`frm2200Av2020`); `tax_number_key` is the tax debit memo
    /// number's full id, which 1801 spells `frm1801v2018taxkNum`.
    pub fn controls(&self, prefix: &str, tax_number_key: &str) -> Vec<(String, String)> {
        let key = |name: &str| format!("{prefix}:{name}");
        let text = |value: &str| value.trim().to_string();
        vec![
            (key("cashBank"), text(&self.cash_bank)),
            (key("cashNum"), text(&self.cash_number)),
            (key("cashDate"), text(&self.cash_date)),
            (key("cashAmt"), text(&self.cash_amount)),
            (key("checkBank"), text(&self.check_bank)),
            (key("checkNum"), text(&self.check_number)),
            (key("checkDate"), text(&self.check_date)),
            (key("checkAmt"), text(&self.check_amount)),
            (tax_number_key.to_string(), text(&self.tax_number)),
            (key("taxDate"), text(&self.tax_date)),
            (key("taxAmt"), text(&self.tax_amount)),
            (key("othersDetails"), text(&self.others_details)),
            (key("othersBank"), text(&self.others_bank)),
            (key("othersNum"), text(&self.others_number)),
            (key("othersDate"), text(&self.others_date)),
            (key("othersAmt"), text(&self.others_amount)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_box_is_written_under_its_official_id() {
        let cells = PaymentCells {
            cash_bank: " BDO ".into(),
            tax_number: "TDM-1".into(),
            others_amount: "1,000.00".into(),
            ..Default::default()
        };
        let controls = cells.controls("frm1801v2018", "frm1801v2018taxkNum");
        assert_eq!(controls.len(), 16);
        assert_eq!(controls[0], ("frm1801v2018:cashBank".into(), "BDO".into()));
        assert_eq!(controls[8], ("frm1801v2018taxkNum".into(), "TDM-1".into()));
        assert_eq!(controls[15].1, "1,000.00");
    }

    #[test]
    fn an_amount_is_digits_with_commas_and_one_point() {
        for text in ["", " ", "1000", "1,000.00", " 1 000.5 ", ".50", "0"] {
            assert!(takes_amount(text), "{text:?}");
        }
        for text in ["QX", "1,2x", "PHP 1,000", "1.000.00", "-5", "(5)", ".", ","] {
            assert!(!takes_amount(text), "{text:?}");
        }
        assert!(is_amount("/payment/others_amount"));
        assert!(!is_amount("/payment/others_number"));
    }

    #[test]
    fn check_asks_for_an_amount_where_one_is_kept_as_other_text() {
        let cells = PaymentCells {
            cash_bank: "BDO".into(),
            cash_amount: "1,000.00".into(),
            tax_amount: "QX".into(),
            ..Default::default()
        };
        assert_eq!(
            cells.amount_errors().collect::<Vec<_>>(),
            [(
                "payment.tax_amount".to_string(),
                "Enter the amount of Item 27, Tax Debit Memo, in numbers, such as 1,000.00."
                    .to_string()
            )]
        );
    }
}
