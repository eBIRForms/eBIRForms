# Print fidelity: native-only consistency check (handover)

Status 2026-12-18: kinds 1 to 4, values in Arimo and the test hardenings are merged in `html-removal/union-next`
(ba07a898). The latest check results and the list of remaining hits are in "Recheck on union-next ba07a898" at
the end.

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
python3 -I scripts/print_sweep/bare_inputs.py scripts/fidelity_gate/blank-print-input     out/bare-input
target/release/fidelity_gate_harness blank  out/bare-input                                 out/native-bare
BARE_DIR=out/native-bare python3 -I scripts/print_sweep/native_check.py out/native-blank  out/blank.json
BARE_DIR=out/native-bare BLANK_DIR=out/native-blank python3 -I scripts/print_sweep/native_check.py out/native-filled out/filled.json
```

The harness writes `<stem>.pdf` and `<stem>.cells.json` (value cells and comb slots in page points).
`native_check.py` needs `mutool` and `pdfinfo` (poppler). It reads glyphs (`mutool draw -F stext`) and
filled rectangles (`mutool trace`). Any glyph that also prints on the same form's blank page counts as form
text (`BLANK_DIR`). So does any glyph the form prints with every field empty (`BARE_DIR`, the inputs from
`bare_inputs.py`): the form's own text inside a box (a row number, a code prefix such as "XA", a caption
inside a comb box) is never a value, and a value typed after it is left out of its row's size comparison.
Everything else counts as a value. Checks:
- text over text
- value or caption crossing a line
- value off-centre in its comb box (drawn dividers only)
- baselines disagreeing in one comb
- value running outside its box
- values differing in size or baseline in one row
- value in a different face from the page's other values
- amounts on different sides of their boxes in one row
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

## Recheck on union-next ba07a898 (2026-12-18, task W4-5)

Kinds 1 to 4, values in Arimo and the test hardenings are merged in `html-removal/union-next` at ba07a898. The
sections above describe the work as it stood on 2026-12-17 and are kept for history.

Run: both commits built with `fidelity_gate_harness`, all 44 forms, every page. Blank: 44 PDFs, 91 pages.
Filled: the 80 samples in `crates/bir-app-api/tests/v2-print-input`, 214 pages. "Before" is 9ae5f8b8 (the commit
before kind 1; its counts are the same as the first run on 2026-12-17). "After" is ba07a898.

The checker gained one check in this commit, "amounts align differently in one row": in one table row, a
formatted amount sits on the left of its box while the other amounts sit on the right, or the reverse.

### Counts per check

| Check | Blank before | Blank after | Filled before | Filled after |
|---|---:|---:|---:|---:|
| caption over text | 1 | 1 | 45 | 3 |
| caption crosses a line | 51 | 6 | 106 | 17 |
| value crosses a line | 2 | 2 | 20 | 6 |
| value runs outside its box | 10 | 10 | 2 | 0 |
| value off-centre in its comb box | 145 | 145 | 0 | 0 |
| baselines disagree in one comb | 119 | 119 | 3 | 3 |
| values differ in one row | 10 | 10 | 30 | 30 |
| amounts align differently in one row | 162 | 162 | 27 | 29 |
| value in a different face | 188 | 0 | 0 | 0 |
| line stops short of its join | 86 | 86 | 204 | 204 |

What the merged work removed: values in Tinos (188 to 0), form text on a line (157 to 23), text over text
(46 to 4), values on a line (22 to 8), values outside their box in filled samples (2 to 0).
The blank run has no blank page to subtract, so it counts the form's own printed digits as values. That is why
"off-centre" and "comb baselines" stay at 145 and 119 there: see "Judged not defects" below.

### Counts per form (every check except line joins)

| Form | Blank before | Blank after | Filled before | Filled after | What is left (after) |
|---|---:|---:|---:|---:|---|
| 0605 | 21 | 0 | 0 | 0 | nothing |
| 0619E | 0 | 0 | 0 | 0 | nothing |
| 0619F | 0 | 0 | 0 | 0 | nothing |
| 1600PT | 8 | 8 | 2 | 2 | blank: off-centre 2, comb baselines 1, row size/baseline 5; filled: row size/baseline 2 |
| 1600VT | 1 | 1 | 2 | 2 | blank: comb baselines 1; filled: row size/baseline 2 |
| 1600WP | 4 | 3 | 8 | 5 | blank: outside box 1, row size/baseline 2; filled: row size/baseline 5 |
| 1601C | 4 | 0 | 0 | 0 | nothing |
| 1601EQ | 0 | 0 | 0 | 0 | nothing |
| 1601FQ | 0 | 0 | 0 | 0 | nothing |
| 1602Q | 0 | 0 | 0 | 0 | nothing |
| 1603Q | 3 | 0 | 0 | 0 | nothing |
| 1604C | 13 | 13 | 0 | 0 | blank: comb baselines 1, row alignment 12 |
| 1604E | 4 | 1 | 0 | 0 | blank: comb baselines 1 |
| 1604F | 13 | 9 | 0 | 0 | blank: off-centre 9 |
| 1606 | 0 | 0 | 0 | 0 | nothing |
| 1700 | 19 | 19 | 0 | 0 | blank: off-centre 16, comb baselines 1, outside box 2 |
| 1701 | 18 | 14 | 8 | 0 | blank: off-centre 10, comb baselines 3, outside box 1 |
| 1701A | 6 | 4 | 23 | 13 | blank: caption on line 2, comb baselines 1, outside box 1; filled: caption on line 10, comb baselines 3 |
| 1701MS | 3 | 1 | 6 | 2 | blank: comb baselines 1; filled: row size/baseline 2 |
| 1701Q | 19 | 16 | 7 | 4 | blank: caption on line 4, off-centre 10, comb baselines 1, outside box 1; filled: caption on line 4 |
| 1702EX | 16 | 16 | 0 | 0 | blank: off-centre 14, comb baselines 2 |
| 1702MX | 18 | 18 | 3 | 3 | blank: off-centre 15, comb baselines 3; filled: row size/baseline 3 |
| 1702Q | 13 | 13 | 0 | 0 | blank: off-centre 10, comb baselines 3 |
| 1702RT | 18 | 18 | 0 | 0 | blank: off-centre 15, comb baselines 3 |
| 1706 | 0 | 0 | 2 | 2 | filled: row size/baseline 2 |
| 1707 | 1 | 1 | 0 | 0 | blank: outside box 1 |
| 1707A | 1 | 1 | 0 | 0 | blank: off-centre 1 |
| 1800 | 6 | 6 | 0 | 0 | blank: off-centre 5, comb baselines 1 |
| 1801 | 9 | 9 | 22 | 22 | blank: over text 1, value on line 2, comb baselines 3, off-centre 1, outside box 2; filled: over text 3, value on line 6, caption on line 3, row alignment 10 |
| 2000 | 12 | 12 | 42 | 0 | blank: comb baselines 12 |
| 2000OT | 1 | 0 | 2 | 0 | nothing |
| 2200A | 54 | 52 | 3 | 1 | blank: comb baselines 16, row alignment 33, row size/baseline 3; filled: row size/baseline 1 |
| 2200AN | 0 | 0 | 1 | 1 | filled: row size/baseline 1 |
| 2200C | 94 | 71 | 0 | 0 | blank: off-centre 5, comb baselines 16, row alignment 50 |
| 2200M | 0 | 0 | 24 | 14 | filled: row size/baseline 6, row alignment 8 |
| 2200P | 41 | 16 | 19 | 13 | blank: comb baselines 16; filled: row size/baseline 5, row alignment 8 |
| 2200S | 17 | 17 | 0 | 0 | blank: comb baselines 16, row alignment 1 |
| 2200T | 101 | 101 | 1 | 1 | blank: comb baselines 16, off-centre 23, row alignment 62; filled: row size/baseline 1 |
| 2307 | 0 | 0 | 0 | 0 | nothing |
| 2550M | 75 | 0 | 35 | 3 | filled: row alignment 3 |
| 2550Q | 15 | 14 | 3 | 0 | blank: off-centre 9, comb baselines 1, row alignment 4 |
| 2551Q | 1 | 1 | 0 | 0 | blank: outside box 1 |
| 2552 | 0 | 0 | 0 | 0 | nothing |
| 2553 | 59 | 0 | 20 | 0 | nothing |

### Remaining real hits

Pictures are on branch `proof-media/print-fidelity-native`, folder `remaining-ba07a898/`. Each one shows native
print at ba07a898 with the spot boxed in red. Close-ups are 600 dpi (1200 dpi for single glyphs), whole pages 150 dpi.

**A. Amounts on different sides in one table row (182 cells, 10 forms).** In these columns the amount starts at the
left edge of its box; the other amount columns of the same table are right-aligned. Every cell is boxed on the
page picture.

| Form | Print | Page | Cells | Pictures |
|---|---|---:|---:|---|
| 1604C | blank | 1 | 12 | `A-1604C-blank-p1-page-150dpi.png`, `A-1604C-blank-p1-closeup-600dpi.png` |
| 2200A | blank | 2 | 24 | `A-2200A-blank-p2-page-150dpi.png`, `A-2200A-blank-p2-closeup-600dpi.png` |
| 2200A | blank | 3 | 9 | `A-2200A-blank-p3-page-150dpi.png`, `A-2200A-blank-p3-closeup-600dpi.png` |
| 2200C | blank | 2 | 50 | `A-2200C-blank-p2-page-150dpi.png`, `A-2200C-blank-p2-closeup-600dpi.png` |
| 2200S | blank | 2 | 1 | `A-2200S-blank-p2-page-150dpi.png`, `A-2200S-blank-p2-closeup-600dpi.png` |
| 2200T | blank | 2 | 43 | `A-2200T-blank-p2-page-150dpi.png`, `A-2200T-blank-p2-closeup-600dpi.png` |
| 2200T | blank | 3 | 19 | `A-2200T-blank-p3-page-150dpi.png`, `A-2200T-blank-p3-closeup-600dpi.png` |
| 2550Q | blank | 2 | 4 | `A-2550Q-blank-p2-page-150dpi.png`, `A-2550Q-blank-p2-closeup-600dpi.png` |
| 1801 | filled | 2 | 1 | `A-1801-filled-p2-page-150dpi.png`, `A-1801-filled-p2-closeup-600dpi.png` |
| 1801 | filled | 3 | 1 | `A-1801-filled-p3-page-150dpi.png`, `A-1801-filled-p3-closeup-600dpi.png` |
| 1801 | filled | 5 | 5 | `A-1801-filled-p5-page-150dpi.png`, `A-1801-filled-p5-closeup-600dpi.png` |
| 2200M | filled | 2 | 4 | `A-2200M-filled-p2-page-150dpi.png`, `A-2200M-filled-p2-closeup-600dpi.png` |
| 2200P | filled | 2 | 4 | `A-2200P-filled-p2-page-150dpi.png`, `A-2200P-filled-p2-closeup-600dpi.png` |
| 2550M | filled | 2 | 3 | `A-2550M-filled-p2-page-150dpi.png`, `A-2550M-filled-p2-closeup-600dpi.png` |
| 1801 | filled, second sample | 2 | 1 | `A-1801-filled-p2-second-sample-closeup-600dpi.png` |
| 2200P | filled, second sample | 2 | 1 | `A-2200P-filled-p2-second-sample-closeup-600dpi.png` |

Columns: 1604C "Adjustment"; 2200A and 2200T "Export/Exempt"; 2200C columns A, B, C, H, I; 2200S "Others" row;
2550Q Schedule 1 columns F and G; 2550M Schedule 6 "Applied current mo."; 2200M "Export (B)"; 2200P rate and
volume columns; 1801 Schedule 1 and 2 "Exclusive" and "Conjugal/Communal".

**B. 2200AN page 2, "Others (specify)" tax code box.** The box after the printed "XG" prints the whole code again
("XG" then "XG130", at 3.6 pt), and an empty row prints "XG" then "XG". `B-2200AN-p2-atc-box-600dpi.png`

**C. 1702MX page 3, Schedule 6.** The row number runs straight into the typed description ("2FRINGE", "3RD COST",
"4OTHERS"), and "Legal Basis" sits 0.66 pt lower than the description beside it (3 rows).
`C-1702MX-p3-schedule6-600dpi.png`

**D. 2200T page 1, contact number and e-mail boxes.** Each character sits 1.3 to 1.5 pt right of the middle of its
box, next to the tick mark (23 boxes measured; the whole row looks the same).
`D-2200T-p1-contact-email-600dpi.png`

**E. Peso sign, 1701A pages 1 and 2, 1701Q pages 1 (three places) and 2.** The strike no longer touches the next
character. It now starts at the middle of the P and ends to its right, so the sign reads like a P with a dash
after it. `E-1701A-p1-peso-1-1200dpi.png`, `E-1701A-p2-peso-2-1200dpi.png`, `E-1701Q-p1-peso-3-1200dpi.png`,
`E-1701Q-p1-peso-4-1200dpi.png`, `E-1701Q-p1-peso-5-1200dpi.png`, `E-1701Q-p2-peso-6-1200dpi.png`

**F. 1801 page 1, X marks.** Three X marks touch the top or right edge of their check box by 0.3 to 0.6 pt.
`F-1801-p1-check-marks-600dpi.png`

**G. Small steps inside one row.**
- 1600WP page 1: 15D prints 0.66 pt lower than 15A to 15C; the two period date boxes differ by 0.66 pt.
  `G-1600WP-p1-row-1-600dpi.png`, `G-1600WP-p1-row-2-600dpi.png`
- 2200M page 2: three rows, the first column sits 0.66 to 1.32 pt higher than the rest.
  `G-2200M-p2-row-1-600dpi.png`, `G-2200M-p2-row-2-600dpi.png`, `G-2200M-p2-row-3-600dpi.png`
- Text and codes 0.4 to 1.4 pt apart in size in one row: 1701MS page 1 (tax code beside its description), 1706
  page 2 (description beside amounts), 2200P page 2 Schedule 1 (place name beside amounts), 1600PT blank page 2
  (rate beside amounts). `G-1701MS-p1-row-600dpi.png`, `G-1706-p2-row-600dpi.png`,
  `G-2200P-p2-schedule1-row-600dpi.png`, `G-1600PT-blank-p2-rate-vs-amount-600dpi.png`

**H. Identifiers squeezed into narrow columns.** 1600PT and 1600VT page 2: the 12-digit TIN prints at about 5 pt
beside 7 to 8 pt values. 2200P page 2 "Others": the code suffix prints at 6.7 pt, raised, beside 9.3 pt values.
`H-1600PT-p2-tin-column-600dpi.png`, `H-1600VT-p2-tin-column-600dpi.png`, `H-2200P-p2-atc-suffix-600dpi.png`

**I. 1801 continuation page 3.** Two amounts print without thousands separators ("1500000", "1750000.50") beside
"1,750,000.51". `I-1801-p3-amounts-without-separators-600dpi.png`

### Judged not defects

- The form's own bold printed digits (year "20", branch "00000", form and tax codes, "0 %") and the decimal dot of
  amount boxes: the 122 "off-centre" hits apart from D, and all 122 "comb baselines" hits. Every box is shown in
  `N-form-digits-off-centre-1.png`, `N-form-digits-off-centre-2.png` and
  `N-form-digits-and-decimal-dots-baselines.png`.
- Captions that sit inside a value cell, such as "(specify)" beside its writing line: the 10 "outside box" hits on
  blank pages. `N-captions-in-value-cells-1.png` to `-3.png`
- 1801 "1st": the raised "st" overlaps the italic "1" by design (4 "over text" hits).
- "Line stops short of its join" (290 hits): every sampled hit was false, as before.

## Recheck on union-next 45ebc9b0 (2026-12-18, task R8)

Round 2 (R1 to R7, R10 to R13 and the 2200M names) is merged in `html-removal/union-next` at 45ebc9b0. Run as in
"How to run the native check", every page of the 44 forms. Blank: 44 PDFs, 91 pages. Filled: the 80 samples, 213
pages (2200AN-06302025 has 2 pages now: its "Others" code fits its box, so nothing of it continues on an
additional sheet).

Two checkers were run so that the numbers compare with the sections above. "Tree" is
`scripts/print_sweep/native_check.py` as merged, with `BARE_DIR`. "Earlier" is the checker before the
bare-form pass, which still counts the form's own printed digits as values on blank pages. "Before" is
195fe43f, the head before R10, R13 and the 2200M names.

### Counts per check

| Check | Tree, blank | | Tree, filled | | Earlier, blank | | Earlier, filled | |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| | before | 45ebc9b0 | before | 45ebc9b0 | before | 45ebc9b0 | before | 45ebc9b0 |
| caption crosses a thick rule | 23 | 0 | 66 | 0 | 23 | 0 | 66 | 0 |
| caption over text | 1 | 1 | 3 | 3 | 1 | 1 | 3 | 3 |
| values differ in one row | 0 | 0 | 6 | 4 | 9 | 9 | 9 | 7 |
| baselines disagree in one comb | 0 | 0 | 3 | 3 | 119 | 119 | 3 | 3 |
| value off-centre in its comb box | 0 | 0 | 0 | 0 | 122 | 122 | 0 | 0 |
| value runs outside its box | 0 | 0 | 0 | 0 | 10 | 10 | 0 | 0 |
| line stops short of its join | 86 | 86 | 204 | 204 | 86 | 86 | 204 | 204 |
| total | 110 | 87 | 282 | 214 | 370 | 347 | 285 | 217 |

No other check has a hit: caption or value crossing a line, value in a different face, amounts on different
sides in one row are all 0, blank and filled.

### Every remaining finding, judged by eye

Pictures are on `proof-media/print-fidelity-native`, folder `round2/`.

The form's own design (not defects):

- "Line stops short of its join", 86 blank and 204 filled (2550M 84, 1600WP 75, 0605 20, 2553 16, 2550Q 3,
  1801 2, 1701MS 2, 2551Q 1, 1706 1 in the filled run): white value boxes that stand 0.3 to 1.2 pt off the line
  of their row, and the tick marks of divided boxes. The forms draw them so.
  `R8-own-0605-p1-box-edges-600dpi.png`
- "Caption over text", 1 blank and 3 filled, all 1801 page 1: the raised "st" of "1st" overlaps the italic "1"
  by 0.45 pt. The form's own wording. `R8-own-1801-p1-1st-600dpi.png`
- "Baselines disagree in one comb", 3 filled (1701A-122025-joint-many, -joint-more and -more, page 3, the TIN
  in the heading of the continuation page): the last five digits "0 0 0 0 0" are the form's own bold branch
  code and stand 0.70 pt off the typed digits. Page 2 of the form prints them the same.
  `R8-own-1701A-p3-tin-last-digits-600dpi.png`
- 1701MS page 1, item 18 (no checker hit, seen by eye): the description box is 113 pt wide and "MIXED INCOME-
  GRADUATED IT RATES" needs 144 pt at the row's 7.5 pt, so it prints as "MIXED INCOME-..." and in full under
  "Entries continued from the form". `R8-own-1701MS-p1-short-description-400dpi.png`
- Carried over, unchanged: the bold "0.00" of 1702MX page 2 item 16, the three plain-P peso amounts without a
  stroke (1701A page 2, 1701Q pages 1 and 2), the bold row numbers of 1600PT, the "XA" of 2200A, the lone "XG"
  of an empty 2200AN "Others" row, and the 2200P "Others" code at the size of its prefix.

For the owner (questions in the picture pack):

- "Values differ in one row", 4 filled (1600PT-062025 and 1600VT-062025, page 2, two rows each): the 12-digit
  TIN prints at 4.96 and 4.92 pt in its 34.6 pt column beside 7.06 and 7.90 pt values. A larger TIN needs the
  form's column line moved. `R3-owner-question-1600PT-p2-tin-column-600dpi.png`,
  `R3-owner-question-1600VT-p2-tin-column-600dpi.png`
- The side of plain numbers that are not amounts (no checker hit). Right today: areas and number of shares
  (1606, 1800, 1801, 2000-OT) and the 2550M "Number of sheets attached" (right-hand division). Left today: the
  2200AN number of units, the 2550M page 2 life in months, the 2200M page 2 typed tax rate.
  `R8-question-2200AN-p2-number-of-units-600dpi.png`, `R8-question-2550M-p2-life-in-months-600dpi.png`,
  `R8-question-2200M-p2-tax-rate-600dpi.png`
- Captions that print smaller since R10 so that they clear their lines; the smallest is the instruction line of
  2550M page 1 at 5.13 pt.

Defects (found by eye and by measure; the checker has no check for either; neither comes from round 2). Both
are being fixed on `html-removal/print-fidelity-r8`:

- **1701MS page 1, item 10 Contact Number, column A (cell p1c35).** The number prints on the right of its box.
  The same item in column B (p1c36) and every other value of both columns print on the left. One cell, both
  1701MS samples. `R8-defect-1701MS-p1-contact-number-side-600dpi.png`
- **1801 continuation pages, Schedule 1 (real properties), sample 1801-09162025, pages 3, 5 and 7.** The rows
  are 7.6 to 7.8 pt high and the amounts print at 7.5 pt, so they stand on the line under them: 258 digits on 46
  text lines within 0.35 pt of that line (nearest 0.13 pt; 203, 36 and 19 digits per page), and the commas reach
  into it. Samples 1801-09152025 and 1801-06052025 have no such row.
  `R8-defect-1801-p3-amounts-on-row-line-600dpi.png`, `R8-defect-1801-p3-table-200dpi.png`

## After the R8 fixes D1 to D5 (2026-12-19)

Five fixes followed the check above, each one commit with a test that fails without it, on two branches from
45ebc9b0: `html-removal/print-fidelity-r8` (D1, D2, D4) and `html-removal/print-fidelity-r8-numbers` (D3, D5).
Each was verified by the other print fixer on an own build and render.

- D1 3eff7c6557: 1701MS page 1, item 10: the contact number of column A prints on the left, like column B.
  Test `fill::sibling_column_tests`.
- D2 e942107213: a continued row is as tall as the form's own row and is ruled with the form's own row line; the
  lowest ink of an amount stays 0.25 pt above the line under its row. 12 continuation pages (1707, 1800, 1801).
  Tests `ops::continued_row_tests`, `band_continuation::continued_row_height_tests`.
- D4 6a2934b9ad: on the form's own pages and on a copied total row, the one-line values of a row whose ink would
  come nearer than 0.25 pt to the line under their boxes rise together by what the row lacks (under one pixel,
  within the box). 16 filled pages (1801, 2550M, 2550Q). Four rows of 2550Q page 2 are too low for their type and
  keep less; the test names them. Tests `ops::row_line_clearance_tests`, `tests/value_grid.rs`.
- D3 daa0f825c3: a typed number stands on the side of the numbers around it. A number that counts or measures
  stands with the amounts of its row (2200AN number of units, 2550M page 2 life in months: right). A typed number
  in a column where the form prints its own figures stands as those figures do (the typed rates of the excise
  forms: centre). A column of an extra sheet stands on the side its column has on the form's own page (2000-OT
  number of shares: right; 2200M rate column and 2200P "Others" code: centre). Identifiers stay where their field
  puts them. Tests `fill::typed_number_side_tests`, `continuation::page_side_tests`. This settles the question
  on the side of plain numbers above.
- D5 1e6453e4d0: a row of the table "Entries continued from the form" is as tall as the most lines any of its
  cells needs, the item label or the full entry, and the page break counts the taller rows. 11 rows on six
  samples (1701MS, 2200M, 2200P). Test `continuation::entries_table_tests`.

Native check on the head of each branch, run as above, against 45ebc9b0:

| Checker | Set | 45ebc9b0 | r8 6a2934b9ad | r8-numbers 1e6453e4d0 |
|---|---|---:|---:|---:|
| tree | blank (44 forms, 91 pages) | 87 | 87 | 87 |
| tree | filled (80 samples, 213 pages) | 214 | 214 | 214 |
| earlier | blank | 347 | 347 | 347 |
| earlier | filled | 217 | 217 | 217 |

Per kind the counts are those of the table above. No finding is gone and none is new on the r8-numbers head; on
the r8 head the only change is that two "line stops short" tick marks of 1801 page 3 sit lower with the taller
rows. Page counts are unchanged (blank 91, filled 213). The checker has no check for any of the five; each fix
carries its own test over every sample.

Both defects named above are fixed (D1; D2 with D4). Left as it is for this release: in tables a value can sit
up to about 0.2 mm higher or lower from one row to the next, because the print places each value on a grid of
whole pixels (every form).

Pictures and notes: `proof-media/print-fidelity-native`, folder `round2/`, files `R8-*`.
