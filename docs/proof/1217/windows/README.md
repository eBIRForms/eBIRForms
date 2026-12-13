driver: gpui-agent-cli 0.5.0

# 1701A print preview on the native canvas — Windows proof (#1217)

System: Windows Server 2022 (x86_64), window 1150x750 mode normal, demo taxpayer only, app driven by gpui-agent recipes only.
run date (Manila): 2026-12-12 (start of run)

- BEFORE lane: `91a317349` (the feat/nsh-print-preview base; the branch contains it; the form's recipe files copied in untracked for the run and removed after)
- AFTER lane: `6a73c374` (feat/canvas-1701a head as built and proved)

## Suite results

| suite | app commit | result |
|---|---|---|
| `canvas-1701a-before-suite` | 91a31734 | 3/3 pass |
| `canvas-1701a-suite` | 6a73c374 | 4/4 pass |
| `p718-suite` | 6a73c374 | 2/2 pass |
| `p716-suite` | 6a73c374 | 5/5 pass |

## What the pictures show

Every pair is the BEFORE lane's web view on the left and the AFTER lane's native canvas on the right, same scale and width. The canvas renders every value the web view shows: no value wrapped, cut, missing or different in any pair.

- `crops/crop-split-item41.png`
- `pair-100-bottom.png`
- `pair-100-p2-top.png`
- `pair-100-top.png`
- `pair-fit.png`

- Split boxes: the editable plain-text boxes of 15.55 pt or taller (Items 41, 42, 50, 51 descriptions) are capped at 50 characters in forms/forms-schema.json. Item 41 carries the 50-character wide-letter value; it fits on a single line at the box's type size on both the web view and the canvas — see crops/crop-split-item41.png, web beside canvas at 400%, same break, same digits.

run date (Manila): 2026-12-12 (end of run; the date did not change during the run)
