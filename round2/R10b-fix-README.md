# R10 follow-up: captions clear of thin lines and of the boxes beside them

Branch html-removal/print-fidelity-r10, second commit b4d37f06 (on 248927a2). Before = 248927a2, after = b4d37f06. All pictures are 600 dpi, before | after, blank forms.

## What prints differently

| Place | Change | Picture |
| --- | --- | --- |
| 2550M p1 "Date" heading over MM / DD / YYYY | 6.46 -> 5.59 pt, 0.25 pt from the line above and below (ink 4.51 pt in a 4.40 pt cell) | R10b-2550M-p1-date-heading-600dpi.png |
| 2553 p1 "11 Registered Address ... 12 Zip Code" line | 6.46 -> 6.29 pt, 1.06 pt higher (ink 6.02 pt in a 6.36 pt cell); the four captions of the line keep one size | R10b-2553-p1-registered-address-600dpi.png |
| 2553 p1 item numbers 14A-18E (25 numbers, one table) | 6.46 -> 6.05 pt; 14B-18B and 14E-18E moved to the middle of their room | R10b-2553-p1-labels-14-18-600dpi.png |
| 2553 p1 22B, 22C | moved 0.47 / 0.67 pt right, size kept | R10b-2553-p1-labels-22-600dpi.png |
| 2553 p1 27B, 27C, 28A, 28B, 29B, 29C | moved 0.65 to 0.91 pt left, size kept | R10b-2553-p1-labels-27-29-600dpi.png |
| 0605 p1 item numbers 20A-20D (one row) | 7.08 -> 6.89 pt; 20A, 20B, 20D moved off the box on their right | R10b-0605-p1-labels-20A-20D-600dpi.png |
| 2550M p1 29B, 30B, 31C, 32B | moved 0.40 to 0.65 pt, size kept | R10b-2550M-p1-labels-29-32-600dpi.png |
| 2551Q p1 10, 12, 13 | moved 0.60 to 0.71 pt right, off the page border | R10b-2551Q-p1-labels-10-12-13-600dpi.png |
| 1800 p2 "TAX DECLARATION NO. (TD)" | moved 0.42 pt right, off its column line | R10b-1800-p2-tax-declaration-600dpi.png |
| 1801 p2 "OCT/TCT/CCT No. Tax Declaration (TD) No." | cut at the column line between the two headings; "Tax Declaration (TD) No." stands 0.6 pt off the line | R10b-1801-p2-oct-tct-600dpi.png |

Smallest size this commit prints: 5.59 pt ("Date"). No item number goes under 6.05 pt.

## Not changed

| Place | Measure | Picture |
| --- | --- | --- |
| 1600PT p1, 1600VT p1 "Attorney's Roll No." | 0.11 pt from the border on its left; the line continues with "(If applicable)" 0.86 pt after it, so it is not moved towards it | R10b-left-as-is-1600PT-p1-attorneys-roll-600dpi.png |
| 1702MX p4 ")" at the end of the rounding note | its ink reaches 0.02 pt into the border on its right (under a hair, 0.05 pt) | R10b-left-as-is-1702MX-p4-paren-600dpi.png |
| 1604E p1 "Tax Agent Accreditation No./" | not changed by b4d37f06 (0.4 pt wider than its cell, T 0.77 pt in the border); fitted by the third commit, see below | R10b-left-as-is-1604E-p1-tax-agent-600dpi.png |
| 2200A p2-3 "Unit of Measure" | 0.79 pt from its column line (2200T: 0.60 pt): nothing to do | |

## Checks

- Tests (ops::caption_fit_tests, all 44 forms). On 248927a2: no_caption_too_tall_for_its_cell_stands_on_a_line_of_it fails with 2 captions, no_item_label_touches_a_line_beside_it fails with 33 item numbers; the_item_labels_of_one_row_print_at_one_size passes (a guard). On this commit all six tests of the module pass.
- bir-sheet suite (--features convert): 33 targets, 369 passed, 0 failed. fmt clean, clippy clean with and without convert.
- Native check, 44 blank and 80 filled forms, before -> after: corrected checker 114 -> 114 blank, 239 -> 239 filled; old checker 374 -> 374, 242 -> 242; every kind equal (the checker has no kind for an item number on a box edge; the tests above measure it).
- Pages that change: 6 blank (0605 p1, 1800 p2, 1801 p2, 2550M p1, 2551Q p1, 2553 p1), 12 filled (the same pages of their samples). Lines moved: 26 blank, 44 filled; none is nearer to a rule or to other text than before.

## Third commit 7408aa13: a caption wider than its room

Before = b4d37f06, after = 7408aa13.

| Place | Change | Picture |
| --- | --- | --- |
| 1604E p1 "Tax Agent Accreditation No./" and "Attorney's Roll No" under it (one heading) | 7.90 -> 7.83 pt; the first line stands in the middle of its room, 0.25 pt from the border on its left and the column line on its right | R10c-1604E-p1-tax-agent-accreditation-600dpi.png |

- Test: ops::caption_fit_tests::no_caption_runs_into_a_line_beside_it, over all 44 forms (ink more than 0.05 pt into a line beside the caption). On b4d37f06 it fails with 1 (1604E, 0.77 pt); on 7408aa13 all seven tests of the module pass.
- bir-sheet suite (--features convert): 33 targets, 370 passed, 0 failed. fmt clean, clippy clean with and without convert.
- Native check before -> after equal on every kind (corrected 114 / 239, old 374 / 242).
- Pages that change: 1604E p1 only (blank and its filled sample); 2 lines moved, none nearer to a rule or to other text than before.
