# R8 D5: a row of the entries table is as tall as its tallest cell

Branch `html-removal/print-fidelity-r8-numbers`, commit `1e6453e4d0159e82e8e8cf0b218dcc8a814ceafb` (second commit, on D3 `daa0f825c3`; `crates/bir-sheet/src/continuation.rs`, `crates/bir-sheet/tests/rule6_specify_bands.rs`).
Pictures: before (daa0f825) | after (1e6453e4), own renders of both heads, sample data only.

## The rule

On an extra sheet, a row of the table "Entries continued from the form" is as tall as the most lines any of its cells needs, the "Item / Field" label or the full entry. Every line of a label stands inside its row. The page break counts the taller rows.

## Pictures

| Picture | Shows |
|---|---|
| R8-D5-2200P-extra-sheet-entries-table-600dpi.png | 2200P-03132025 page 3: the two "Place of Removal column" labels take two lines, each in its own row |
| R8-D5-1701MS-extra-sheet-entries-table-300dpi.png | 1701MS-122025-special page 3: the two-line label of item 18 in its row |

## Test

`continuation::entries_table_tests::every_line_of_a_label_or_an_entry_stands_inside_its_row`: every sample that prints the table (24 rows), each line as the print lays it out, against the lines of its row. Without the rule: 11 label lines outside their rows. With it: none, and the 11 rows a label makes taller are named: 1701MS-122025 1, 1701MS-122025-special 2, 2200M-03132025 2, 2200M-03142025 2, 2200P-03132025 2, 2200P-03142025 2.

`tests/rule6_specify_bands.rs` (a 971-character entry on 1701MS) finds the full entry on whichever sheet of the table carries it: behind a two-line-label row the 17-line entry stands whole on a second sheet (the page holds 20 lines: heading 2, the label row 2, the entry 17).

## Chain, on the final text

| Step | Result |
|---|---|
| bir-sheet suite (--features convert) | 33 test binaries, 390 passed, 0 failed |
| clippy --all-targets --features convert, and lib, -D warnings | clean |
| cargo fmt --check | clean |
| bir-core sample_payloads_test | 158 passed |
| bir-print --lib | 292 passed |
| scripts tests | OK (129 skipped) |

## Native check, before (daa0f825) and after (1e6453e4)

| Checker | Set | Before | After |
|---|---|---|---|
| tree | blank (44 forms, 91 pages) | 87 | 87 |
| tree | filled (80 samples, 213 pages) | 214 | 214 |
| earlier | blank | 347 | 347 |
| earlier | filled | 217 | 217 |

No finding gone, none new, per kind and per place.

## Pages that differ

Only extra sheets, six pages: 2200M-03132025 and -03142025 p3, 2200P-03132025 and -03142025 p3 (the rows under a two-line label move down by one line, 9.22 pt on paper); 1701MS-122025 and -special p3 (the line under the row moves down; no text moves). Blank and bare forms: none. No page count changes (blank 91, filled 213).
