driver: gpui-agent-cli 0.5.0

# 2550Q print preview on the native canvas — Windows proof (#1232)

System: Windows Server 2022 (x86_64), window 1150x750 mode normal, demo taxpayer only, app driven by gpui-agent recipes only.
run date (Manila): 2026-12-12 (start of run)

- BEFORE lane: `91a317349` (the feat/nsh-print-preview base; the branch contains it; the form's recipe files copied in untracked for the run and removed after)
- AFTER lane: `6550bc5c` (feat/canvas-2550q head as built and proved)

## Suite results

| suite | app commit | result |
|---|---|---|
| `canvas-2550q-before-suite` | 91a31734 | 3/3 pass |
| `canvas-2550q-suite` | 6550bc5c | 4/4 pass |
| `p718-suite` | 6550bc5c | 2/2 pass |
| `p716-suite` | 6550bc5c | 5/5 pass |

## What the pictures show

Every pair is the BEFORE lane's web view on the left and the AFTER lane's native canvas on the right, same scale and width. The canvas renders every value the web view shows: no value wrapped, cut, missing or different in any pair.

- `pair-100-p1-bottom.png`
- `pair-100-p1-top.png`
- `pair-100-p2-bottom.png`
- `pair-100-p2-top.png`
- `pair-fit.png`


## Additions in this commit

- `canvas-2550q-fill-windows.json` (new): the fill’s windows variant — one explicit scroll step before the DOMINANT press, which the window’s height occludes; plus the matching windows entry and may_scroll on the suite files. No step whose purpose is proving the app’s own scrolling was touched.

run date (Manila): 2026-12-12 (end of run; the date did not change during the run)
