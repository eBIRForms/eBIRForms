# R10: captions clear of thick rules and of the lines of their own cell

Fix: `html-removal/print-fidelity-r10` `248927a2` (one commit on union-next `ce1c9b40`), `crates/bir-sheet/src/ops.rs`.
Renders: 44 blank forms and 80 filled samples, before (`ce1c9b40`) and after.

## What the caption pass now does

1. Rules up to 4.5 pt count. A caption within 0.2 pt of a thick rule (over 1.3 pt), or in it, is fitted between the rule
   above and the rule below it with 0.25 pt on both sides, by the least shift, together with the other captions of its
   line between the same two rules (a heading line keeps one baseline).
2. Lines of one heading that stand one above the other keep the pitch the sheet gave them (or their size when that is
   less); only the lines that have to move do.
3. What does not fit at its size prints smaller: the whole line by one share, the largest at which it keeps 0.25 pt from
   both rules.
4. A caption the pass moves or cuts at a column line, or with a column line in a space of its text and a word within
   0.5 pt of it, keeps 0.6 pt from the lines of its column when the column has the room.
5. A fit that would land in a rule, or nearer to another caption than it stood, is not made (none on the 44 forms).

The thin-line passes are as they were.

## Counts

| Check | Before | After |
|---|---|---|
| Rust: captions on or in a thick rule (all 44 forms) | 63 | 0 |
| Rust: parts of captions on a column line | 6 | 0 |
| Rust: headings with their lines pushed together | 1 | 0 |
| Native check, "caption crosses a thick rule", blank / filled | 23 / 66 | 0 / 0 |
| Native check total, checker `2046bf0a`, blank / filled | 397 / 308 | 374 / 242 |
| Native check total, checker `a40c90ed` (the form's own text is no value), blank / filled | 137 / 305 | 114 / 239 |

Every other kind is unchanged on both checkers. bir-sheet suite: 366 passed, 0 failed (363 before, plus the three new
tests). fmt and clippy clean with and without `convert`.

Pixel diff: 12 blank pages and 22 filled pages change, all on the forms below; text moves on 13 blank pages (1701MS p1
moves 0.2 pt, under the 100 dpi diff). For each of the 58 moved lines (166 on the filled samples) the nearest rule or
other text is no nearer than before.

## Every caption that moves

| Page | Lines | What |
|---|---|---|
| 1600WP p1 | 3 | "DLN:" and "PSIC:" 0.21 up; "Part III" + "D e t a i l s of P a y m e n t" 0.67 up; "Agency" 0.91 up ("Drawee Bank/" stays) |
| 1701MS p1 | 7 | every line whose descenders stood 0.00 to 0.14 pt on a 1.3 pt rule, 0.21 to 0.25 up: "Page 1 / 1701-MS / 08/24 P1", "PART I", "PART II" with its note, "Particulars / A. / Taxpayer/Filer / B. / Spouse", "33 TIN of Authorized Representative / 34 Printed Name and Signature", "PART III", the Details of Payment heading row |
| 1701MS p2 | 9 | the same: "Page 2" line, "PART IV", "A. Taxable Compensation Income" with its note, five lines of small notes under items 17 to 25, "PART V" with "(attach proof)", the note under item 27 |
| 2307 p1 | 4 | instruction line 0.68 up; "Part I" and "Part II" headings 0.79 up; "Part III" heading 0.16 up |
| 2550M p1 | 9 | "(To be filled up by the BIR)" + "DLN:" 0.25 up, "PSIC:" 0.31 up; the five lines that print smaller (below) |
| 2550M p2 | 19 | page heading 0.53 up; six schedule titles 0.11 down; "Total (To Item ...)" five lines 0.53 up and one smaller; "A)", "B)", "C)" lines 0.53 up; "(D)" twice 0.63 up; two "(To Item 20B / 20C)" lines 0.34 up |
| 2553 p1 | 1 | instruction line, smaller |
| 2200A p2, p3 | 1 each | "Export/Exempt" 0.51 right: 0.60 pt from its column line (was 0.09) |
| 2200T p2, p3 | 1 each | "Unit of Measure" 0.37 left: 0.60 pt from the line on its right (was 0.23) |
| 2200P p2 | 1 | "Lubricating Oils" 0.26 right (0.34 to 0.60 pt) |
| 2000-OT p1 | 1 | item number "13" 0.42 right (0.18 to 0.60 pt from the border) |

## Lines that print smaller

Room is the distance between the rule above and the rule below; the line needs its ink height plus 2 x 0.25 pt.

| Line | Size | Ink height | Room | Share | At 0.1 pt clearance instead |
|---|---|---|---|---|---|
| 2550M p1 "Fill in all applicable spaces..." | 6.46 to 5.34 pt | 6.02 | 5.48 | 0.827 | 0.877 |
| 2550M p1 "Part II" + "Computation of Tax (...)" | 5.67 to 5.34 pt | 5.29 | 5.48 | 0.941 | no shrink |
| 2550M p1 four labels under the signature lines | 5.67 to 5.13 pt | 5.29 | 5.28 | 0.904 | 0.960 |
| 2550M p1 "Part III" + "Details of Payment" | 6.46 to 5.34 pt | 6.02 | 5.48 | 0.827 | 0.877 |
| 2550M p1 "Drawee Bank/ Agency" (two lines) | 6.46 to 5.68 pt | 12.12 at the sheet's pitch | 11.16 | 0.879 | 0.904 |
| 2550M p2 "Total (To Item 23C)" | 6.56 to 6.40 pt | 6.11 | 6.46 | 0.975 | no shrink |
| 2553 p1 "Fill in all applicable spaces..." | 8.1 to 6.5 pt | 7.66 | 6.65 | 0.803 | 0.842 |

No shift clears any of them: the ink is taller than the room less the two gaps, and for four of the seven taller than
the room itself. The share is computed, not a step of a ladder: it is the largest size that keeps 0.25 pt on both sides.
The smallest size the pass prints is 5.13 pt (2550M p1, the labels under the signature lines); the forms print 307
captions under 5.2 pt of their own (smallest 3.91 pt, 2550Q p2).

On 2550M p1 "DLN:" (with the line above it) moves 0.25 pt and "PSIC:" 0.31 pt, so the two stand 0.06 pt apart.

## Left as is (pictures `R10-left-as-is-*`)

- 2553 p1 item labels 14B to 18B and 14C to 18C, 27B to 29D: 11 pt of text in a 10.8 pt gap between two boxes; no shift
  clears them, they would need a narrower fit.
- 0605 p1 item labels 20A, 20B, 20D: the same.
- 2550M p1 "Date" over "MM DD YYYY": 4.51 pt of ink between two thin lines 4.40 pt apart; thin lines stay under the
  earlier rule (a caption is moved only when it crosses one by more than 0.25 pt).

## Pictures (before | after, 600 dpi unless named otherwise)

- `R10-1600WP-p1-details-of-payment-agency-600dpi.png`
- `R10-1600WP-p1-dln-psic-600dpi.png`
- `R10-1701MS-p1-typical-line-600dpi.png`
- `R10-2000OT-p1-item-13-600dpi.png`
- `R10-2200A-p2-export-exempt-600dpi.png`
- `R10-2200P-p2-lubricating-oils-600dpi.png`
- `R10-2200T-p2-unit-of-measure-600dpi.png`
- `R10-2307-p1-instruction-line-part-I-600dpi.png`
- `R10-2307-p1-part-II-600dpi.png`
- `R10-2550M-p1-drawee-bank-agency-600dpi.png`
- `R10-2550M-p1-instruction-line-600dpi.png`
- `R10-2550M-p1-part-II-heading-600dpi.png`
- `R10-2550M-p1-signature-labels-part-III-600dpi.png`
- `R10-2550M-p1-whole-page-150dpi.png`
- `R10-2550M-p2-total-to-item-23C-600dpi.png`
- `R10-2550M-p2-typical-lines-600dpi.png`
- `R10-2553-p1-instruction-line-600dpi.png`
- `R10-2553-p1-whole-page-150dpi.png`
- `R10-left-as-is-0605-p1-labels-20A-20D-600dpi.png`
- `R10-left-as-is-2550M-p1-date-heading-600dpi.png`
- `R10-left-as-is-2553-p1-labels-14B-14C-600dpi.png`
- `R10-left-as-is-2553-p1-labels-27B-29D-600dpi.png`
