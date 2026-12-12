use super::transactions::Invoice;
use crate::forms::form_2307::Form2307Draft;
use crate::naming::Tin;

pub struct WithholdingConfig {
    pub atc_code: String,
    pub atc_description: String,
    pub withholding_rate: f64,
}

pub struct WithholdingEngine;

impl WithholdingEngine {
    /// Generates a Form 2307 (Certificate of Creditable Tax Withheld at Source)
    /// based on the *accrual* of the expense (when the invoice is issued).
    /// Under RR 4-2024 (EOPT), withholding tax is due when the income payment
    /// becomes payable, demandable, or legally enforceable, which usually coincides
    /// with the invoice issuance date for accrual basis taxpayers, rather than
    /// the date of actual payment.
    ///
    /// The certificate's period is the calendar quarter of the invoice date
    /// and the amount lands in that date's month column of the quarter, as
    /// the printed form's Part III lays it out. The invoice carries no
    /// addresses, so the address boxes stay blank for the page to fill.
    /// `slot` is the certificate's entry number of its year (the form is
    /// open-ended, several certificates share a year): the caller picks the
    /// next free one, so two invoices for one payee never overwrite each
    /// other. The tax withheld is stored rounded to centavos, so the printed
    /// rows sum exactly to the printed total.
    pub fn process_accrual_withholding(
        invoice: &Invoice,
        payor_tin: &str,
        payor_name: &str,
        config: &WithholdingConfig,
        slot: u8,
    ) -> Option<Form2307Draft> {
        // If there's no sales amount, no withholding is needed
        if invoice.sales_amount <= 0.0 {
            return None;
        }

        let tax_withheld = (invoice.sales_amount * config.withholding_rate * 100.0).round() / 100.0;

        let payee_tin = Tin::parse_digits(&invoice.party_tin);
        let mut draft = Form2307Draft {
            id: None,
            tin: Tin::parse_digits(payor_tin)
                .map(|tin| tin.full())
                .unwrap_or_else(|| payor_tin.to_string()),
            taxable_year: invoice.issue_date.year() as u16,
            slot,
            payee_tin1: payee_tin
                .as_ref()
                .map(|tin| tin.segment1.clone())
                .unwrap_or_default(),
            payee_tin2: payee_tin
                .as_ref()
                .map(|tin| tin.segment2.clone())
                .unwrap_or_default(),
            payee_tin3: payee_tin
                .as_ref()
                .map(|tin| tin.segment3.clone())
                .unwrap_or_default(),
            payee_tin_branch: payee_tin
                .as_ref()
                .map(|tin| tin.branch.clone())
                .unwrap_or_default(),
            payee_name: invoice.party_name.clone(),
            payor_name: payor_name.to_string(),
            ..Form2307Draft::new_blank()
        };

        let month_column = draft.set_period_to_quarter_of(invoice.issue_date);
        let row = &mut draft.expanded_rows[0];
        row.atc = config.atc_code.clone();
        row.description = config.atc_description.clone();
        let month = match month_column {
            1 => &mut row.month1,
            2 => &mut row.month2,
            _ => &mut row.month3,
        };
        *month = Some(invoice.sales_amount);
        row.tax_withheld = Some(tax_withheld);

        draft.recompute();

        Some(draft)
    }
}

use chrono::Datelike;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::FormValidator;
    use crate::integration::transactions::InvoiceStatus;

    fn test_invoice() -> Invoice {
        Invoice {
            invoice_no: "EXP-001".to_string(),
            issue_date: chrono::NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
            payment_terms_days: 30,
            party_tin: "999-999-999-000".to_string(),
            party_name: "Supplier Inc".to_string(),
            sales_amount: 50_000.0,
            vat_amount: 6_000.0,
            description: "Office Supplies".to_string(),
            status: InvoiceStatus::Unpaid, // It is unpaid, but withholding generates anyway!
            is_service: false,
        }
    }

    fn test_config() -> WithholdingConfig {
        WithholdingConfig {
            atc_code: "WI158".to_string(),
            atc_description: "Professional Services".to_string(),
            withholding_rate: 0.10,
        }
    }

    #[test]
    fn test_accrual_withholding_generation() {
        let invoice = test_invoice();
        let form2307 = WithholdingEngine::process_accrual_withholding(
            &invoice,
            "123-456-789-000",
            "My Company",
            &test_config(),
            1,
        )
        .unwrap();

        assert_eq!(form2307.payee_name, "Supplier Inc");
        assert_eq!(form2307.payor_name, "My Company");
        assert_eq!(form2307.payee_tin_compact(), "999999999000");
        assert_eq!(form2307.tin, "123456789000");
        // June is the third month of the second quarter (April, May, June).
        let row = &form2307.expanded_rows[0];
        assert_eq!(row.month1, None);
        assert_eq!(row.month2, None);
        assert_eq!(row.month3, Some(50_000.0));
        assert_eq!(row.total, 50_000.0);
        assert_eq!(row.tax_withheld, Some(5_000.0)); // 10%
        assert_eq!(row.atc, "WI158");
        assert_eq!(form2307.expanded_totals.month3, 50_000.0);
        assert_eq!(form2307.expanded_totals.total, 50_000.0);
        assert_eq!(form2307.expanded_totals.tax_withheld, 5_000.0);
        // The period is the whole second quarter of 2026.
        assert_eq!(
            form2307.period_from(),
            chrono::NaiveDate::from_ymd_opt(2026, 4, 1)
        );
        assert_eq!(
            form2307.period_to(),
            chrono::NaiveDate::from_ymd_opt(2026, 6, 30)
        );
        assert!(form2307.validate().is_empty());
    }

    #[test]
    fn amount_lands_in_the_invoice_months_column() {
        for (month, expected_column) in [(1, 1), (2, 2), (3, 3), (4, 1), (11, 2), (12, 3)] {
            let mut invoice = test_invoice();
            invoice.issue_date = chrono::NaiveDate::from_ymd_opt(2026, month, 15).unwrap();
            let form2307 = WithholdingEngine::process_accrual_withholding(
                &invoice,
                "123-456-789-000",
                "My Company",
                &test_config(),
                1,
            )
            .unwrap();
            let row = &form2307.expanded_rows[0];
            let columns = [row.month1, row.month2, row.month3];
            for (index, value) in columns.iter().enumerate() {
                if index + 1 == expected_column {
                    assert_eq!(*value, Some(50_000.0), "month {month}");
                } else {
                    assert_eq!(*value, None, "month {month}");
                }
            }
        }
    }

    #[test]
    fn quarter_period_edges_across_years() {
        let mut invoice = test_invoice();
        invoice.issue_date = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let form2307 = WithholdingEngine::process_accrual_withholding(
            &invoice,
            "123-456-789-000",
            "My Company",
            &test_config(),
            1,
        )
        .unwrap();
        assert_eq!(
            form2307.period_from(),
            chrono::NaiveDate::from_ymd_opt(2026, 10, 1)
        );
        assert_eq!(
            form2307.period_to(),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 31)
        );
        assert_eq!(form2307.expanded_rows[0].month3, Some(50_000.0));
    }

    #[test]
    fn zero_sales_amount_generates_nothing() {
        let mut invoice = test_invoice();
        invoice.sales_amount = 0.0;
        assert!(
            WithholdingEngine::process_accrual_withholding(
                &invoice,
                "123-456-789-000",
                "My Company",
                &test_config(),
                1,
            )
            .is_none()
        );
    }

    #[test]
    fn two_invoices_keep_their_own_slots_and_both_survive_a_save() {
        let first = WithholdingEngine::process_accrual_withholding(
            &test_invoice(),
            "123-456-789-000",
            "My Company",
            &test_config(),
            1,
        )
        .unwrap();
        let mut second_invoice = test_invoice();
        second_invoice.invoice_no = "EXP-002".to_string();
        let second = WithholdingEngine::process_accrual_withholding(
            &second_invoice,
            "123-456-789-000",
            "My Company",
            &test_config(),
            2,
        )
        .unwrap();
        assert_eq!(first.slot, 1);
        assert_eq!(second.slot, 2);
        // The open-ended entry number is the storage key: different slots
        // save as different rows of the same year, so neither overwrites
        // the other.
        let db = crate::db::Database::open_in_memory_for_tests().expect("scratch db");
        let tin = first.tin.clone();
        db.save_form_draft(
            &tin,
            "2307",
            first.taxable_year,
            Some(first.slot),
            &crate::forms::FilingStatus::Draft,
            &first,
        )
        .expect("first saves");
        db.save_form_draft(
            &tin,
            "2307",
            second.taxable_year,
            Some(second.slot),
            &crate::forms::FilingStatus::Draft,
            &second,
        )
        .expect("second saves beside it");
        let back1: Option<Form2307Draft> = db
            .get_form_draft(&tin, "2307", first.taxable_year, Some(1))
            .expect("reads");
        let back2: Option<Form2307Draft> = db
            .get_form_draft(&tin, "2307", second.taxable_year, Some(2))
            .expect("reads");
        assert_eq!(
            back1.and_then(|draft| draft.expanded_rows[0].tax_withheld),
            Some(5_000.0)
        );
        assert!(back2.is_some(), "the second invoice's certificate survives");
    }

    #[test]
    fn tax_withheld_is_rounded_to_centavos() {
        let mut invoice = test_invoice();
        invoice.sales_amount = 33_333.33;
        let form2307 = WithholdingEngine::process_accrual_withholding(
            &invoice,
            "123-456-789-000",
            "My Company",
            &test_config(),
            1,
        )
        .unwrap();
        // 33,333.33 x 10% = 3,333.333; stored to the centavo.
        assert_eq!(form2307.expanded_rows[0].tax_withheld, Some(3_333.33));
    }

    #[test]
    fn the_engine_draft_carries_its_lifecycle_timestamps() {
        let form2307 = WithholdingEngine::process_accrual_withholding(
            &test_invoice(),
            "123-456-789-000",
            "My Company",
            &test_config(),
            1,
        )
        .unwrap();
        assert!(
            !form2307.lifecycle.created_at.is_empty(),
            "SubmissionLifecycle::default stamps created_at at construction"
        );
        assert!(!form2307.lifecycle.updated_at.is_empty());
    }
}
