driver: gpui-agent-cli 0.5.0

# 2200A print preview on the native canvas — Windows proof (#1228)

System: Windows Server 2022 (x86_64), window 1150x750 mode normal, demo taxpayer only, app driven by gpui-agent recipes only.
run date (Manila): 2026-12-12 (start of run)

- BEFORE lane: `91a317349` (the feat/nsh-print-preview base; the branch contains it; the form's recipe files copied in untracked for the run and removed after)
- AFTER lane: `01091124` (feat/canvas-2200a head as built and proved)

## Suite results

| suite | app commit | result |
|---|---|---|
| `canvas-2200a-before-suite` | 91a31734 | 3/3 pass |
| `canvas-2200a-suite` | 01091124 | 4/4 pass |
| `p718-suite` | 01091124 | 2/2 pass |
| `p716-suite` | 01091124 | 5/5 pass |

## What the pictures show

Every pair is the BEFORE lane's web view on the left and the AFTER lane's native canvas on the right, same scale and width. The canvas renders every value the web view shows: no value wrapped, cut, missing or different in any pair.

- `crops/crop-lastpage-p3.png`
- `pair-100-p1.png`
- `pair-100-p2.png`
- `pair-100-p3.png`
- `pair-fit.png`

run date (Manila): 2026-12-12 (end of run; the date did not change during the run)
