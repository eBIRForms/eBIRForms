# R8 D3: a typed number stands on the side of the numbers around it

Branch `html-removal/print-fidelity-r8-numbers`, commit `daa0f825c34ba524a522047c4af098d188f3eb57` (one commit on union-next `45ebc9b01e`; `crates/bir-sheet/src/fill.rs`, `crates/bir-sheet/src/continuation.rs`).
Pictures: 600 dpi, before (45ebc9b0) | after (daa0f825), own renders of both heads, sample data only.

## The three rules

| Rule | What it says | What moves |
|---|---|---|
| A | A typed number that counts or measures stands on the side of the amounts of its table row. A year or a sequence number stays where its field puts it. | 11 cells, left to right: 2200AN-06302025 page 2 number of units (5), 2550M-082022 page 2 estimated and recognized life in months (6) |
| B | A typed number in a column where the form itself prints figures ("4%", "26.43", "P 6.00"; never a bare whole number, which is an item number) stands as those figures stand. It comes before the row rule. | 6 cells to the centre, on 7 samples: 2200M page 2 imported rate (from the left) and local rate (from the right); 2200S page 2 two rates and 2200P page 2 two rates (from the right). On the blank 2200S the "0.00" of the same rate box moves with them. |
| C | A column of an extra sheet stands on the side on which the form's own filled page prints it (the side of its plain value, or the end its comb is written from). An amount column prints on the right. | 3 columns: 2000-OT Schedule 1.B number of shares (left to right), 2200M Schedule 1 rate column (E) (right to centre), 2200P Schedule 1 Others ATC (left to centre); each with its heading |

## Pictures

| Picture | Shows |
|---|---|
| R8-D3-2200M-p2-imported-tax-rate-600dpi.png | B: "2.50" under the form's "6%" and "0%" |
| R8-D3-2200M-p2-local-tax-rate-600dpi.png | B: "4.00" under the form's "4%", "6%", "0%" |
| R8-D3-2200S-p2-tax-rates-600dpi.png | B: "3.50" and "1.25" under "P 12.00" and "Exempt" |
| R8-D3-2200S-blank-p2-tax-rate-600dpi.png | B on the blank form: the "0.00" of the same box |
| R8-D3-2200P-p2-tax-rates-600dpi.png | B: "2.50" and "3.00" under "P10.00" |
| R8-D3-2200AN-p2-number-of-units-600dpi.png | A: units "2", "1", "3" beside the amounts |
| R8-D3-2550M-p2-life-in-months-600dpi.png | A: "120", "60" in columns (E) and (F) |
| R8-D3-2000OT-extra-sheet-shares-600dpi.png | C: "400" under Number of Shares Sold |
| R8-D3-2200M-extra-sheet-tax-rate-600dpi.png | C: the rate column (E) and its heading |
| R8-D3-2200P-extra-sheet-atc-600dpi.png | C: the ATC column and its heading |

## Tests

Each fails without its rule and passes with it; every page and extra sheet of all 80 samples.

- `fill::typed_number_side_tests::a_typed_quantity_stands_on_the_side_of_the_amounts_of_its_row`: without rule A, the 11 cells above. Names the 6 numbers that stay on the left beside amounts: 1600WP sequence numbers (p1c94, p1c102) and the schedule years of 1701 (p4c17) and 1702MX (p4c84, p4c16 on two samples).
- `fill::typed_number_side_tests::a_typed_number_stands_as_the_figures_the_form_prints_in_its_column`: without rule B, 10 typed rates on 7 samples. Names all 12 typed rates and their side (centre), 2200A p3c99 and 2200T p3c135 included.
- `continuation::page_side_tests::a_column_of_an_extra_sheet_stands_as_on_the_page_of_the_form`: without rule C, the 3 columns above. 44 continued columns are compared with their page; named: 2000-OT shares (right), 1707 shares and certificate numbers (left, written from the left on the page). Also named: the 23 continued columns whose page gives no side (1700 Schedule 1, the five 1702-EX popup schedules, the date column of 1707A); they print as before.

## Chain

| Step | Result |
|---|---|
| bir-sheet suite (--features convert) | 33 test binaries, 389 passed, 0 failed |
| clippy --all-targets --features convert, and lib, -D warnings | clean |
| cargo fmt --check | clean |
| bir-core sample_payloads_test | 158 passed |
| bir-print --lib | 292 passed |
| scripts tests | 1491 OK (129 skipped) |
| golden_fill | no file changes |

The three cross-crate runs were made on the text before one type got a name (no behaviour change); the suite, clippy and fmt on the final text.

## Native check, before (45ebc9b0) and after (daa0f825)

| Checker | Set | Before | After |
|---|---|---|---|
| tree | blank (44 forms, 91 pages) | 87 | 87 |
| tree | filled (80 samples, 213 pages) | 214 | 214 |
| earlier | blank | 347 | 347 |
| earlier | filled | 217 | 217 |

No finding gone, none new, per kind and per place. Page counts unchanged (blank 91, filled 213).

## Pages whose text moved

Filled: 2000OT-06162025 p3; 2200AN-06302025 p2; 2200M-03132025 and -03142025 p2, p3; 2200P-03132025 p2, p3; 2200P-03142025 p2; 2200S-06292025 and -06302025 p2; 2550M-082022 p2. Blank: 2200S p2. Nothing else.

## Also seen by the second verifier (workhorse, own render)

- The blank 2200S page 2 changes too: the "0.00" in the typed-rate box stands in the centre (rule B; listed under "Pages whose text moved").
- On the 2200M extra sheet the headings of the empty columns (C), (D), (H) and (I) stand in the centre along with (E): those columns are centred on page 2 of the form, and the sheet follows its page (rule C).
