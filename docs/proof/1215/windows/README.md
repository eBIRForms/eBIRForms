driver: gpui-agent-cli 0.5.0

# 1606 print preview on the native canvas — Windows proof (#1215)

System: Windows Server 2022 (x86_64), window 1150x750 mode normal, demo taxpayer only, app driven by gpui-agent recipes only.
run date (Manila): 2026-12-12 (start of run)

- BEFORE lane: `91a317349` (the feat/nsh-print-preview base; the branch contains it; the form's recipe files copied in untracked for the run and removed after)
- AFTER lane: `d9d95406` (feat/canvas-1606 head as built and proved)

## Suite results

| suite | app commit | result |
|---|---|---|
| `canvas-1606-before-suite` | 91a31734 | 3/3 pass |
| `canvas-1606-suite` | d9d95406 | 4/4 pass |
| `p718-suite` | d9d95406 | 2/2 pass |
| `p716-suite` | d9d95406 | 5/5 pass |

## What the pictures show

Every pair is the BEFORE lane's web view on the left and the AFTER lane's native canvas on the right, same scale and width. The canvas renders every value the web view shows: no value wrapped, cut, missing or different in any pair.

- `pair-100-bottom.png`
- `pair-100-p2-top.png`
- `pair-100-top.png`
- `pair-fit.png`

- Split boxes: BIR Form 1606 has no editable splittable plain-text box of 15.55 pt or taller — the accreditation/date boxes are unmapped and filed blank, the signature lines are 10.05 pt inner height, and the Schedule 1 row cells are 14.22 pt. No split crop applies.

run date (Manila): 2026-12-12 (end of run; the date did not change during the run)
