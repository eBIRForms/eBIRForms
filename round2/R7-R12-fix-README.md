# R7 + R12: comb slots on the drawn divisions, characters of tick-divided boxes, X marks

Branch `html-removal/print-fidelity-r7` at 62604b00a (three commits on union-next 4d566054b9).
Before = render of 4d566054b9, after = render of 62604b00a; 304 pages (91 blank, 213 filled), all 44 forms.

## What prints now

1. **Comb slots stand on the divisions the form draws** (ef93ce98d). Where a form draws exactly one tick mark at
   every boundary of a comb, each slot is the division between its marks. A comb further than 0.3 pt from its
   marks is regenerated on them; a comb within 0.3 pt, a comb with two marks at one boundary and a comb with no
   marks keep their slots. All 44 sheets were surveyed: 3,973 marked combs; 61 move, all on 2200T page 1; the
   other 3,912 are within 0.21 pt. Only `sheets/2200t-2020.json` (and its digest) changes; in it only slot x,
   slot width and comb pitch of those 61 combs.
2. **A character of a tick-divided box prints in the middle of its division** (8d09af713): 2550M page 1
   "No. of sheets attached" (p1c3), RDO code (p1c130), ZIP code (p1c21); 1600WP page 1 period from / to
   (p1c62 to p1c67). No sheet changes for these: the divisions were already right, the fill centres.
3. **The X of a checked box stands in the middle of the box the form draws for it, 0.75 pt clear of its lines**
   (62604b00a). Where the box is too small for that at the mark's size, the X prints at the largest size that
   keeps the gap: 1801 page 1 (p1c42, p1c47: 6.58 pt; p1c44, p1c49, p1c53: 6.76 pt; blank defaults p1c43, p1c45
   alike) and 2550M page 1 (p1c4 / p1c5: 7.44 pt; p1c25: 8.83 pt). Every other X keeps its size.

## Tests (crates/bir-sheet)

- `comb_marks::tests::every_marked_comb_stands_on_its_divisions`: 44 forms, 3,973 marked combs, each within
  0.3 pt of its drawn divisions.
- `comb_marks::tests::every_comb_character_prints_in_the_middle_of_its_division`: every sample of every form,
  31,734 comb characters, each within 0.3 pt of the middle of its drawn division (2200T contact number and
  e-mail must be among them).
- `fill::divided_box_tests::each_character_of_a_divided_box_prints_in_the_middle_of_its_division`: the nine
  boxes, each character within 0.3 pt of the middle between the marks beside it.
- `ops::x_mark_tests::every_x_mark_stands_in_the_middle_of_its_drawn_box`: 43 forms, 501 marks; the X's real
  outline within 0.1 pt of the box's middle and at least 0.75 pt clear; a mark without a drawn box fails.
- `tests/golden_fill.rs`: 23 stated departures (the smaller X sizes above).
- Suite 33 targets, 372 passed, 0 failed; fmt 0; clippy with and without `convert` 0.

## Every changed page (pixel diff, 136 of 304 pages)

Nothing but text and its clip box differs on any page (rules, fills and captions are equal). Every moved
character is one of the three changes:

| change | blank pages | filled pages | characters (blank / filled) | largest move |
|---|---|---|---|---|
| X marks | 44 | 92 | 108 / 404 | 0.58 pt sideways, 1.23 pt up or down |
| tick-divided boxes | 2 (1600WP p1, 2550M p1) | 7 (1600WP x3, 2550M x4, p1) | 24 / 80 | 7.94 pt (2550M sheets), 4.71 (RDO), 3.15 (ZIP), 2.99 (1600WP) |
| 2200T combs | 1 (p1) | 1 (p1) | 86 / 132 | 1.53 pt (contact number) |

The X-mark pages include all the others, so 44 blank + 92 filled = 136.

Measured on the renders, every lone X inside a drawn box (419 filled, 113 blank): nearest line was -0.69 pt
(over the line), now 0.70 pt; off the middle by more than 0.15 pt was 278 / 78, now 8 / 2. Those 8 / 2 are
unchanged by this branch: seven are letters, not marks (the X of a name in a comb on the 1701A continuation
page; the code "XP999" / "XP998" on 2200P page 2), one is the X of the repeated band header on the 1601EQ
continuation page (0.19 pt off its middle, 1.94 pt clear; continuation pages are not in this pass).

## Native check per kind (before -> after)

| kind | blank old | filled old | blank corrected | filled corrected |
|---|---|---|---|---|
| value off-centre in its comb box | 145 -> 122 | - | 23 -> 0 | - |
| value crosses a line | 2 -> 0 | 6 -> 0 | 2 -> 0 | 6 -> 0 |
| caption crosses a line | - | 3 -> 0 | - | 3 -> 0 |
| every other kind | equal | equal | equal | equal |
| total | 395 -> 370 | 294 -> 285 | 135 -> 110 | 291 -> 282 |

No new finding of any kind. (The corrected checker is buwiz-com's a40c90ed copy.)

## The 61 combs that move (all 2200T page 1; no comb moves on any other form)

| cell | field | slots | largest move (pt) | slot moves (pt) | slot width change (pt) | pitch |
|---|---|---|---|---|---|---|
| p1c1021 | phoneNumber | 12 | 1.53 | -1.53..-0.93 | -0.53..+0.11 | 14.40 -> 14.52 |
| p1c993 | checkDate | 2 | 1.10 | -1.10..-0.95 | -0.19..-0.11 | 14.40 -> 14.28 |
| p1c983 | cashDate | 2 | 1.10 | -1.10..-0.95 | -0.19..-0.11 | 14.40 -> 14.28 |
| p1c1013 | othersDate | 2 | 1.10 | -1.10..-0.95 | -0.19..-0.11 | 14.40 -> 14.28 |
| p1c1003 | taxDate | 2 | 1.10 | -1.10..-0.95 | -0.19..-0.11 | 14.40 -> 14.28 |
| p1c992 | checkDate | 2 | 1.00 | -1.00..-0.84 | -0.21..-0.11 | 14.40 -> 14.28 |
| p1c982 | cashDate | 2 | 1.00 | -1.00..-0.84 | -0.21..-0.11 | 14.40 -> 14.28 |
| p1c1012 | othersDate | 2 | 1.00 | -1.00..-0.84 | -0.21..-0.11 | 14.40 -> 14.28 |
| p1c1002 | taxDate | 2 | 1.00 | -1.00..-0.84 | -0.21..-0.11 | 14.40 -> 14.28 |
| p1c991 | checkNum | 6 | 0.83 | -0.83..-0.66 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c981 | cashNum | 6 | 0.83 | -0.83..-0.66 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c1022 | txtEmail | 28 | 0.83 | -0.83..+0.81 | -0.61..+0.13 | 14.40 -> 14.52 |
| p1c1011 | othersNum | 6 | 0.83 | -0.83..-0.66 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c1001 | taxNum | 6 | 0.83 | -0.83..-0.66 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c994 | checkDate | 4 | 0.79 | -0.79..-0.74 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c984 | cashDate | 4 | 0.79 | -0.79..-0.74 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c1014 | othersDate | 4 | 0.79 | -0.79..-0.74 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c1004 | taxDate | 4 | 0.79 | -0.79..-0.74 | -0.11..+0.11 | 14.40 -> 14.40 |
| p1c990 | checkBank | 5 | 0.63 | -0.63..-0.53 | -0.21..+0.11 | 14.40 -> 14.46 |
| p1c980 | cashBank | 5 | 0.63 | -0.63..-0.53 | -0.21..+0.11 | 14.40 -> 14.46 |
| p1c1010 | othersBank | 5 | 0.63 | -0.63..-0.53 | -0.21..+0.11 | 14.40 -> 14.46 |
| p1c995 | checkAmt | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c985 | cashAmt | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c978 | txtBalance | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c976 | txtPay_Tot | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c974 | 200Tv2020:txtPay_Penalties | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c972 | 00Tv2020:txtPay_TaxPayment | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c970 | rm2200Tv2020:txtAmtPayable | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c968 | txtPen_Tot | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c966 | 00Tv2020:txtPen_Compromise | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c964 | 2200Tv2020:txtPen_Interest | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c962 | 200Tv2020:txtPen_Surcharge | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c960 | txtStillDue | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c958 | rm2200Tv2020:txtPrevReturn | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c956 | txtNetTaxDue | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c954 | txtLess_Tot | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c952 | m2200Tv2020:txtLess_Excise | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c950 | 2200Tv2020:txtLess_Balance | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c900 | txtExciseDue | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c1015 | othersAmt | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c1005 | taxAmt | 11 | 0.58 | -0.58..-0.08 | -0.21..+0.13 | 14.40 -> 14.46 |
| p1c996 | checkAmt | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c986 | cashAmt | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c979 | txtBalance | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c977 | txtPay_Tot | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c975 | 200Tv2020:txtPay_Penalties | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c973 | 00Tv2020:txtPay_TaxPayment | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c971 | rm2200Tv2020:txtAmtPayable | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c969 | txtPen_Tot | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c967 | 00Tv2020:txtPen_Compromise | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c965 | 2200Tv2020:txtPen_Interest | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c963 | 200Tv2020:txtPen_Surcharge | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c961 | txtStillDue | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c959 | rm2200Tv2020:txtPrevReturn | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c957 | txtNetTaxDue | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c955 | txtLess_Tot | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c953 | m2200Tv2020:txtLess_Excise | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c951 | 2200Tv2020:txtLess_Balance | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c901 | txtExciseDue | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c1016 | othersAmt | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |
| p1c1006 | taxAmt | 2 | 0.32 | -0.04..+0.32 | -0.61..-0.11 | 14.40 -> 14.28 |

## Pictures (600 dpi, before | after)

- `R7-2200T-contact-number.png`, `R7-2200T-email.png`: the two largest comb moves with values in the sample.
  The third largest (the payment dates, 1.10 pt) has no value in any sample; the test above covers its slots.
- `R12-2550M-sheets.png`, `R12-2550M-rdo.png`, `R12-2550M-zip.png`, `R12-1600WP-period-from.png`,
  `R12-1600WP-period-to.png`: the five boxes.
- `R7-X-1801-left.png`, `R7-X-1801-right.png`, `R7-X-2550M-amended.png`, `R7-X-2550M-amended-no.png`,
  `R7-X-2550M-special-rate.png`: the X marks.
