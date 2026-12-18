# 2200M "Others (specify)" names print on the baseline of their table row

Branch `html-removal/print-fidelity-2200m-names`, commit 8a730d333e on union-next 195fe43f22
(`crates/bir-sheet/src/fill.rs`, `crates/bir-sheet/src/ops.rs`). Follows the note of
2026-12-18 13:13 UTC under R5.

A value typed on a writing line the form draws in its cell stands where the other
one-line values of its table row stand: the boxes of the row (same top and height, same
face and size), where they agree, give it their top and bottom insets and their line
height. Where the row's baseline would not stay one CSS pixel (0.75 pt) clear above the
writing line, the value stays where the form has it. Across the 44 forms the cells this
applies to are the four 2200M Schedule 1 names: p2c100, p2c108 and, in the imported
table, p2c197, p2c204 (pinned by a test).

## What prints differently (every page of the 44 forms, blank and every sample)

304 pages rendered before and after (91 blank, 213 filled). Lines, fills and images are
equal on every page; text differs on 2 pages: 2200M page 2 of both samples.

| Row | Name's baseline | Values beside it | Row number | Above its writing line |
| --- | --- | --- | --- | --- |
| Schedule 1 row 1 (p2c100) | 378.93 (as before) | 378.93 | 379.39 | 1.45 pt |
| Schedule 1 row 2 (p2c108) | 394.73 (1.32 pt lower) | 394.73 | 394.88 | 1.14 pt |
| Imported row 1 (p2c197) | 651.58 (1.32 pt lower) | 651.58 | 651.61 | 1.02 pt |
| Imported row 2 (p2c204) | 667.38 (1.32 pt lower) | none typed in the samples | 667.42 | 1.03 pt |

The "2.50" beside the imported row 1 name moves 1.32 pt lower with it, onto the baseline
its own box gives it (the row rule held it on the name's baseline before). Nothing else
moves.

## Tests

`fill::writing_line_row_tests`, four tests:
- every print-map sample: a value on a writing line prints on the baseline of each
  one-line value beside it (34 compared; 26 of them stand off without the change);
- the four 2200M names with every box of their rows typed: each on its row's baseline,
  above its writing line (fails without the change);
- the cells that take their row's place across the 44 forms are exactly those four;
- a value whose row baseline would reach its writing line stays as the form has it.

## Checks on 8a730d333e

- fmt 0; clippy with and without `convert` 0; bir-sheet suite 33 targets, 376 passed, 0 failed.
- Native check per kind, before -> after: "values differ in one row" filled 9 -> 7 (old
  checker) and 6 -> 4 (corrected checker); every other kind equal, blank equal
  (370 / 110), nothing new.

## Pictures (600 dpi, before | after, the name column boxed)

- `names-2200M-p2-schedule1-rows.png`
- `names-2200M-p2-schedule1-imported-rows.png`
