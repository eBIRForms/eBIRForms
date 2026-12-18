# R3: the typed values of one table row print at one size

Commit `35f6b838` on html-removal/print-fidelity-r2 (on union-next 96a09f8a). Each picture: Before above, After below, 600 dpi, same region.

| Picture | What it shows |
| --- | --- |
| R3-1701MS-p1-tax-code-row-600dpi.png | 1701MS page 1 item 18: the tax codes and the second description print at the size of the shortened description (7.5 pt on paper; before 7.9 beside 7.5). |
| R3-1706-p2-schedule1-rows-600dpi.png | 1706 page 2 Schedule 1: kind, area and the three amounts print at the size of the shortened classification. |
| R3-2200M-p2-schedule1-row-600dpi.png | 2200M page 2 Schedule 1, first "Other Metallic Minerals" row: place and amounts at the size of the shortened description (before 8.3 beside 7.5). |
| R3-2200M-p2-schedule1-imported-row-600dpi.png | 2200M page 2, the imported half of the same row. |
| R3-2200P-p2-schedule1-place-row-600dpi.png | 2200P page 2 Schedule 1, XP060: the place name prints at the size of the row's amounts (6.1 pt) and shows more of the name ("BATANGA..." where it printed "BATAN..." at 7.5 pt). |
| R3-2200P-p2-schedule1-pasig-row-600dpi.png | 2200P page 2 Schedule 1, XP140: the amounts print at the size of the shortened place name. |
| R3-2200P-p2-others-code-and-rows-600dpi.png | 2200P page 2 "Others": the typed code prints at the size and on the baseline of the form's "XP" (before 6.7 pt, raised); the row's values print at one size (before 9.3 beside 7.5). |
| R3-2200S-p2-others-row-600dpi.png | 2200S page 2 "Others" first row: code, unit and amounts at the size of the description that shrank to fit. |
| R3-owner-question-1600PT-p2-tin-column-600dpi.png | Not changed, for the owner: the 12-digit TIN in the 34.6 pt TIN column of 1600PT page 2. |
| R3-owner-question-1600VT-p2-tin-column-600dpi.png | The same column on 1600VT page 2. |

Native check, all 44 forms, before -> after: blank 397 -> 397 (every kind unchanged), filled 314 -> 308 ("values differ in one row" 29 -> 23, every other kind unchanged). Pixel diff of all pages: only 1701MS page 1 (2 samples), 1706 page 2, 2200M page 2 (2), 2200P page 2 (2), 2200S page 2 (2) change; no blank page changes.

## Owner question: the 12-digit TIN on 1600PT and 1600VT page 2

The TIN column is 34.6 pt wide. Twelve digits need 47 pt at the row's 7.06 pt (1600PT) and 53 pt at 7.9 pt (1600VT), so the TIN prints at 4.96 pt and 4.92 pt, the largest size at which all twelve digits fit. Two lines of six digits do not help: the row is 13.5 pt high, which allows two lines of at most 5.4 pt.

1. Leave it (recommended): every digit prints, in the form's own column.
2. Move the column line: a TIN column of 48 pt (1600PT) or 54 pt (1600VT), taken from the 156 pt name column, prints the TIN at the row's size. That changes the ruling of the BIR's own page.
