# Form 2307 (January 2018, ENCS) field/key evidence

Hand-authored from the official PDF (see `crates/bir-core/tests/official-source/2307-2018-source.json`);
2307 is not part of the official eBIRForms package, so no runtime inventory exists to extract.
Every key is the writer key the print sheet (step 2) writes the field under, in the `frm2307:` style
the other forms use. Printed slot counts are read off the PDF and its Excel twin, for the frozen
print sheet's cell layout.

## Printed slot counts step 2 needs

- Both TINs (payee item 2, payor item 6): three groups of 3 slots, then a branch-code group of **5 slots** (lattice cells `p1c15` and `p1c27`).
- ZIP codes (items 4A, 8A): 4 slots each.
- Period From/To (item 1): MM/DD/YYYY digit groups.
- Part III rows: **10 printed rows per section**, fixed; no continuation rows on the form.
- Money columns per row: 1st/2nd/3rd month of the quarter, Total, Tax withheld for the quarter.

## Fields (writer key -> draft field)

| key | draft field |
|---|---|
| `frm2307:txtBusATC1` | `/business_rows/0/atc` |
| `frm2307:txtBusATC10` | `/business_rows/9/atc` |
| `frm2307:txtBusATC2` | `/business_rows/1/atc` |
| `frm2307:txtBusATC3` | `/business_rows/2/atc` |
| `frm2307:txtBusATC4` | `/business_rows/3/atc` |
| `frm2307:txtBusATC5` | `/business_rows/4/atc` |
| `frm2307:txtBusATC6` | `/business_rows/5/atc` |
| `frm2307:txtBusATC7` | `/business_rows/6/atc` |
| `frm2307:txtBusATC8` | `/business_rows/7/atc` |
| `frm2307:txtBusATC9` | `/business_rows/8/atc` |
| `frm2307:txtBusDesc1` | `/business_rows/0/description` |
| `frm2307:txtBusDesc10` | `/business_rows/9/description` |
| `frm2307:txtBusDesc2` | `/business_rows/1/description` |
| `frm2307:txtBusDesc3` | `/business_rows/2/description` |
| `frm2307:txtBusDesc4` | `/business_rows/3/description` |
| `frm2307:txtBusDesc5` | `/business_rows/4/description` |
| `frm2307:txtBusDesc6` | `/business_rows/5/description` |
| `frm2307:txtBusDesc7` | `/business_rows/6/description` |
| `frm2307:txtBusDesc8` | `/business_rows/7/description` |
| `frm2307:txtBusDesc9` | `/business_rows/8/description` |
| `frm2307:txtBusMonth11` | `/business_rows/0/month1` |
| `frm2307:txtBusMonth110` | `/business_rows/9/month1` |
| `frm2307:txtBusMonth12` | `/business_rows/1/month1` |
| `frm2307:txtBusMonth13` | `/business_rows/2/month1` |
| `frm2307:txtBusMonth14` | `/business_rows/3/month1` |
| `frm2307:txtBusMonth15` | `/business_rows/4/month1` |
| `frm2307:txtBusMonth16` | `/business_rows/5/month1` |
| `frm2307:txtBusMonth17` | `/business_rows/6/month1` |
| `frm2307:txtBusMonth18` | `/business_rows/7/month1` |
| `frm2307:txtBusMonth19` | `/business_rows/8/month1` |
| `frm2307:txtBusMonth21` | `/business_rows/0/month2` |
| `frm2307:txtBusMonth210` | `/business_rows/9/month2` |
| `frm2307:txtBusMonth22` | `/business_rows/1/month2` |
| `frm2307:txtBusMonth23` | `/business_rows/2/month2` |
| `frm2307:txtBusMonth24` | `/business_rows/3/month2` |
| `frm2307:txtBusMonth25` | `/business_rows/4/month2` |
| `frm2307:txtBusMonth26` | `/business_rows/5/month2` |
| `frm2307:txtBusMonth27` | `/business_rows/6/month2` |
| `frm2307:txtBusMonth28` | `/business_rows/7/month2` |
| `frm2307:txtBusMonth29` | `/business_rows/8/month2` |
| `frm2307:txtBusMonth31` | `/business_rows/0/month3` |
| `frm2307:txtBusMonth310` | `/business_rows/9/month3` |
| `frm2307:txtBusMonth32` | `/business_rows/1/month3` |
| `frm2307:txtBusMonth33` | `/business_rows/2/month3` |
| `frm2307:txtBusMonth34` | `/business_rows/3/month3` |
| `frm2307:txtBusMonth35` | `/business_rows/4/month3` |
| `frm2307:txtBusMonth36` | `/business_rows/5/month3` |
| `frm2307:txtBusMonth37` | `/business_rows/6/month3` |
| `frm2307:txtBusMonth38` | `/business_rows/7/month3` |
| `frm2307:txtBusMonth39` | `/business_rows/8/month3` |
| `frm2307:txtBusTax1` | `/business_rows/0/tax_withheld` |
| `frm2307:txtBusTax10` | `/business_rows/9/tax_withheld` |
| `frm2307:txtBusTax2` | `/business_rows/1/tax_withheld` |
| `frm2307:txtBusTax3` | `/business_rows/2/tax_withheld` |
| `frm2307:txtBusTax4` | `/business_rows/3/tax_withheld` |
| `frm2307:txtBusTax5` | `/business_rows/4/tax_withheld` |
| `frm2307:txtBusTax6` | `/business_rows/5/tax_withheld` |
| `frm2307:txtBusTax7` | `/business_rows/6/tax_withheld` |
| `frm2307:txtBusTax8` | `/business_rows/7/tax_withheld` |
| `frm2307:txtBusTax9` | `/business_rows/8/tax_withheld` |
| `frm2307:txtExpATC1` | `/expanded_rows/0/atc` |
| `frm2307:txtExpATC10` | `/expanded_rows/9/atc` |
| `frm2307:txtExpATC2` | `/expanded_rows/1/atc` |
| `frm2307:txtExpATC3` | `/expanded_rows/2/atc` |
| `frm2307:txtExpATC4` | `/expanded_rows/3/atc` |
| `frm2307:txtExpATC5` | `/expanded_rows/4/atc` |
| `frm2307:txtExpATC6` | `/expanded_rows/5/atc` |
| `frm2307:txtExpATC7` | `/expanded_rows/6/atc` |
| `frm2307:txtExpATC8` | `/expanded_rows/7/atc` |
| `frm2307:txtExpATC9` | `/expanded_rows/8/atc` |
| `frm2307:txtExpDesc1` | `/expanded_rows/0/description` |
| `frm2307:txtExpDesc10` | `/expanded_rows/9/description` |
| `frm2307:txtExpDesc2` | `/expanded_rows/1/description` |
| `frm2307:txtExpDesc3` | `/expanded_rows/2/description` |
| `frm2307:txtExpDesc4` | `/expanded_rows/3/description` |
| `frm2307:txtExpDesc5` | `/expanded_rows/4/description` |
| `frm2307:txtExpDesc6` | `/expanded_rows/5/description` |
| `frm2307:txtExpDesc7` | `/expanded_rows/6/description` |
| `frm2307:txtExpDesc8` | `/expanded_rows/7/description` |
| `frm2307:txtExpDesc9` | `/expanded_rows/8/description` |
| `frm2307:txtExpMonth11` | `/expanded_rows/0/month1` |
| `frm2307:txtExpMonth110` | `/expanded_rows/9/month1` |
| `frm2307:txtExpMonth12` | `/expanded_rows/1/month1` |
| `frm2307:txtExpMonth13` | `/expanded_rows/2/month1` |
| `frm2307:txtExpMonth14` | `/expanded_rows/3/month1` |
| `frm2307:txtExpMonth15` | `/expanded_rows/4/month1` |
| `frm2307:txtExpMonth16` | `/expanded_rows/5/month1` |
| `frm2307:txtExpMonth17` | `/expanded_rows/6/month1` |
| `frm2307:txtExpMonth18` | `/expanded_rows/7/month1` |
| `frm2307:txtExpMonth19` | `/expanded_rows/8/month1` |
| `frm2307:txtExpMonth21` | `/expanded_rows/0/month2` |
| `frm2307:txtExpMonth210` | `/expanded_rows/9/month2` |
| `frm2307:txtExpMonth22` | `/expanded_rows/1/month2` |
| `frm2307:txtExpMonth23` | `/expanded_rows/2/month2` |
| `frm2307:txtExpMonth24` | `/expanded_rows/3/month2` |
| `frm2307:txtExpMonth25` | `/expanded_rows/4/month2` |
| `frm2307:txtExpMonth26` | `/expanded_rows/5/month2` |
| `frm2307:txtExpMonth27` | `/expanded_rows/6/month2` |
| `frm2307:txtExpMonth28` | `/expanded_rows/7/month2` |
| `frm2307:txtExpMonth29` | `/expanded_rows/8/month2` |
| `frm2307:txtExpMonth31` | `/expanded_rows/0/month3` |
| `frm2307:txtExpMonth310` | `/expanded_rows/9/month3` |
| `frm2307:txtExpMonth32` | `/expanded_rows/1/month3` |
| `frm2307:txtExpMonth33` | `/expanded_rows/2/month3` |
| `frm2307:txtExpMonth34` | `/expanded_rows/3/month3` |
| `frm2307:txtExpMonth35` | `/expanded_rows/4/month3` |
| `frm2307:txtExpMonth36` | `/expanded_rows/5/month3` |
| `frm2307:txtExpMonth37` | `/expanded_rows/6/month3` |
| `frm2307:txtExpMonth38` | `/expanded_rows/7/month3` |
| `frm2307:txtExpMonth39` | `/expanded_rows/8/month3` |
| `frm2307:txtExpTax1` | `/expanded_rows/0/tax_withheld` |
| `frm2307:txtExpTax10` | `/expanded_rows/9/tax_withheld` |
| `frm2307:txtExpTax2` | `/expanded_rows/1/tax_withheld` |
| `frm2307:txtExpTax3` | `/expanded_rows/2/tax_withheld` |
| `frm2307:txtExpTax4` | `/expanded_rows/3/tax_withheld` |
| `frm2307:txtExpTax5` | `/expanded_rows/4/tax_withheld` |
| `frm2307:txtExpTax6` | `/expanded_rows/5/tax_withheld` |
| `frm2307:txtExpTax7` | `/expanded_rows/6/tax_withheld` |
| `frm2307:txtExpTax8` | `/expanded_rows/7/tax_withheld` |
| `frm2307:txtExpTax9` | `/expanded_rows/8/tax_withheld` |
| `frm2307:txtPayeeAddress` | `/payee_registered_address` |
| `frm2307:txtPayeeBranchCode` | `/payee_tin_branch` |
| `frm2307:txtPayeeForeignAddress` | `/payee_foreign_address` |
| `frm2307:txtPayeeName` | `/payee_name` |
| `frm2307:txtPayeeSignatoryName` | `/payee_signatory/name` |
| `frm2307:txtPayeeSignatoryTIN` | `/payee_signatory/tin` |
| `frm2307:txtPayeeSignatoryTitle` | `/payee_signatory/title_or_designation` |
| `frm2307:txtPayeeTIN1` | `/payee_tin1` |
| `frm2307:txtPayeeTIN2` | `/payee_tin2` |
| `frm2307:txtPayeeTIN3` | `/payee_tin3` |
| `frm2307:txtPayeeZip` | `/payee_zip_code` |
| `frm2307:txtPayorAddress` | `/payor_registered_address` (profile-locked) |
| `frm2307:txtPayorName` | `/payor_name` (profile-locked) |
| `frm2307:txtPayorSignatoryName` | `/payor_signatory/name` |
| `frm2307:txtPayorSignatoryTIN` | `/payor_signatory/tin` |
| `frm2307:txtPayorSignatoryTitle` | `/payor_signatory/title_or_designation` |
| `frm2307:txtPayorZip` | `/payor_zip_code` (profile-locked) |
| `frm2307:txtPeriodFromDay` | `/period_from_day` |
| `frm2307:txtPeriodFromMonth` | `/period_from_month` |
| `frm2307:txtPeriodFromYear` | `/period_from_year` |
| `frm2307:txtPeriodToDay` | `/period_to_day` |
| `frm2307:txtPeriodToMonth` | `/period_to_month` |
| `frm2307:txtPeriodToYear` | `/period_to_year` |

## Unmapped boxes

| key | why |
|---|---|
| `frm2307:txtPayeeSignatoryDateExpiry` | not written by this app's page, as on the other forms |
| `frm2307:txtPayeeSignatoryDateIssue` | not written by this app's page, as on the other forms |
| `frm2307:txtPayeeSignatoryTaxAgentNo` | not written by this app's page, as on the other forms |
| `frm2307:txtPayorBranchCode` | derived by the app: changes with /tin but never shows one field's value |
| `frm2307:txtPayorSignatoryDateExpiry` | not written by this app's page, as on the other forms |
| `frm2307:txtPayorSignatoryDateIssue` | not written by this app's page, as on the other forms |
| `frm2307:txtPayorSignatoryTaxAgentNo` | not written by this app's page, as on the other forms |
| `frm2307:txtPayorTIN1` | derived by the app: changes with /tin but never shows one field's value |
| `frm2307:txtPayorTIN2` | derived by the app: changes with /tin but never shows one field's value |
| `frm2307:txtPayorTIN3` | derived by the app: changes with /tin but never shows one field's value |

The totals of each row and section (`txtExpTotal*`, `txtExpTotalMonth*`, `txtExpGrandTotal`,
`txtExpTotalTax`, and the `txtBus` twins) are computed by the model's `recompute` and are never bound:
the field map writes them from the draft's totals, as the other forms' computed boxes do.
