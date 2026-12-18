# R13: a check box in the row under a plain value prints the four edges its sheet draws

Branch `html-removal/print-fidelity-r13`, commit 284222c444 on union-next 195fe43f22
(one file: `crates/bir-sheet/src/fill.rs`).

A rule that stands clear of a plain value's cell, more than the hairline between two
rows (0.5 sheet units) above or below it, is not one of that cell's separators and
stays whole. Rules in hairline contact with the cell are treated as before.

## What prints differently (every page of the 44 forms, blank and every sample)

304 pages rendered before and after (91 blank, 213 filled). Lines, fills or images
differ on 9 pages, all page 1 of three forms; every other page is equal.

| Form | Pages | What prints |
| --- | --- | --- |
| 1801 | blank + 3 samples | item 9 "Yes" and "No" boxes: four lines and the white fill as the sheet draws them; the grey block behind them at its drawn height |
| 2000-OT | blank + 2 samples | the box before "Buyer/Transferee": four lines and its fill as drawn; the row line above it in one piece |
| 2200AN | blank + 1 sample | the grey "7A ZIP Code" block at its drawn height (no visible change) |

Text moves on 4 filled pages only, one character each: the X of the checked box
stays in the middle of its box (1801 "No" on three samples: 0.89 pt down; 2000-OT
06162025: 0.98 pt down). Every lone X in a drawn box: 419 filled / 113 blank, least
clearance 0.70 pt, as before.

## Tests

- `fill::check_box_tests::every_check_box_prints_the_four_edges_its_sheet_draws_once_each`:
  on every print-map sample of every form, each check box whose sheet draws four
  lines around it (1,417 boxes on 43 forms, counted in the test) prints the same
  lines and fill, once each, lower only by what its row moved. Without the change
  it names 8 boxes (1801 p1c27 and p1c28 on three samples, 2000-OT p1c34 on two).
- `fill::rect_separator_tests::a_box_drawn_in_the_row_below_keeps_its_four_edges_and_its_fill`
  (fails without the change) and `a_rule_a_hairline_under_the_cell_still_meets_it`.

## Checks on 284222c444

- fmt 0; clippy with and without `convert` 0; bir-sheet suite 33 targets, 375 passed, 0 failed.
- Native check, per kind, before -> after: old checker blank 370 -> 370, filled 285 -> 285;
  corrected checker blank 110 -> 110, filled 282 -> 282; no finding gone, none new.

## Pictures (600 dpi, before | after)

- `R13-1801-p1-yes-no-blank.png`, `R13-1801-p1-yes-no-filled.png`
- `R13-2000OT-p1-box-blank.png`, `R13-2000OT-p1-box-filled.png`
- `R13-2200AN-p1-grey-block.png`
