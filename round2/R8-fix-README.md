# 1701MS contact number and continued table rows (html-removal/print-fidelity-r8)

Branch `html-removal/print-fidelity-r8` on union-next `45ebc9b01e`: `3eff7c6557` (contact number), `e942107213` (continued rows).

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

The schedule's total row on a continuation page is the form's own row, copied as the form draws it, and keeps its height here; the row-height test and the ink test leave it out.

Render of all 304 pages against the first commit: 12 filled pages differ, all continuation pages (1707-07152025 p3, 1707-08292025 p3, 1800-03112025 p3-4, 1801-09152025 p3-4, 1801-09162025 p3-8): rows and what follows them stand lower, no text and no type size changes. No sample changes its page count (1801-09162025 stays at 8 pages). No blank page differs. The page check gives the same findings per kind.

| Picture | What it shows |
| --- | --- |
| R8-1801-p3-continuation-amount-rows-600dpi.png | 1801-09162025 page 3, the first rows of the fair market value column, before \| after |
| R8-1801-p3-continuation-page-150dpi.png | the same page, both continued tables, before \| after |

## Checks on `e942107213`

cargo fmt clean; clippy -D warnings clean with and without the converter; bir-sheet suite 33 targets, 390 passed, 0 failed; bir-core sample_payloads_test 158 passed; bir-print library tests 292 passed; scripts tests 1,491 run, OK. No pinned page count and no sheet digest moved.
