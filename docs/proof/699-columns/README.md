# PR #699 — wide continuation columns, before and after

The 2200M Schedule 1 continuation table with long adjacent amounts, rendered
to PDF and captured as PNG. All values are invented.

Row 11 carries tax due 2,000,000.00 (column J), tax due adjustment
1,000,000.00 (column K) and total tax due 999,999,999.99 (column L).

- `2200m-sched1-before-f9526f6f.png` — at `f9526f6f` (before the column
  sizing fix): the fixed layout gives each data column about 41 pt at the
  7.5 pt print floor, so adjacent amounts print over each other and the
  table runs past the right content edge.
- `2200m-sched1-after.png` — at the PR head with the column sizing fix:
  amount columns are 58 pt each (wide enough for 999,999,999.99), text
  columns share the rest, the whole table is exactly the 556 pt content
  width, and no glyphs overlap.

Both pages were printed from the same standalone continuation markup the
`adjacent_long_amounts_do_not_overlap_in_the_wide_continuation_table` test
renders (continuation pages only, not the full frozen sheet).
