# Print fidelity: native-only consistency check (handover)

Branch `html-removal/print-fidelity-k3-wip`, started from `html-removal/print-fidelity` at 6cbb374c5.
This branch holds the unfinished kind 3 work as it stood when the Mac paused. Continue here.

## Rule (owner decision, 2026-12-16)

Native print is no longer compared with the old HTML/WebKit print. The HTML forms have their own defects, and
comparing against them pushes native back toward those defects. Native pages are checked for their own
inconsistencies instead, across all 44 forms and every page, blank and filled. Only the owner accepts a remaining
difference, and only in plain words. Report each finding with pictures.

## Done on html-removal/print-fidelity (pushed, review PASS)

- 1181048a1 and faf8f2c0b, kind 1: a continued band header prints "(continued)" in the place of its
  "(attach/use additional sheet/s ...)" note. When the heading shares that caption, the heading text stays.
  Tests: `band_continuation::continued_heading_tests`.
- 6cbb374c5, kind 2: a plain value in a field with a writing line drawn inside its cell stays on that one line
  (shrunk, or shortened with "..." at the print floor, full text in "Entries continued from the form").
  Test: `tests/writing_line_values.rs`. `tests/golden_fill.rs` keeps a `NATIVE_DEPARTURES` list (sample,
  cell, exact native text, size, reason) where native deliberately differs from the HTML oracle goldens.

## Kind 3 (this commit, unfinished)

Goal (conductor): amounts in one table row print at one size and on one baseline; when a value doesn't fit,
shrink the whole row consistently rather than one cell. No amount may run outside its own box.

What `crates/bir-sheet/src/fill.rs` does now:
- A right-aligned amount is fitted in the box it is drawn in, the padded input from
  `input_with_writer_value_padding`. It used to be fitted in the unpadded box, which let 2200P p2 "12,500.01"
  print 1 pt past its cell's left edge.
- `CellWork.plain_amount` is set in `fill_plain_cell` for a cell that prints one formatted peso amount and is
  neither an identifier (`is_identifier_cell`) nor a rate.
- `finish()` gives every plain amount in one table row the smallest fitted size in that row. A row is the same
  paper, page, cell top and cell height, each to 0.5 pt. Runs are anchored at their box's middle, so one size
  also means one baseline.
- Unit test `fill::amount_row_tests::amounts_fit_their_drawn_box_and_share_one_size_per_row`. Before the change
  it reports 8 problems (6 overflows, 2 mixed rows); after it, none.
- `tests/golden_fill.rs` `NATIVE_DEPARTURES` now pins text and size. It covers 2200M p2c197 (kind 2) and 2200P
  p2c100/102/108/245/247/248/405 (kind 3) for samples 2200P-03132025 and 2200P-03142025. `golden_fill` passes.

Still failing:
`cargo test -p bir-sheet --test fill_print_map_contract` ->
`right_aligned_amounts_measure_before_encoded_value_padding` panics at
`crates/bir-sheet/tests/fill_print_map_contract.rs:50`. It asserts that 2200P p2c108 "125,000.10" keeps 9.07 pt,
which holds only when the amount is measured before its 2 pt value padding (the HTML writer's way). Kind 3
measures in the drawn box on purpose. Rewrite this test to say the new behaviour: the amount fits its drawn
(padded) box. Pin the native size the fill now gives, and check it against the drawn box width.
Then run the whole bir-sheet suite (below) and commit kind 3.

## What's left, in order

1. Finish kind 3: the test above, then the full suite and clippy.
2. Two review hardenings (spin-win-1):
   - `tests/writing_line_values.rs` also asserts that 2200M p2c197's full text "SAND AND GRAVEL" appears in the
     continuation list ("Entries continued from the form").
   - `with_native_departures` asserts every `NATIVE_DEPARTURES` entry matched a sample and that the pinned
     cell has no slots.
3. Owner step 87 ("Yes, plain face (Arimo) on all forms"): typed values print in Arimo on every form. Ten forms
   use Tinos today: 0605, 1601C, 1602Q, 1603Q, 1604E, 1604F, 2200C, 2200P, 2550M, 2553. Form text stays as it
   is. Make it its own commit, with a test that every value run uses Arimo and before/after pictures of two of
   those forms. Arimo is wider than Tinos, so run kind 3's row sizing after the face change.
4. Kind 4, form text touching or crossing lines: 131 hits in 15 forms, mostly 2553 (19), 2550M (8) and
   1701Q (4). Examples: 2000-OT p1 item number "13" on the thick left border; 2200A p2 caption running across
   the column line into "Export"; descenders on lines in 1600WP "Registered" and 2550M "Treaty?"; on 1701 the
   strike that draws the peso sign runs into the following "3".
   Not defects: the peso sign itself (a P with a strike) and 1801's "1st" italic overlap.

## How to run the native check

```sh
CARGO_BUILD_JOBS=6 cargo build --locked --release -p bir-pdf-compare --bins
target/release/fidelity_gate_harness blank  scripts/fidelity_gate/blank-print-input        out/native-blank
target/release/fidelity_gate_harness filled crates/bir-app-api/tests/v2-print-input        out/native-filled
python3 -I scripts/print_sweep/native_check.py out/native-blank  out/blank.json
BLANK_DIR=out/native-blank python3 -I scripts/print_sweep/native_check.py out/native-filled out/filled.json
```

The harness writes `<stem>.pdf` and `<stem>.cells.json` (value cells and comb slots in page points).
`native_check.py` needs `mutool` and `pdfinfo` (poppler). It reads glyphs (`mutool draw -F stext`) and
filled rectangles (`mutool trace`). Any glyph that also prints on the same form's blank page counts as form
text (`BLANK_DIR`); everything else counts as a value. Checks:
- text over text
- value or caption crossing a line
- value off-centre in its comb box (drawn dividers only)
- baselines disagreeing in one comb
- value running outside its box
- values differing in size or baseline in one row
- value in a different face from the page's other values
- line stopping short of its join (every sampled hit was false; ignore it)

Review hits by eye before reporting. The checker is a finder, not a judge.

## Picture conventions

- Every finding and every fix comes with pictures of native only: the boxed spot at 600 dpi (pdftoppm crop
  plus a red box), and for fixes "before | after" side by side or stacked at the same spot. Label each panel.
- No taxpayer data in pictures. The samples are dummy ("SAMPLE ...").
- Each commit is reported to the conductor with its SHA, the native-check counts before and after, the test
  that fails before and passes after, and the pictures.

## Repo rules for this work

- Commits use `git -c user.name=hexuria -c user.email=295542929+hexuria@users.noreply.github.com`.
  Push with `--no-verify`. Never amend, rebase or force. Never push to main, feat/html-removal or
  html-removal/union.
- Public text (commits, PRs) states only the new behaviour and its tests.
- No live BIR, nothing to the production relay; app runs use `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1
  BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`.
