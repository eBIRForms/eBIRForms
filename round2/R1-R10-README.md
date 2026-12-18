# Print consistency round 2: R1 and R10 proof pictures

All pictures are 600 dpi close-ups of the app's own print output (sample data only). "Before" is html-removal/union-next 9e893557; "After" is the item's commit.

## R1: amounts in one table print on the same side of their boxes

Native check, all 44 forms (91 blank pages, 214 filled pages), before -> after:

| Check | Blank | Filled |
| --- | --- | --- |
| amounts align differently in one row | 162 -> 0 | 29 -> 0 |
| amounts align differently in one column | 91 -> 0 | 8 -> 0 |
| every other check | unchanged | unchanged |

A pixel comparison of every page found changes on 40 pages (10 blank, 30 filled), all in the tables below.

| Form | Picture |
| --- | --- |
| 1604C-2025 page 1 | [R1-1604C-p1-adjustment](R1-1604C-p1-adjustment-600dpi.png) |
| 1801-09152025 page 2 | [R1-1801-p2-schedule1](R1-1801-p2-schedule1-600dpi.png) |
| 1801-09152025 page 2 | [R1-1801-p2-schedule5](R1-1801-p2-schedule5-600dpi.png) |
| 1801-09162025 page 3 | [R1-1801-p3-continuation-schedule1](R1-1801-p3-continuation-schedule1-600dpi.png) |
| 1801-09162025 page 5 | [R1-1801-p5-continuation-schedule2](R1-1801-p5-continuation-schedule2-600dpi.png) |
| 2200A-03142025 page 2 | [R1-2200A-p2](R1-2200A-p2-600dpi.png) |
| 2200AN-06302025 page 2 | [R1-2200AN-p2](R1-2200AN-p2-600dpi.png) |
| 2200C-06302025 page 2 | [R1-2200C-p2](R1-2200C-p2-600dpi.png) |
| 2200M-03132025 page 2 | [R1-2200M-p2](R1-2200M-p2-600dpi.png) |
| 2200M-03132025 page 3 | [R1-2200M-p3-additional-sheet](R1-2200M-p3-additional-sheet-600dpi.png) |
| 2200P-03132025 page 2 | [R1-2200P-p2](R1-2200P-p2-600dpi.png) |
| 2200S-06292025 page 2 | [R1-2200S-p2](R1-2200S-p2-600dpi.png) |
| 2200T-03142025 page 2 | [R1-2200T-p2](R1-2200T-p2-600dpi.png) |
| 2550M-092022 page 2 | [R1-2550M-p2](R1-2550M-p2-600dpi.png) |
| 2550Q-122025Q1 page 2 | [R1-2550Q-p2](R1-2550Q-p2-600dpi.png) |

## R10: form text that runs into a thick rule

The native check now also tests rules 1.3 to 4.5 pt thick. Hits are on four forms, page 1 each.

| Form | Hits | Picture | Note |
| --- | --- | --- | --- |
| 1600WP page 1 | 2 | [1600wp-p1-1](R10-1600wp-p1-1-600dpi.png) | "Agency": g and y touch the rule below |
| 2307 page 1 | 2 | [2307-p1-1](R10-2307-p1-1-600dpi.png), [2307-p1-2](R10-2307-p1-2-600dpi.png) | "Payee" and "Payor": y touches the rule below |
| 2550M page 1 | 13 (10 before ba07a898) | [2550m-p1-1](R10-2550m-p1-1-600dpi.png), [2550m-p1-2](R10-2550m-p1-2-600dpi.png) | Instruction line and "Tax Agent Acc. No." touch the rule below; the "Details of Payment" heading now runs into the rule above (before | after in the second picture) |
| 2553 page 1 | 6 | [2553-p1-1](R10-2553-p1-1-600dpi.png) | Instruction line: p touches the rule below |
