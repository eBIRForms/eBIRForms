# Golden changes in the cherry-picked #814 commit

This compares `da23510a16c73bc310ab3608b117324a27451580` with the cherry-picked commit `6171a055651416cd55ce7bbb998778ef08bc4fc1`. The audit-expansion commits after it change no golden file: the full sample-payload suite remains current.

Counts in pre-existing payloads: **63 changed values = 43 leading-space removals, 17 one-cent moves, and 3 one-thousandth share-count moves**. `1702RT-122025-small-loss.plain.xml` is a newly added payload, not a mutation of an existing golden, so its fields are not counted as changes.

## Rate whitespace (43 values)

These are not rounding changes. The picker no longer serializes a leading space in a non-empty official rate control. Affected controls are the `*TaxRate*` / `*RatePercent*` keys in these payloads:

- `1600PT-062025.plain.xml`: `frm1600PT:txtPg1P2TaxRate1` ` 3.0→3.0`, `frm1600PT:txtPg1P2TaxRate2` ` 1.0→1.0`, `frm1600PT:txtPg1P2TaxRate3` ` 0.6→0.6`
- `1600PT-072025.plain.xml`: `frm1600PT:txtPg1P2TaxRate1` ` 3.0→3.0`, `frm1600PT:txtPg1P2TaxRate2` ` 1.0→1.0`
- `1600PT-082025.plain.xml`: `frm1600PT:txtPg1P2TaxRate1` ` 3.0→3.0`, `frm1600PT:txtPg1P2TaxRate2` ` 2.0→2.0`, `frm1600PT:txtPg1P2TaxRate3` ` 2.0→2.0`, `frm1600PT:txtPg1P2TaxRate4` ` 1.0→1.0`, `frm1600PT:txtPg1P2TaxRate5` ` 10.0→10.0`, `frm1600PT:txtPg1P2TaxRate6` ` 18.0→18.0`, `frm1600PT:txtPg1P2TaxRate7` ` 0.6→0.6`
- `1600VT-062025.plain.xml`: `frm1600VT:txtPg1P2TaxRate1` ` 5.0→5.0`, `frm1600VT:txtPg1P2TaxRate2` ` 5.0→5.0`, `frm1600VT:txtPg1P2TaxRate3` ` 12.0→12.0`
- `1600VT-072025.plain.xml`: `frm1600VT:txtPg1P2TaxRate1` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate2` ` 12.0→12.0`
- `1600VT-082025.plain.xml`: `frm1600VT:txtPg1P2TaxRate1` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate2` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate3` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate4` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate5` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate6` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate7` ` 12.0→12.0`, `frm1600VT:txtPg1P2TaxRate8` ` 12.0→12.0`
- `1600WP-06152025.plain.xml`: `frm1600WP:dtSched:txtRatePercent1` ` 4.0→4.0`, `frm1600WP:dtSched:txtRatePercent2` ` 10.0→10.0`, `frm1600WP:txtTaxRate1` ` 4.0→4.0`, `frm1600WP:txtTaxRate2` ` 10.0→10.0`
- `1600WP-07012025.plain.xml`: `frm1600WP:txtTaxRate1` ` 10.0→10.0`
- `1601EQ-2025Q1.plain.xml`: `frm1601EQ:txtTaxRate1` ` 5.0→5.0`, `frm1601EQ:txtTaxRate2` ` 5.0→5.0`, `frm1601EQ:txtTaxRate3` ` 2.0→2.0`, `frm1601EQ:txtTaxRate4` ` 2.0→2.0`, `frm1601EQ:txtTaxRate5` ` 1.0→1.0`, `frm1601EQ:txtTaxRate6` ` 2.0→2.0`, `frm1601EQ:txtTaxRate7` ` 10.0→10.0`, `frm1601EQ:txtTaxRate8` ` 2.0→2.0`
- `1601FQ-2025Q2.plain.xml`: `frm1601FQ:txtTaxRate1` ` 20.0→20.0`, `frm1601FQ:txtTaxRate2` ` 20.0→20.0`, `frm1601FQ:txtTaxRate3` ` 30.0→30.0`, `frm1601FQ:txtTaxRate4` ` 10.0→10.0`, `frm1601FQ:txtTaxRate5` ` 25.0→25.0`

## Rounding half-cases (20 values)

Every numeric move is a half-boundary case of the proven shortest-round-trip mshta rule, or the sum/product of one. “One-cent” means the last cent; the 1707 rows are thousandths because they are share counts, not money.

| payload | key | before | after | half-case explanation |
|---|---|---:|---:|---|
| `1600PT-062025.plain.xml` | `frm1600PT:Pg2Sc1AmtOfTxWthhld2` | `1,005.00` | `1,005.01` | `20100.1 * 5 / 100`: binary double is just below 1005.005, but shortest text is `1005.005`, so mshta rounds half up |
| `1600PT-062025.plain.xml` | `frm1600PT:Pg2Sc1TotTxWthhldAndRmtted` | `6,005.00` | `6,005.01` | sum carries the proven `1005.005 → 1005.01` half-case |
| `1600VT-062025.plain.xml` | `frm1600VT:Pg2Sc1AmtOfTxWthhld2` | `1,005.00` | `1,005.01` | `20100.1 * 5 / 100`: binary double is just below 1005.005, but shortest text is `1005.005`, so mshta rounds half up |
| `1600VT-062025.plain.xml` | `frm1600VT:Pg2Sc1TotTxWthhldAndRmtted` | `6,005.00` | `6,005.01` | sum carries the proven `1005.005 → 1005.01` half-case |
| `1706-03152025_T123456.plain.xml` | `frm1706:txtFMVImprovements` | `300,000.55` | `300,000.56` | typed `300000.555` shortest-text half-case |
| `1706-03152025_T123456.plain.xml` | `frm1706:txtFMVLI` | `1,800,000.68` | `1,800,000.69` | sum of the typed FMV half-cases |
| `1706-03152025_T123456.plain.xml` | `frm1706:txtFMVLand` | `1,234,567.00` | `1,234,567.01` | typed `1234567.005` shortest-text half-case |
| `1707-06302025.plain.xml` | `frm1707:txtPg2P4Sch2NoOfShares2` | `12,345.678` | `12,345.679` | typed `12345.6785` share count at the third-decimal half boundary |
| `1707-07152025.plain.xml` | `frm1707:txtPg2P4Sch2NoOfShares2` | `12,345.678` | `12,345.679` | typed `12345.6785` share count at the third-decimal half boundary |
| `1707-08292025.plain.xml` | `frm1707:txtPg2P4Sch2NoOfShares2` | `12,345.678` | `12,345.679` | typed `12345.6785` share count at the third-decimal half boundary |
| `1801-06052025.plain.xml` | `frm1801v2018:txtNetTaxEst_C` | `-3,489,999.38` | `-3,489,999.39` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-06052025.plain.xml` | `frm1801v2018:txtShareSpouse_C` | `1,010,000.06` | `1,010,000.07` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-06052025.plain.xml` | `frm1801v2018:txtTaxableEstate` | `-3,489,999.38` | `-3,489,999.39` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtEstTaxDue` | `1,172,497.05` | `1,172,497.04` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtNetTaxEst_C` | `19,541,617.42` | `19,541,617.41` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtShareSpouse_C` | `1,030,256.81` | `1,030,256.82` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtTaxPayable` | `1,172,497.05` | `1,172,497.04` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtTaxPayable_1st` | `1,172,497.05` | `1,172,497.04` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtTaxableEstate` | `19,541,617.42` | `19,541,617.41` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |
| `1801-09162025.plain.xml` | `frm1801v2018:txtTotPayable` | `1,172,522.55` | `1,172,522.54` | estate rounding chain contains a cent half/representation boundary; the proven shortest-text rule decides the last cent |

## filed-amount changes shown only by unit tests

These amounts changed in unit expectations without changing a pre-existing golden payload:

| form/test | before | after | why |
|---|---:|---:|---|
| 2000OT DO125, issue-price DST base `1000.01` at `50%` | `500.00` | `500.01` | `BIR-Form2000OTv2018.hta` line 5135 computes `TaxBase14 * 0.50`; line 5136 files `formatCurrency(NumWithComma(RoundTaxBase.toFixed(2).toString()))`. The product's shortest decimal is `500.005`, so proven legacy mshta `toFixed(2)` rounds it half up. |

A diff scan found no other changed filed amount in unit-test expectations; the other changed numeric assertions are direct rounding-helper cases (`1.005`, `2.675`) rather than filed form amounts.

## New small-loss payload

`1702RT-122025-small-loss.plain.xml` is new in the cherry-picked commit. It is byte-identical to the shim-derived official output, so byte equality alone would prove nothing; the sample test now asserts the loss behavior and nonzero input/control values described in the test. It is not part of the 63 changed pre-existing values.
