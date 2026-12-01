# Native print-sheet inventory

Count from `crates/bir-core/data/agent-forms/*.json` and `html-frozen/keys/*.json`: **43 supported forms**. `2551Q` is the proof-of-concept already ported in draft PR #718; the other 42 are the porting scope.

Metrics are mechanical, from the frozen sheet HTML and agent-form data: pages are `.page` elements; comb fields are cells with `data-field-kind="comb"`; slots are the individual character boxes inside those combs. Complexity is a planning score (1 small/simple, 5 largest/most schedule-heavy), not a time estimate.

| Form | Version | Print slug | Pages | Field cells | Comb fields | Comb slots | Schedules / dynamic rows | Special features | Complexity | Status |
|---|---:|---|---:|---:|---:|---:|---|---|---:|---|
| 0605 | 2003 | `0605-1999` | 1 | 66 | 26 | 78 | — | standard frozen sheet | 1 | Pending |
| 0619E | 2018 | `0619e-2018` | 1 | 69 | 60 | 432 | — | standard frozen sheet | 2 | Pending |
| 0619F | 2018 | `0619f-2018` | 1 | 74 | 64 | 458 | — | standard frozen sheet | 2 | Pending |
| 1600PT | 2018 | `1600-pt-2018` | 2 | 148 | 101 | 738 | `atc_rows`, `schedule` | dynamic rows | 3 | Pending |
| 1600VT | 2018 | `1600-vt-2018` | 2 | 148 | 101 | 738 | `atc_rows`, `schedule` | dynamic rows | 3 | Pending |
| 1600WP | 2010 | `1600wp-2010` | 1 | 116 | 24 | 77 | `atc_rows`, `schedule` | dynamic rows | 2 | Pending |
| 1601C | 2018 | `1601c-2018` | 2 | 156 | 145 | 941 | `schedule_1` | comb-heavy, dynamic rows | 3 | Pending |
| 1601EQ | 2018 | `1601eq-2019` | 2 | 127 | 104 | 747 | `schedule` | dynamic rows | 3 | Pending |
| 1601FQ | 2018 | `1601-fq-2020` | 2 | 171 | 112 | 778 | `schedule`, `schedule1` | dynamic rows | 3 | Pending |
| 1602Q | 2018 | `1602q-2019` | 3 | 273 | 186 | 1305 | `bsp_rate`, `schedule1_amount`, `schedule1_tax`, `schedule2`, `schedule3` | multi-page, comb-heavy, dynamic rows | 4 | Pending |
| 1603Q | 2018 | `1603q-2018` | 2 | 93 | 78 | 599 | `fringe_benefit_tax`, `grossed_up_value`, `monetary_value` | dynamic rows | 2 | Pending |
| 1604C | 2018 | `1604c-2018` | 1 | 117 | 19 | 202 | `months` | dynamic rows | 2 | Pending |
| 1604E | 2018 | `1604e-2018` | 2 | 185 | 15 | 218 | `schedule1`, `schedule2` | dynamic rows, many images | 3 | Pending |
| 1604F | 2018 | `1604f-2018` | 2 | 204 | 15 | 235 | `schedules`, `schedules/*`, `totals` | dynamic rows | 3 | Pending |
| 1606 | 2018 | `1606-2018` | 2 | 178 | 75 | 447 | — | standard frozen sheet | 2 | Pending |
| 1700 | 2013 | `1700-2018` | 2 | 153 | 144 | 1382 | `employers`, `schedule_totals`, `schedule_totals/*` | comb-heavy, dynamic rows | 4 | Pending |
| 1701 | 2018 | `1701-2018` | 4 | 412 | 285 | 2758 | 6 dynamic paths: `computations/schedule_4_item_17`, `computations/schedule_5_spouse`, `computations/schedule_5_taxpayer`, `computations/schedule_6_spouse_nolco`, `computations/schedule_6_taxpayer_nolco`, … +1 | multi-page, comb-heavy, dynamic rows, many images | 5 | Pending |
| 1701A | 2018 | `1701a-2018` | 2 | 173 | 134 | 1146 | `eight_other_income_more`, `other_income_more` | comb-heavy, dynamic rows | 3 | Pending |
| 1701MS | 2024 | `1701ms-2024` | 2 | 200 | 140 | 1173 | — | comb-heavy | 3 | Pending |
| 1701Q | 2018 | `1701q-2018` | 2 | 163 | 128 | 1089 | — | comb-heavy | 3 | Pending |
| 1702EX | 2018c | `1702ex-2018` | 3 | 170 | 152 | 1901 | 7 dynamic paths: `non_deductible`, `non_taxable_income`, `ordinary_items`, `other_credits`, `other_deductions`, … +2 | multi-page, comb-heavy, dynamic rows, many images | 4 | Pending |
| 1702MX | 2018c | `1702mx-2018c` | 4 | 524 | 121 | 1117 | 21 dynamic paths: `mandatory_attachment/descriptions_20_to_24`, `payment_details`, `registered_address_lines`, `registered_name_lines`, `relief_details/effectivity_from`, … +16 | multi-page, comb-heavy, dynamic rows, many images, dense bindings | 5 | Pending |
| 1702Q | 2018c | `1702q-2018` | 2 | 127 | 106 | 1167 | `other_credits` | dynamic rows | 3 | Pending |
| 1702RT | 2018c | `1702rt-2018c` | 4 | 239 | 218 | 2615 | 16 dynamic paths: `more_rows/item_54`, `more_rows/schedule_1_item_17i`, `more_rows/schedule_2_item_4`, `more_rows/schedule_5_item_3`, `more_rows/schedule_5_item_6`, … +11 | multi-page, comb-heavy, dynamic rows, many images, dense bindings | 5 | Pending |
| 1706 | 2018 | `1706-2018` | 2 | 189 | 81 | 515 | `schedule_1` | dynamic rows | 3 | Pending |
| 1707 | 2021 | `1707-2021` | 2 | 143 | 113 | 963 | `buyers`, `expenses`, `sellers`, `shares` | dynamic rows | 3 | Pending |
| 1707A | 2021 | `1707a-2021` | 2 | 153 | 102 | 644 | `gains`, `losses`, `s1_modal_totals`, `s2_modal_totals` | dynamic rows | 3 | Pending |
| 1800 | 2018 | `1800-2018` | 2 | 245 | 111 | 919 | `donees`, `personal_properties`, `real_properties` | dynamic rows | 4 | Pending |
| 1801 | 2018 | `1801-2018` | 2 | 232 | 102 | 773 | 6 dynamic paths: `business_interests`, `family_homes`, `other_personal`, `real_properties`, `shares`, … +1 | dynamic rows, dense bindings | 4 | Pending |
| 2000 | 2018 | `2000-dst-2018` | 2 | 157 | 158 | 1244 | `schedule1`, `schedule2`, `schedule3`, `schedule4` | comb-heavy, dynamic rows | 3 | Pending |
| 2000OT | 2018 | `2000-ot-2018` | 2 | 158 | 73 | 614 | `properties`, `shares` | dynamic rows | 3 | Pending |
| 2200A | 2020 | `2200a-2020` | 3 | 230 | 41 | 752 | `others`, `schedule` | multi-page, dynamic rows | 3 | Pending |
| 2200AN | 2018 | `2200an-2018` | 2 | 238 | 86 | 695 | `automobiles`, `goods`, `other_goods` | dynamic rows | 3 | Pending |
| 2200C | 2018 | `2200c-2018` | 2 | 140 | 40 | 677 | `schedule` | dynamic rows | 2 | Pending |
| 2200M | 2018 | `2200m-2018` | 2 | 195 | 86 | 695 | `schedule` | dynamic rows, dense bindings | 3 | Pending |
| 2200P | 2020 | `2200p-2020` | 2 | 307 | 40 | 712 | `schedule` | dynamic rows, dense bindings | 4 | Pending |
| 2200S | 2018 | `2200s-2018` | 2 | 105 | 65 | 715 | `beverages`, `others` | dynamic rows | 2 | Pending |
| 2200T | 2020 | `2200t-2020` | 3 | 308 | 115 | 1341 | `others`, `schedule` | multi-page, dynamic rows | 4 | Pending |
| 2550M | 2007 | `2550m-2007` | 2 | 332 | 18 | 52 | 7 dynamic paths: `sales_schedule`, `schedule_2`, `schedule_3a`, `schedule_3b`, `schedule_6`, … +2 | dynamic rows, dense bindings | 4 | Pending |
| 2550Q | 2024 | `2550q-2024` | 2 | 211 | 150 | 1083 | 7 dynamic paths: `item_19_additional_rows`, `item_42_additional_rows`, `item_47_additional_rows`, `item_56_additional_rows`, `schedule_1`, … +2 | comb-heavy, dynamic rows, dense bindings | 4 | Pending |
| 2551Q | 2018 | `2551q-2018` | 2 | 129 | 111 | 788 | `schedule_1` | dynamic rows | 3 | **Done in #718** |
| 2552 | 2018 | `2552-2018` | 2 | 271 | 73 | 537 | `exempt_transactions`, `non_taxable_transactions`, `schedule` | dynamic rows, dense bindings | 4 | Pending |
| 2553 | 1999 | `2553-1999` | 1 | 72 | 19 | 60 | `schedule` | dynamic rows | 1 | Pending |

## Notes

- A form can have fixed schedule pages even when it has no dynamic row path; the dynamic-row column names only rows the form engine can add or repeat.
- Comb slots are not separate writer keys: one writer value is distributed across the slots by the print engine.
- The inventory intentionally uses today's frozen HTML as the reference source. Official BIR PDFs are not inputs to the port or its proof.
