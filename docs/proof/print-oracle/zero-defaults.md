# Blank print oracle zero defaults

`zero_default_values` counts the printed writer keys whose official BIR HTA control default is `0` or `0.00`: exactly the key set `apply_print_zero_defaults` can fill. It does not count computed or draft zero values outside that key set. The "Zero in blank print" column is a separate audit of how many of those keys still carry their zero after blank-form compute runs.

| Form | Blank oracle sample | Official zero-default keys | Zero in blank print | Difference |
|---|---|---:|---:|---:|
| 0605 | `0605-1999` | 7 | 7 | 0 |
| 0619E | `0619e-2018` | 8 | 8 | 0 |
| 0619F | `0619f-2018` | 10 | 10 | 0 |
| 1600PT | `1600-pt-2018` | 32 | 32 | 0 |
| 1600VT | `1600-vt-2018` | 32 | 32 | 0 |
| 1600WP | `1600wp-2010` | 16 | 16 | 0 |
| 1601C | `1601c-2018` | 34 | 34 | 0 |
| 1601EQ | `1601eq-2019` | 19 | 19 | 0 |
| 1601FQ | `1601-fq-2020` | 36 | 36 | 0 |
| 1602Q | `1602q-2019` | 61 | 61 | 0 |
| 1603Q | `1603q-2018` | 18 | 18 | 0 |
| 1604C | `1604c-2018` | 53 | 53 | 0 |
| 1604E | `1604e-2018` | 55 | 55 | 0 |
| 1604F | `1604f-2018` | 46 | 46 | 0 |
| 1606 | `1606-2018` | 13 | 13 | 0 |
| 1700 | `1700-2018` | 0 | 0 | 0 |
| 1701 | `1701-2018` | 42 | 42 | 0 |
| 1701A | `1701a-2018` | 0 | 0 | 0 |
| 1701MS | `1701ms-2024` | 0 | 0 | 0 |
| 1701Q | `1701q-2018` | 1 | 1 | 0 |
| 1702EX | `1702ex-2018` | 0 | 0 | 0 |
| 1702MX | `1702mx-2018c` | 329 | 329 | 0 |
| 1702Q | `1702q-2018` | 1 | 1 | 0 |
| 1702RT | `1702rt-2018c` | 0 | 0 | 0 |
| 1706 | `1706-2018` | 12 | 12 | 0 |
| 1707 | `1707-2021` | 34 | 34 | 0 |
| 1707A | `1707a-2021` | 45 | 45 | 0 |
| 1800 | `1800-2018` | 37 | 32 | 5 |
| 1801 | `1801-2018` | 97 | 97 | 0 |
| 2000 | `2000-dst-2018` | 28 | 28 | 0 |
| 2000OT | `2000-ot-2018` | 38 | 38 | 0 |
| 2200A | `2200a-2020` | 207 | 207 | 0 |
| 2200AN | `2200an-2018` | 47 | 47 | 0 |
| 2200C | `2200c-2018` | 88 | 88 | 0 |
| 2200M | `2200m-2018` | 17 | 17 | 0 |
| 2200P | `2200p-2020` | 17 | 17 | 0 |
| 2200S | `2200s-2018` | 52 | 52 | 0 |
| 2200T | `2200t-2020` | 204 | 204 | 0 |
| 2307 | `2307-2018` | 0 | 0 | 0 |
| 2550M | `2550m-2007` | 75 | 75 | 0 |
| 2550Q | `2550q-2024` | 78 | 78 | 0 |
| 2551Q | `2551q-2018` | 25 | 22 | 3 |
| 2552 | `2552-2018` | 82 | 82 | 0 |
| 2553 | `2553-1999` | 23 | 23 | 0 |
| **Total** | **44 forms** | **2019** | **2011** | **8** |

## Reconciliation with the plan

The catalog on the production print path has **2019 official zero-default boxes across 38 forms**, exactly the plan's 38 forms / 2,019 boxes; this is what `zero_default_values` counts. The recaptured blank print oracle carries zeros in **2011 of those keys across the same 38 forms**. The eight-key difference is not a missing application of the defaults: blank-form compute puts nonzero values in those boxes before `apply_print_zero_defaults` runs, and the function correctly does not overwrite nonblank values:

| Form | Key | Official default | Blank computed print value |
|---|---|---:|---:|
| 1800 | `frm1800v2018:DonorTaxDue` | 0.00 | `-15,000.00` |
| 1800 | `frm1800v2018:TotalAmountPayable` | 0.00 | `-15,000.00` |
| 1800 | `frm1800v2018:TotalNetGifts` | 0.00 | `-250,000.00` |
| 1800 | `frm1800v2018:TotalNetGiftsSubjectToTax` | 0.00 | `-250,000.00` |
| 1800 | `frm1800v2018:txtTaxPayable` | 0.00 | `-15,000.00` |
| 2551Q | `frm2551Qv2018:txt22` | 0.00 | `1,000.00` |
| 2551Q | `frm2551Qv2018:txt23` | 0.00 | `1,000.00` |
| 2551Q | `frm2551Qv2018:txt24` | 0.00 | `1,000.00` |

For comparison, the retired broad metric counted 2,986 final `0`/`0.00` fields on 43 forms. Of those, 2,011 are official zero-default keys carrying their zero in this blank capture and 975 are computed, derived, or draft zero values outside the official zero-default print key set; 2307 has no such official print zeros.
