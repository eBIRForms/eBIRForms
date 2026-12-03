# Oracle capture queue for 1.0.0

What must be captured on real Windows mshta — through the committed
capture driver of PR #864 with its network probe — so that every form the
app ships has the oracle coverage 1.0.0 needs. Methodology:
`tools/official-xml/ORACLE.md`; existing evidence:
`crates/bir-core/tests/mshta-oracle/` (77 real captures, provenance in its
PROVENANCE.md). No official page was opened for this document; everything
here derives from the offline package files read as text and the existing
fixture corpus.

## The scenario classes

The oracle corpus demonstrates exactly these scenario classes; the matrix
uses them and nothing else:

- **base** — one ordinary filing of the form with ordinary invented values.
- **repeat-period** — the same form filed for a different period (or year,
  for annual forms): catches period- and date-dependent computation.
- **joint** — spouse-inclusive filing; applicable only to the individual
  income-tax forms with spouse sections (1700, 1701, 1701A, 1701MS, 1701Q).
- **more-rows** — repeating entry tables driven beyond the first row;
  applicable to the alphalist/row-table forms (0619E/F, 1601FQ, the 1604
  series, 1701A, 1702RT, 2200S, 2551Q).
- **fiscal-year** — non-calendar fiscal year filing; applicable to the
  forms whose markup carries fiscal-year controls (0605, the 1702 family,
  2553).
- **schedules-specify** — the attachment schedules / specify-rows exercised
  beyond the base path; applicable to the schedule-bearing forms.

Cell contents: `golden` = a real-mshta capture exists in the store (path
given without directory); `input only` = a driven fixture exists but its
capture is UNPROVEN (the two 1702RT fixtures, official-page crash);
`input drafted` = no fixture existed — a driver-consumable input was
authored for this queue under `inputs/`; `n/a` = the scenario does not
apply to the form. **1.0.0-first** marks the forms a filer most uses
(1701Q, 1701, 1701A, 2551Q, 2550Q, 1702Q, 1702-RT, 0619-E, 1601-EQ,
1601-C).

## The matrix

| form | 1.0.0 | base | repeat-period | joint | more-rows | fiscal-year | schedules-specify |
|---|---|---|---|---|---|---|---|
| **0605** |  | **golden** `0605-12312025090203.mshta.xml` | input drafted `inputs/0605-repeat-period.steps.json` | n/a | n/a | input drafted `inputs/0605-fiscal-year.steps.json` — SHALLOW draft | n/a |
| **0619E** | first | **golden** `0619E-062025.mshta.xml` | input drafted `inputs/0619E-repeat-period.steps.json` | n/a | input drafted `inputs/0619E-more-rows.steps.json` — SHALLOW draft | n/a | n/a |
| **0619F** |  | **golden** `0619F-062025WF.mshta.xml` | input drafted `inputs/0619F-repeat-period.steps.json` | n/a | input drafted `inputs/0619F-more-rows.steps.json` — SHALLOW draft | n/a | n/a |
| **1600PT** |  | **golden** `1600PT-062025.mshta.xml` | **golden** `1600PT-072025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/1600PT-schedules-specify.steps.json` — SHALLOW draft |
| **1600VT** |  | **golden** `1600VT-062025.mshta.xml` | **golden** `1600VT-072025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/1600VT-schedules-specify.steps.json` — SHALLOW draft |
| **1600WP** |  | **golden** `1600WP-06152025.mshta.xml` | **golden** `1600WP-07012025.mshta.xml` | n/a | n/a | n/a | n/a |
| **1601C** | first | **golden** `1601C-062025.mshta.xml` | input drafted `inputs/1601C-repeat-period.steps.json` | n/a | n/a | n/a | n/a |
| **1601EQ** | first | **golden** `1601EQ-2025Q1.mshta.xml` | input drafted `inputs/1601EQ-repeat-period.steps.json` | n/a | n/a | n/a | n/a |
| **1601FQ** |  | **golden** `1601FQ-2025Q2.mshta.xml` | input drafted `inputs/1601FQ-repeat-period.steps.json` | n/a | input drafted `inputs/1601FQ-more-rows.steps.json` — SHALLOW draft | n/a | input drafted `inputs/1601FQ-schedules-specify.steps.json` — SHALLOW draft |
| **1602Q** |  | **golden** `1602Q-2025Q3.mshta.xml` | input drafted `inputs/1602Q-repeat-period.steps.json` | n/a | n/a | n/a | input drafted `inputs/1602Q-schedules-specify.steps.json` — SHALLOW draft |
| **1603Q** |  | **golden** `1603Q-2025Q3.mshta.xml` | input drafted `inputs/1603Q-repeat-period.steps.json` | n/a | n/a | n/a | n/a |
| **1604C** |  | **golden** `1604C-2025.mshta.xml` | input drafted `inputs/1604C-repeat-period.steps.json` | n/a | input drafted `inputs/1604C-more-rows.steps.json` — SHALLOW draft | n/a | n/a |
| **1604E** |  | **golden** `1604E-2025.mshta.xml` | input drafted `inputs/1604E-repeat-period.steps.json` | n/a | input drafted `inputs/1604E-more-rows.steps.json` — SHALLOW draft | n/a | input drafted `inputs/1604E-schedules-specify.steps.json` — SHALLOW draft |
| **1604F** |  | **golden** `1604F-2025.mshta.xml` | input drafted `inputs/1604F-repeat-period.steps.json` | n/a | input drafted `inputs/1604F-more-rows.steps.json` — SHALLOW draft | n/a | input drafted `inputs/1604F-schedules-specify.steps.json` — SHALLOW draft |
| **1606** |  | **golden** `1606-06152025_T123456.mshta.xml` | input drafted `inputs/1606-repeat-period.steps.json` | n/a | n/a | n/a | n/a |
| **1700** |  | **golden** `1700-2025.mshta.xml` | input drafted `inputs/1700-repeat-period.steps.json` | **golden** `1700-2025-joint.mshta.xml` | n/a | n/a | **golden** `1700-2025-others.mshta.xml` |
| **1701** | first | **golden** `1701-122025.mshta.xml` | input drafted `inputs/1701-repeat-period.steps.json` | **golden** `1701-122025-joint.mshta.xml` | n/a | n/a | input drafted `inputs/1701-schedules-specify.steps.json` — SHALLOW draft |
| **1701A** | first | **golden** `1701A-122025.mshta.xml` | input drafted `inputs/1701A-repeat-period.steps.json` | **golden** `1701A-122025-joint.mshta.xml` | **golden** `1701A-122025-more.mshta.xml` | n/a | n/a |
| **1701MS** |  | **golden** `1701MS-122025.mshta.xml` | **golden** `1701MS-122025-special.mshta.xml` | input drafted `inputs/1701MS-joint.steps.json` | n/a | n/a | input drafted `inputs/1701MS-schedules-specify.steps.json` |
| **1701Q** | first | **golden** `1701Q-2025Q2.mshta.xml` | input drafted `inputs/1701Q-repeat-period.steps.json` | input drafted `inputs/1701Q-joint.steps.json` | n/a | n/a | input drafted `inputs/1701Q-schedules-specify.steps.json` — SHALLOW draft |
| **1702EX** |  | **golden** `1702EX-122025.mshta.xml` | input drafted `inputs/1702EX-repeat-period.steps.json` | n/a | n/a | input drafted `inputs/1702EX-fiscal-year.steps.json` — SHALLOW draft | **golden** `1702EX-122025-popups.mshta.xml` |
| **1702MX** |  | **golden** `1702MX-1225.mshta.xml` | input drafted `inputs/1702MX-repeat-period.steps.json` | n/a | n/a | **golden** `1702MX-0625-fiscal.mshta.xml` | **golden** `1702MX-1225-sched6.mshta.xml` |
| **1702Q** | first | **golden** `1702Q-2025Q2.mshta.xml` | input drafted `inputs/1702Q-repeat-period.steps.json` | n/a | n/a | input drafted `inputs/1702Q-fiscal-year.steps.json` — SHALLOW draft | input drafted `inputs/1702Q-schedules-specify.steps.json` — SHALLOW draft |
| **1702RT** | first | input only `1702RT-122025.steps.json` (UNPROVEN) | **golden** `1702RT-122025-small-loss.mshta.xml` | n/a | input only `1702RT-122025-more.steps.json` (UNPROVEN) | input drafted `inputs/1702RT-fiscal-year.steps.json` — SHALLOW draft | input drafted `inputs/1702RT-schedules-specify.steps.json` — SHALLOW draft |
| **1706** |  | **golden** `1706-03152025_T123456.mshta.xml` | input drafted `inputs/1706-repeat-period.steps.json` | n/a | n/a | n/a | input drafted `inputs/1706-schedules-specify.steps.json` — SHALLOW draft |
| **1707** |  | **golden** `1707-06302025.mshta.xml` | **golden** `1707-07152025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/1707-schedules-specify.steps.json` |
| **1707A** |  | **golden** `1707A-12312023.mshta.xml` | **golden** `1707A-12312024.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/1707A-schedules-specify.steps.json` — SHALLOW draft |
| **1800** |  | **golden** `1800-03102025.mshta.xml` | **golden** `1800-03112025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/1800-schedules-specify.steps.json` — SHALLOW draft |
| **1801** |  | **golden** `1801-06052025.mshta.xml` | **golden** `1801-09152025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/1801-schedules-specify.steps.json` — SHALLOW draft |
| **2000** |  | **golden** `2000-062025.mshta.xml` | input drafted `inputs/2000-repeat-period.steps.json` | n/a | n/a | n/a | input drafted `inputs/2000-schedules-specify.steps.json` — SHALLOW draft |
| **2000OT** |  | **golden** `2000OT-06152025.mshta.xml` | **golden** `2000OT-06162025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/2000OT-schedules-specify.steps.json` — SHALLOW draft |
| **2200A** |  | **golden** `2200A-03142025.mshta.xml` | input drafted `inputs/2200A-repeat-period.steps.json` | n/a | n/a | n/a | n/a |
| **2200AN** |  | **golden** `2200AN-06302025.mshta.xml` | input drafted `inputs/2200AN-repeat-period.steps.json` | n/a | n/a | n/a | input drafted `inputs/2200AN-schedules-specify.steps.json` — SHALLOW draft |
| **2200C** |  | **golden** `2200C-06302025.mshta.xml` | input drafted `inputs/2200C-repeat-period.steps.json` | n/a | n/a | n/a | input drafted `inputs/2200C-schedules-specify.steps.json` — SHALLOW draft |
| **2200M** |  | **golden** `2200M-03132025.mshta.xml` | **golden** `2200M-03142025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/2200M-schedules-specify.steps.json` — SHALLOW draft |
| **2200P** |  | **golden** `2200P-03132025.mshta.xml` | **golden** `2200P-03142025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/2200P-schedules-specify.steps.json` — SHALLOW draft |
| **2200S** |  | **golden** `2200S-06292025.mshta.xml` | **golden** `2200S-06302025.mshta.xml` | n/a | input drafted `inputs/2200S-more-rows.steps.json` — SHALLOW draft | n/a | input drafted `inputs/2200S-schedules-specify.steps.json` — SHALLOW draft |
| **2200T** |  | **golden** `2200T-03142025.mshta.xml` | input drafted `inputs/2200T-repeat-period.steps.json` | n/a | n/a | n/a | n/a |
| **2550M** |  | **golden** `2550M-062022.mshta.xml` | **golden** `2550M-072022.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/2550M-schedules-specify.steps.json` — SHALLOW draft |
| **2550Q** | first | **golden** `2550Q-122025Q1.mshta.xml` | input drafted `inputs/2550Q-repeat-period.steps.json` | n/a | n/a | n/a | **golden** `2550Q-122025Q1-schedules.mshta.xml` |
| **2551Q** | first | **golden** `2551Q-122025Q1.mshta.xml` | input drafted `inputs/2551Q-repeat-period.steps.json` | n/a | input drafted `inputs/2551Q-more-rows.steps.json` — SHALLOW draft | n/a | input drafted `inputs/2551Q-schedules-specify.steps.json` — SHALLOW draft |
| **2552** |  | **golden** `2552-03122025.mshta.xml` | **golden** `2552-03142025.mshta.xml` | n/a | n/a | n/a | input drafted `inputs/2552-schedules-specify.steps.json` — SHALLOW draft |
| **2553** |  | **golden** `2553-122025Q1.mshta.xml` | input drafted `inputs/2553-repeat-period.steps.json` | n/a | n/a | input drafted `inputs/2553-fiscal-year.steps.json` — SHALLOW draft | n/a |

## Counts

- golden: **66**
- input-drafted: **32**
- input-only-unproven: **2**
- input-shallow: **37**
- n/a: **121**

## The input files, and exactly what they are

Every missing cell has a driver-consumable input in `inputs/`: steps JSON
in the exact vocabulary the committed driver consumes (`set`+`value`,
`click`, `wait`, `call` — the same ops the existing corpus uses). All data
is invented: TIN-like digit strings such as 222333444 / 123456788, names
like SAMPLE SCHEDULE ENTRY; no real TIN, name or address appears anywhere.
The files are derived, and this is stated plainly because it matters:

- `repeat-period` inputs are clones of the form's base fixture with the
  period-carrying values shifted one month (monthly), one quarter
  (quarterly radio clicks) or one year (annual forms).
- `joint` inputs adapt the spouse steps of the existing 1701 joint fixture
  re-prefixed to the target form; ids the target form's markup does not
  carry are dropped (the drop count is in the generation notes below).
- `more-rows` inputs add invented values in the next row of the form's
  largest repeating row group.
- `fiscal-year` inputs flip the calendar/fiscal controls and adjust the
  fiscal year-end fields.
- `schedules-specify` inputs add invented values in schedule rows the base
  fixture leaves empty (static markup rows, or the dynamic `+ i +` row
  templates of the form's own script, instantiated for rows 1-2).
  ATC-code fields are never filled with invented codes — a wrong ATC is
  worse than none — so rows whose only empty fields are ATC selectors
  stay empty.

Every input passed the driver's own parse validation exactly as
run-capture.ps1 performs it (PowerShell `ConvertFrom-Json` of the steps
file, before anything launches) plus a structural check of the op
vocabulary: 71 files, 0 parse failures, 0 malformed ops. NO input was
run through mshta — the official-page stop is in force until #864
merges. What this means honestly: the inputs are structural drafts whose
semantic soundness only the capture itself proves — which is the oracle
methodology's own standard: a capture that reaches the official page's
validation-success state is evidence; one that does not is a finding
about the input (or about the form), to be fixed and re-queued. Cells
marked SHALLOW drafted few or no extra steps beyond the base clone
(their forms generate most schedule rows dynamically in ways static
derivation cannot reach); they are queued last and are the first
candidates for hand-authored refinement after the licensed runs begin.

## The capture order

One command per capture, through the committed driver. `<PKG>` is the
offline official package folder; the driver refuses to run unless its
network probe passes in the same session. Priority order: all 1.0.0-first
forms first (base gaps cannot exist — every form already has a base
golden — so the order is by missing-cell count within the priority
forms), then the rest; SHALLOW drafts last. Existing inputs-only cells
(the two UNPROVEN 1702RT fixtures) lead the queue since their fixtures
already exist.

```
# 1. 1702RT base
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702RT.hta" -StepsJson "1702RT-122025.steps.json" -OutputDir "captures\1702RT-base"
# 2. 1702RT more-rows
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702RT.hta" -StepsJson "1702RT-122025-more.steps.json" -OutputDir "captures\1702RT-more-rows"
# 3. 0619E repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form0619E.hta" -StepsJson "inputs\0619E-repeat-period.steps.json" -OutputDir "captures\0619E-repeat-period"
# 4. 1601C repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1601C.hta" -StepsJson "inputs\1601C-repeat-period.steps.json" -OutputDir "captures\1601C-repeat-period"
# 5. 1601EQ repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1601EQ.hta" -StepsJson "inputs\1601EQ-repeat-period.steps.json" -OutputDir "captures\1601EQ-repeat-period"
# 6. 1701 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701.hta" -StepsJson "inputs\1701-repeat-period.steps.json" -OutputDir "captures\1701-repeat-period"
# 7. 1701A repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701A.hta" -StepsJson "inputs\1701A-repeat-period.steps.json" -OutputDir "captures\1701A-repeat-period"
# 8. 1701Q joint
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701Q.hta" -StepsJson "inputs\1701Q-joint.steps.json" -OutputDir "captures\1701Q-joint"
# 9. 1701Q repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701Q.hta" -StepsJson "inputs\1701Q-repeat-period.steps.json" -OutputDir "captures\1701Q-repeat-period"
# 10. 1702Q repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702Q.hta" -StepsJson "inputs\1702Q-repeat-period.steps.json" -OutputDir "captures\1702Q-repeat-period"
# 11. 2550Q repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2550Q.hta" -StepsJson "inputs\2550Q-repeat-period.steps.json" -OutputDir "captures\2550Q-repeat-period"
# 12. 2551Q repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2551Q.hta" -StepsJson "inputs\2551Q-repeat-period.steps.json" -OutputDir "captures\2551Q-repeat-period"
# 13. 0605 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form0605.hta" -StepsJson "inputs\0605-repeat-period.steps.json" -OutputDir "captures\0605-repeat-period"
# 14. 0619F repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form0619F.hta" -StepsJson "inputs\0619F-repeat-period.steps.json" -OutputDir "captures\0619F-repeat-period"
# 15. 1601FQ repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1601FQ.hta" -StepsJson "inputs\1601FQ-repeat-period.steps.json" -OutputDir "captures\1601FQ-repeat-period"
# 16. 1602Q repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1602Q.hta" -StepsJson "inputs\1602Q-repeat-period.steps.json" -OutputDir "captures\1602Q-repeat-period"
# 17. 1603Q repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1603Q.hta" -StepsJson "inputs\1603Q-repeat-period.steps.json" -OutputDir "captures\1603Q-repeat-period"
# 18. 1604C repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604C.hta" -StepsJson "inputs\1604C-repeat-period.steps.json" -OutputDir "captures\1604C-repeat-period"
# 19. 1604E repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604E.hta" -StepsJson "inputs\1604E-repeat-period.steps.json" -OutputDir "captures\1604E-repeat-period"
# 20. 1604F repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604F.hta" -StepsJson "inputs\1604F-repeat-period.steps.json" -OutputDir "captures\1604F-repeat-period"
# 21. 1606 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1606.hta" -StepsJson "inputs\1606-repeat-period.steps.json" -OutputDir "captures\1606-repeat-period"
# 22. 1700 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1700.hta" -StepsJson "inputs\1700-repeat-period.steps.json" -OutputDir "captures\1700-repeat-period"
# 23. 1701MS joint
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701MS.hta" -StepsJson "inputs\1701MS-joint.steps.json" -OutputDir "captures\1701MS-joint"
# 24. 1701MS schedules-specify
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701MS.hta" -StepsJson "inputs\1701MS-schedules-specify.steps.json" -OutputDir "captures\1701MS-schedules-specify"
# 25. 1702EX repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702EX.hta" -StepsJson "inputs\1702EX-repeat-period.steps.json" -OutputDir "captures\1702EX-repeat-period"
# 26. 1702MX repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702MX.hta" -StepsJson "inputs\1702MX-repeat-period.steps.json" -OutputDir "captures\1702MX-repeat-period"
# 27. 1706 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1706.hta" -StepsJson "inputs\1706-repeat-period.steps.json" -OutputDir "captures\1706-repeat-period"
# 28. 1707 schedules-specify
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1707.hta" -StepsJson "inputs\1707-schedules-specify.steps.json" -OutputDir "captures\1707-schedules-specify"
# 29. 2000 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2000.hta" -StepsJson "inputs\2000-repeat-period.steps.json" -OutputDir "captures\2000-repeat-period"
# 30. 2200A repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200A.hta" -StepsJson "inputs\2200A-repeat-period.steps.json" -OutputDir "captures\2200A-repeat-period"
# 31. 2200AN repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200AN.hta" -StepsJson "inputs\2200AN-repeat-period.steps.json" -OutputDir "captures\2200AN-repeat-period"
# 32. 2200C repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200C.hta" -StepsJson "inputs\2200C-repeat-period.steps.json" -OutputDir "captures\2200C-repeat-period"
# 33. 2200T repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200T.hta" -StepsJson "inputs\2200T-repeat-period.steps.json" -OutputDir "captures\2200T-repeat-period"
# 34. 2553 repeat-period
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2553.hta" -StepsJson "inputs\2553-repeat-period.steps.json" -OutputDir "captures\2553-repeat-period"
# 35. 0605 fiscal-year (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form0605.hta" -StepsJson "inputs\0605-fiscal-year.steps.json" -OutputDir "captures\0605-fiscal-year"
# 36. 0619E more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form0619E.hta" -StepsJson "inputs\0619E-more-rows.steps.json" -OutputDir "captures\0619E-more-rows"
# 37. 0619F more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form0619F.hta" -StepsJson "inputs\0619F-more-rows.steps.json" -OutputDir "captures\0619F-more-rows"
# 38. 1600PT schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1600PT.hta" -StepsJson "inputs\1600PT-schedules-specify.steps.json" -OutputDir "captures\1600PT-schedules-specify"
# 39. 1600VT schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1600VT.hta" -StepsJson "inputs\1600VT-schedules-specify.steps.json" -OutputDir "captures\1600VT-schedules-specify"
# 40. 1601FQ more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1601FQ.hta" -StepsJson "inputs\1601FQ-more-rows.steps.json" -OutputDir "captures\1601FQ-more-rows"
# 41. 1601FQ schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1601FQ.hta" -StepsJson "inputs\1601FQ-schedules-specify.steps.json" -OutputDir "captures\1601FQ-schedules-specify"
# 42. 1602Q schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1602Q.hta" -StepsJson "inputs\1602Q-schedules-specify.steps.json" -OutputDir "captures\1602Q-schedules-specify"
# 43. 1604C more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604C.hta" -StepsJson "inputs\1604C-more-rows.steps.json" -OutputDir "captures\1604C-more-rows"
# 44. 1604E more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604E.hta" -StepsJson "inputs\1604E-more-rows.steps.json" -OutputDir "captures\1604E-more-rows"
# 45. 1604E schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604E.hta" -StepsJson "inputs\1604E-schedules-specify.steps.json" -OutputDir "captures\1604E-schedules-specify"
# 46. 1604F more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604F.hta" -StepsJson "inputs\1604F-more-rows.steps.json" -OutputDir "captures\1604F-more-rows"
# 47. 1604F schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1604F.hta" -StepsJson "inputs\1604F-schedules-specify.steps.json" -OutputDir "captures\1604F-schedules-specify"
# 48. 1701 schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701.hta" -StepsJson "inputs\1701-schedules-specify.steps.json" -OutputDir "captures\1701-schedules-specify"
# 49. 1701Q schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1701Q.hta" -StepsJson "inputs\1701Q-schedules-specify.steps.json" -OutputDir "captures\1701Q-schedules-specify"
# 50. 1702EX fiscal-year (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702EX.hta" -StepsJson "inputs\1702EX-fiscal-year.steps.json" -OutputDir "captures\1702EX-fiscal-year"
# 51. 1702Q fiscal-year (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702Q.hta" -StepsJson "inputs\1702Q-fiscal-year.steps.json" -OutputDir "captures\1702Q-fiscal-year"
# 52. 1702Q schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702Q.hta" -StepsJson "inputs\1702Q-schedules-specify.steps.json" -OutputDir "captures\1702Q-schedules-specify"
# 53. 1702RT fiscal-year (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702RT.hta" -StepsJson "inputs\1702RT-fiscal-year.steps.json" -OutputDir "captures\1702RT-fiscal-year"
# 54. 1702RT schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1702RT.hta" -StepsJson "inputs\1702RT-schedules-specify.steps.json" -OutputDir "captures\1702RT-schedules-specify"
# 55. 1706 schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1706.hta" -StepsJson "inputs\1706-schedules-specify.steps.json" -OutputDir "captures\1706-schedules-specify"
# 56. 1707A schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1707A.hta" -StepsJson "inputs\1707A-schedules-specify.steps.json" -OutputDir "captures\1707A-schedules-specify"
# 57. 1800 schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1800.hta" -StepsJson "inputs\1800-schedules-specify.steps.json" -OutputDir "captures\1800-schedules-specify"
# 58. 1801 schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form1801.hta" -StepsJson "inputs\1801-schedules-specify.steps.json" -OutputDir "captures\1801-schedules-specify"
# 59. 2000 schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2000.hta" -StepsJson "inputs\2000-schedules-specify.steps.json" -OutputDir "captures\2000-schedules-specify"
# 60. 2000OT schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2000OT.hta" -StepsJson "inputs\2000OT-schedules-specify.steps.json" -OutputDir "captures\2000OT-schedules-specify"
# 61. 2200AN schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200AN.hta" -StepsJson "inputs\2200AN-schedules-specify.steps.json" -OutputDir "captures\2200AN-schedules-specify"
# 62. 2200C schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200C.hta" -StepsJson "inputs\2200C-schedules-specify.steps.json" -OutputDir "captures\2200C-schedules-specify"
# 63. 2200M schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200M.hta" -StepsJson "inputs\2200M-schedules-specify.steps.json" -OutputDir "captures\2200M-schedules-specify"
# 64. 2200P schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200P.hta" -StepsJson "inputs\2200P-schedules-specify.steps.json" -OutputDir "captures\2200P-schedules-specify"
# 65. 2200S more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200S.hta" -StepsJson "inputs\2200S-more-rows.steps.json" -OutputDir "captures\2200S-more-rows"
# 66. 2200S schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2200S.hta" -StepsJson "inputs\2200S-schedules-specify.steps.json" -OutputDir "captures\2200S-schedules-specify"
# 67. 2550M schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2550M.hta" -StepsJson "inputs\2550M-schedules-specify.steps.json" -OutputDir "captures\2550M-schedules-specify"
# 68. 2551Q more-rows (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2551Q.hta" -StepsJson "inputs\2551Q-more-rows.steps.json" -OutputDir "captures\2551Q-more-rows"
# 69. 2551Q schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2551Q.hta" -StepsJson "inputs\2551Q-schedules-specify.steps.json" -OutputDir "captures\2551Q-schedules-specify"
# 70. 2552 schedules-specify (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2552.hta" -StepsJson "inputs\2552-schedules-specify.steps.json" -OutputDir "captures\2552-schedules-specify"
# 71. 2553 fiscal-year (shallow draft)
powershell -NoProfile -ExecutionPolicy Bypass -File tools\mshta-capture\driver\run-capture.ps1 -HtaPath "<PKG>\forms\BIR-Form2553.hta" -StepsJson "inputs\2553-fiscal-year.steps.json" -OutputDir "captures\2553-fiscal-year"
```

Note: the hta filenames above use the unversioned form name for
readability; the exact versioned file per form is the one the app ships
against (the mapping is in `crates/bir-core/data/agent-forms/`); substitute
it at capture time — e.g. `BIR-Form1702RTv2018C.hta`.

## The allowlist gate: what diverges today

`crates/bir-core/tests/mshta_oracle_test.rs` on main: the ALLOWLIST is
**empty** — zero key/value differences are tolerated between buwiz's
output and the 77 real captures; every key sequence and every value
matches. There is nothing allow-listed to triage as bug candidates. What
remains open instead:

- UNPROVEN (2 rows): `1702RT-122025` and `1702RT-122025-more` — the
  official 1702RT page reproducibly crashes with "Out of stack space" in
  real mshta before any capture reaches save; per the corrected findings
  this is a driver-environment artifact a hand-filing user does not hit
  at normal pace, but it is NOT SHOWN either way — the first licensed
  capture runs decide it.
- The comparison is newline-normalized positional records: raw captures
  are CRLF-mixed while the store is LF-normalized, so line-ending bytes
  are a documented blind spot of the gate, by design (the official
  package itself is non-uniform across forms).
- Nine existing captures were driven with steps altered to
  legacy-mshta-equivalent mechanisms (enumerated in PROVENANCE.md); they
  are evidence of the official computation but their inputs were shaped
  by the workaround, which the queue's fresh captures can retire.

## Generation notes per input

| input | derivation |
|---|---|
| `inputs/0605-repeat-period.steps.json` | period-shifted clone of 0605-12312025090203 (34 steps total) |
| `inputs/0605-fiscal-year.steps.json` | base with calendar->fiscal flips and fiscal year-end adjustments (1) (34 steps total) |
| `inputs/0619E-repeat-period.steps.json` | period-shifted clone of 0619E-062025 (23 steps total) |
| `inputs/0619E-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (24 steps total) |
| `inputs/0619F-repeat-period.steps.json` | period-shifted clone of 0619F-062025WF (24 steps total) |
| `inputs/0619F-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (25 steps total) |
| `inputs/1600PT-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (29 steps total) |
| `inputs/1600VT-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (29 steps total) |
| `inputs/1601C-repeat-period.steps.json` | period-shifted clone of 1601C-062025 (88 steps total) |
| `inputs/1601EQ-repeat-period.steps.json` | period-shifted clone of 1601EQ-2025Q1 (25 steps total) |
| `inputs/1601FQ-repeat-period.steps.json` | period-shifted clone of 1601FQ-2025Q2 (47 steps total) |
| `inputs/1601FQ-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (48 steps total) |
| `inputs/1601FQ-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (47 steps total) |
| `inputs/1602Q-repeat-period.steps.json` | period-shifted clone of 1602Q-2025Q3 (38 steps total) |
| `inputs/1602Q-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (38 steps total) |
| `inputs/1603Q-repeat-period.steps.json` | period-shifted clone of 1603Q-2025Q3 (31 steps total) |
| `inputs/1604C-repeat-period.steps.json` | period-shifted clone of 1604C-2025 (37 steps total) |
| `inputs/1604C-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (38 steps total) |
| `inputs/1604E-repeat-period.steps.json` | period-shifted clone of 1604E-2025 (36 steps total) |
| `inputs/1604E-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (37 steps total) |
| `inputs/1604E-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (36 steps total) |
| `inputs/1604F-repeat-period.steps.json` | period-shifted clone of 1604F-2025 (28 steps total) |
| `inputs/1604F-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (29 steps total) |
| `inputs/1604F-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (28 steps total) |
| `inputs/1606-repeat-period.steps.json` | period-shifted clone of 1606-06152025_T123456 (53 steps total) |
| `inputs/1700-repeat-period.steps.json` | period-shifted clone of 1700-2025 (39 steps total) |
| `inputs/1701-repeat-period.steps.json` | period-shifted clone of 1701-122025 (78 steps total) |
| `inputs/1701-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (78 steps total) |
| `inputs/1701A-repeat-period.steps.json` | period-shifted clone of 1701A-122025 (38 steps total) |
| `inputs/1701MS-repeat-period.steps.json` | period-shifted clone of 1701MS-122025 (27 steps total) |
| `inputs/1701MS-joint.steps.json` | base+joint extra steps adapted from 1701-122025-joint (added 4, dropped 51 ids absent in this form) (31 steps total) |
| `inputs/1701MS-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (16 added) (43 steps total) |
| `inputs/1701Q-repeat-period.steps.json` | period-shifted clone of 1701Q-2025Q2 (59 steps total) |
| `inputs/1701Q-joint.steps.json` | base+joint extra steps adapted from 1701-122025-joint (added 4, dropped 51 ids absent in this form) (63 steps total) |
| `inputs/1701Q-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (59 steps total) |
| `inputs/1702EX-repeat-period.steps.json` | period-shifted clone of 1702EX-122025 (42 steps total) |
| `inputs/1702EX-fiscal-year.steps.json` | base with calendar->fiscal flips and fiscal year-end adjustments (1) (42 steps total) |
| `inputs/1702MX-repeat-period.steps.json` | period-shifted clone of 1702MX-1225 (90 steps total) |
| `inputs/1702Q-repeat-period.steps.json` | period-shifted clone of 1702Q-2025Q2 (47 steps total) |
| `inputs/1702Q-fiscal-year.steps.json` | base with calendar->fiscal flips and fiscal year-end adjustments (0) (47 steps total) |
| `inputs/1702Q-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (2 added) (49 steps total) |
| `inputs/1702RT-repeat-period.steps.json` | period-shifted clone of 1702RT-122025 (73 steps total) |
| `inputs/1702RT-fiscal-year.steps.json` | base with calendar->fiscal flips and fiscal year-end adjustments (1) (73 steps total) |
| `inputs/1702RT-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (73 steps total) |
| `inputs/1706-repeat-period.steps.json` | period-shifted clone of 1706-03152025_T123456 (50 steps total) |
| `inputs/1706-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (50 steps total) |
| `inputs/1707-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (6 added) (45 steps total) |
| `inputs/1707A-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (132 steps total) |
| `inputs/1800-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (29 steps total) |
| `inputs/1801-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (58 steps total) |
| `inputs/2000-repeat-period.steps.json` | period-shifted clone of 2000-062025 (43 steps total) |
| `inputs/2000-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (43 steps total) |
| `inputs/2000OT-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (64 steps total) |
| `inputs/2200A-repeat-period.steps.json` | period-shifted clone of 2200A-03142025 (54 steps total) |
| `inputs/2200AN-repeat-period.steps.json` | period-shifted clone of 2200AN-06302025 (40 steps total) |
| `inputs/2200AN-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (40 steps total) |
| `inputs/2200C-repeat-period.steps.json` | period-shifted clone of 2200C-06302025 (41 steps total) |
| `inputs/2200C-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (41 steps total) |
| `inputs/2200M-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (100 steps total) |
| `inputs/2200P-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (98 steps total) |
| `inputs/2200S-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (62 steps total) |
| `inputs/2200S-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (61 steps total) |
| `inputs/2200T-repeat-period.steps.json` | period-shifted clone of 2200T-03142025 (53 steps total) |
| `inputs/2550M-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (39 steps total) |
| `inputs/2550Q-repeat-period.steps.json` | period-shifted clone of 2550Q-122025Q1 (87 steps total) |
| `inputs/2551Q-repeat-period.steps.json` | period-shifted clone of 2551Q-122025Q1 (72 steps total) |
| `inputs/2551Q-more-rows.steps.json` | base + invented values in the next row of the largest repeating group (1 added) (73 steps total) |
| `inputs/2551Q-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (72 steps total) |
| `inputs/2552-schedules-specify.steps.json` | base + invented values in schedule rows the base leaves empty (0 added) (71 steps total) |
| `inputs/2553-repeat-period.steps.json` | period-shifted clone of 2553-122025Q1 (44 steps total) |
| `inputs/2553-fiscal-year.steps.json` | base with calendar->fiscal flips and fiscal year-end adjustments (1) (44 steps total) |
