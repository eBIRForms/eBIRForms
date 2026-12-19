# 1701MS contact number and continued table rows (html-removal/print-fidelity-r8)

Branch `html-removal/print-fidelity-r8` on union-next `45ebc9b01e`: `3eff7c6557` (contact number), `e942107213` (continued rows), `6a2934b9ad` (rows clear of their line).

## 1. 1701MS page 1 item 10: the contact number prints on one side in both columns

A contact number is text, whatever else its label names. The taxpayer's contact number (column A) prints on the left of its box, like the spouse's in column B and every other value of the two columns.

Test: `fill::sibling_column_tests::one_item_prints_on_one_side_in_every_column_of_its_row`: on every print sample, an item the form asks in several lettered columns of one row prints its values on one side (56 items).

Render of all 304 pages against `45ebc9b01e`: text differs on 1701MS page 1 only (the blank form and both samples; the eleven digits stand 115.46 pt further left); lines and fills are equal on every page; the page check gives the same findings per kind.

| Picture | What it shows |
| --- | --- |
| R8-1701MS-p1-contact-number-600dpi.png | 1701MS-122025 page 1, items 8 to 10, before \| after |

## 2. Continuation pages: a continued row has the form's row height, the form's row line, and room for its amounts

On a continuation page a row of a repeating table is as tall as the row of the form it is cloned from and is ruled off with the line the form draws between its own rows; the table's top line stays the form's. A row is also tall enough that the lowest ink of an amount at the row's size (its comma) stays 0.25 pt above the line under the row, wherever the pixel grid puts the baseline.

1801-09162025 pages 3, 5, 7, measured on the print (points on paper): from the baseline of an amount to the line under it 1.32 to 1.98 pt (a comma reaches 1.1 pt under the baseline); the row line is 0.42 pt thick; a continued row is 8.46 pt high.

Tests:
- `ops::continued_row_tests::no_continued_value_comes_nearer_than_the_floor_to_the_line_under_its_row`: every continuation page of every print sample, at sixteen places of the page in the printed document; the ink of every one-line value, descenders and commas included (17,952 placements).
- `ops::continued_row_tests::the_1801_continued_rows_are_ruled_with_the_forms_own_row_line`.
- `band_continuation::continued_row_height_tests::the_ink_floor_makes_only_the_tightest_tables_taller_than_the_forms_row`: all 76 repeating tables of the 44 forms; the tables that grow are pinned with their heights.

Row heights of continued rows, in points of the form's frame (the form's own row -> the continued row):

| Form, page 2 tables | Height |
| --- | --- |
| 1801 (7 tables) | 8.76 to 9.12 -> 9.58 to 10.00 |
| 2550M (7 tables) | 10.08 -> 10.81 |
| 2550Q (3 tables) | 8.50 to 9.21 -> 9.68 to 10.04 |
| 2552 (6 tables) | 10.80 -> 11.15 |

The other 53 tables keep the height of the form's row.

The schedule's total row on a continuation page is the form's own row, copied as the form draws it, and keeps its height (its amount: section 3).

Render of all 304 pages against the first commit: 12 filled pages differ, all continuation pages (1707-07152025 p3, 1707-08292025 p3, 1800-03112025 p3-4, 1801-09152025 p3-4, 1801-09162025 p3-8): rows and what follows them stand lower, no text and no type size changes. No sample changes its page count (1801-09162025 stays at 8 pages). No blank page differs. The page check gives the same findings per kind.

| Picture | What it shows |
| --- | --- |
| R8-1801-p3-continuation-amount-rows-600dpi.png | 1801-09162025 page 3, the first rows of the fair market value column, before \| after |
| R8-1801-p3-continuation-page-150dpi.png | the same page, both continued tables, before \| after |

## 3. The values of a row keep 0.25 pt clear of the line under their boxes

Third commit, `6a2934b9ad`. Where the ink of a one-line value would come nearer than 0.25 pt to the line drawn under its box (the heavy rule along the foot of a box included), the one-line values of its table row rise together by what the row lacks. They keep one baseline; no box, line, type size or caption moves. A raise is less than one pixel (0.75 pt of the form's frame) and keeps the top ink of every value of the row inside its box and 0.25 pt under the line over it. The schedule's total copied onto a continuation page is placed the same way.

Rows raised in the print samples (points of the form's frame):

| Form | Rows | Largest raise |
| --- | --- | --- |
| 1801 page 2, and the copied total rows of its continuation pages | 33 (6 of them copied totals) | 0.63 |
| 2550M pages 1 and 2 | 10 | 0.41 |
| 2550Q page 2 | 4 | 0.31 |
| 2307 page 1 (a long entry on a signature line) | 2 | 0.18 |

Rows too low for their type: 2550Q page 2 has rows 8.50 and 8.61 pt high for 9.2 pt type (8.00 to 8.11 pt of white between their lines; an amount with a comma is 7.60 pt of ink). In four of them the slash of a date or the amounts already stand 0.25 pt under the line over the row, so the row rises as far as that allows: two rows keep 0.24 pt under their amounts, one 0.02 pt (raised 0.16 of 0.39), and in one an amount stays 0.09 pt into the line (no room over the row). These ten values are named in the test.

A value over a writing line inside its box (2200M page 2, the "Others (specify)" names) stands where its row's baseline puts it, 1.0 to 1.5 pt over the line; none is nearer than 0.25 pt.

Tests:
- `ops::row_line_clearance_tests::no_one_line_value_comes_nearer_than_the_floor_to_the_line_under_its_box`: every page and continuation strip of every print sample, 41,200 values.
- `ops::row_line_clearance_tests::the_rows_raised_clear_of_their_lines_are_these`: every raised row by sample, page, cells and raise; each raise under one pixel and inside its bounds.
- `ops::continued_row_tests::no_continued_value_comes_nearer_than_the_floor_to_the_line_under_its_row` covers the copied total row.
- `tests/value_grid.rs`: values print on whole pixels; only the raised rows of these four forms stand off the grid.

Render of all 304 pages against the second commit: 16 filled pages differ, text only, each value 0.06 to 0.56 pt higher on paper: 1801-06052025 p2; 1801-09152025 p2-4; 1801-09162025 p2-6; 2550M-062022, -072022 p1; 2550M-082022, -092022 p1-2; 2550Q-122025Q1-schedules p2. No line, fill or blank page differs; page counts are the same; the page check gives the same findings, none gone and none new. The rendered 2307 sample has no row to raise.

| Picture | What it shows |
| --- | --- |
| R8-D4-1801-p2-schedule1-rows-600dpi.png | 1801-09162025 page 2, Schedule 1 Location, before \| after |
| R8-D4-1801-p3-copied-total-row-600dpi.png | 1801-09152025 page 3, the copied total row, before \| after |
| R8-D4-2550M-p2-schedule-row-600dpi.png | 2550M-092022 page 2, a schedule row, before \| after |
| R8-D4-2550Q-p2-schedule-rows-600dpi.png | 2550Q-122025Q1-schedules page 2: a row too low for its type (first) and a raised row (second), before \| after |

## Checks on `6a2934b9ad`

cargo fmt clean; clippy -D warnings clean with and without the converter; bir-sheet suite 33 targets, 392 passed, 0 failed; bir-core sample_payloads_test 158 passed; bir-print library tests 292 passed; scripts tests 1,491 run, OK. No pinned page count and no sheet digest moved.
