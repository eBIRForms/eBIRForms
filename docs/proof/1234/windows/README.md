driver: gpui-agent-cli 0.5.0

# 1701Q print preview on the native canvas — Windows proof (#1234)

System: Windows Server 2022 (x86_64), window 1150x750 mode normal, demo taxpayer only, app driven by gpui-agent recipes only.
run date (Manila): 2026-12-12 (start of run)

- BEFORE lane: `91a317349` (the feat/nsh-print-preview base; the branch contains it; the form's recipe files copied in untracked for the run and removed after)
- AFTER lane: `58ce8229` (feat/canvas-1701q head as built and proved)

## Suite results

| suite | app commit | result |
|---|---|---|
| `canvas-1701q-before-suite` | 91a31734 | 3/3 pass |
| `canvas-1701q-suite` | 58ce8229 | 4/4 pass |
| `p718-suite` | 58ce8229 | 2/2 pass |
| `p716-suite` | 58ce8229 | 5/5 pass |
| `p716-other-suite` | 58ce8229 | 2/2 pass |

## What the pictures show

Every pair is the BEFORE lane's web view on the left and the AFTER lane's native canvas on the right, same scale and width. The canvas renders every value the web view shows: no value wrapped, cut, missing or different in any pair.

- `pair-100-p1.png`
- `pair-100-p2.png`
- `pair-fit.png`

run date (Manila): 2026-12-12 (end of run; the date did not change during the run)
