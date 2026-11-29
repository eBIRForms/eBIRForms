# PR #699 — wide continuation columns, before and after

The 2200M Schedule 1 continuation table, rendered to PDF and captured as PNG.
All values are invented: row 11 carries tax due 2,000,000.00 (column J), tax
due adjustment 1,000,000.00 (column K), total tax due 999,999,999.99
(column L), place of removal "PROVINCE 11", description "MINERAL", and
smaller rate and base values in the other columns.

Both pictures were rendered from the same standalone continuation markup with
the frozen sheet's `* { box-sizing:border-box }` base rule, through headless
Chromium's print-to-PDF.

- `2200m-sched1-before-f9526f6f.png` — built from commit
  `f9526f6fba8350fa4bf45e12c5863076adadf803`. The picture shows the fixed
  even column layout: "PROVINCE 11" breaks mid-token as "PROVINC E 11",
  the amounts of columns J and K print over each other, and the table runs
  past the right edge of the page's content column.
- `2200m-sched1-after.png` — built from commit
  `fa414a4f3b3cee6d4dc5de63723a598a841b8a15`. The picture shows the measured column layout: every
  value of row 11 prints on one line, no two amounts touch, and the table's
  right edge stays inside the content column. Some long header labels still
  wrap inside their cells.
