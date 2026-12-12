driver: gpui-agent-cli 0.5.0

# 1700 print preview on the native canvas — Windows proof (#1211)

System: Windows Server 2022 (x86_64), window 1150x750 mode normal, demo taxpayer only, app driven by gpui-agent recipes only.
run date (Manila): 2026-12-12 (start of run)

- BEFORE lane: `91a317349` (the feat/nsh-print-preview base; the branch contains it; the form's recipe files copied in untracked for the run and removed after)
- AFTER lane: `5553b455` (feat/canvas-1700 head as built and proved)

## Suite results

| suite | app commit | result |
|---|---|---|
| `canvas-1700-before-suite` | 91a31734 | 3/3 pass |
| `canvas-1700-suite` | 5553b455 | 4/4 pass |
| `p718-suite` | 5553b455 | 2/2 pass |
| `p716-suite` | 5553b455 | 5/5 pass |

## What the pictures show

Every pair is the BEFORE lane's web view on the left and the AFTER lane's native canvas on the right, same scale and width. The canvas renders every value the web view shows: no value wrapped, cut, missing or different in any pair.

- `pair-100-bottom.png`
- `pair-100-p2-top.png`
- `pair-100-top.png`
- `pair-fit.png`

- Split boxes: BIR Form 1700 has no editable splittable plain-text box of 15.55 pt or taller — all editable inputs use boxed character slots, and the one tall non-slot cell (the signature line) is non-editable and filed blank. No split crop applies.

## Additions in this commit

- `canvas-1700-fill-windows.json` (new): the fill's windows variant — one explicit scroll step before the attachments press, which the window's height occludes — plus the matching windows entry and `may_scroll` on the suite files. The may_scroll windows list covers exactly the steps that scrolled in the run, no more: set-amended, set-ftc-no, set-att (read from the runner receipt's per-step scrolled counts). No step whose purpose is proving the app's own scrolling was touched.

run date (Manila): 2026-12-12 (end of run; the date did not change during the run)
