# 2307's Part III rows: every printed column its own cell

Form 2307 (January 2018) prints on its frozen sheet. Part III's two payment
sections repeat one row shape: nature of payment, ATC, the three months,
the total and the tax withheld, divided on the paper by printed vertical
rules. The sheet's lattice merged each row's first three columns (and the
last two) into single cells whose inputs share one `name=`, so a joined
value printed into every column of the merge at once. The html repository's
correction records C08/C09 split the merged cells at the printed column
dividers (the records, their generator and the pinning test live in
hexuria/buwiz-forms-html `tools/formgen/corrections/`); this folder shows
the corrected sheet printing.

The pictures are 400% strips of the filled sheet (the fill is
`write_proof_document` in `crates/bir-print/tests/print_2307_columns.rs`,
rendered headless). Each row holds a different readable value in every
column; nothing repeats across a row:

- `exp-row01-first.png` / `bus-row01-first.png`: the first payment row of
  each section (ED01/BD01 in the nature column, W10 in ATC, distinct amounts
  in the three months, the total and the tax).
- `exp-row05-middle.png` / `bus-row05-middle.png`: a middle row.
- `exp-row10-last.png` / `bus-row10-last.png`: the last payment row.
- `exp-totals.png` / `bus-totals.png`: the section totals, including the
  month-1 total box the lattice had merged into the row's label cell.

The pinning test is `every_joined_key_prints_into_exactly_its_own_cell` in
the same file: every writer key the sheet joins, filled alone, prints into
exactly its own cell and no input anywhere else on the page.
