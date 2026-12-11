driver: gpui-agent-cli 0.5.0

# #1188 — BIR Form 2000 print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `f22d69a85c8b48715b4ac0c44be203c7ae6d0305` (`feat/canvas-2000`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2000-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2000-suite` | `f22d69a8` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `f22d69a8` | 2/2 pass |
| `p716-suite` | `f22d69a8` | 5/5 pass |

## macOS notes

- **Fill portability**: `canvas-2000-fill.json` clicks `fp-table-drpATCCode0-done` twice (commit, then close); on macOS the first click already commits and closes the row editor, so the second click fails `target_gone`. The suite entries use the target-variant mechanism: `"file": "canvas-2000-fill.json"` with `"macos": "canvas-2000-fill-macos.json"`, the macOS variant ending at the commit wait. Linux and Windows keep the original recipe.
- **No scrolling sheet steps**: the sheet recipe takes Fit width and 100% shots without scrolling, so no macos-web sheet variant was needed.
- The fill needed no `may_scroll` entries on macOS for this form.

## What the pictures show

Inspected `pair-fit.png`, `pair-100.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the month comb (Item 1), sheets comb (Item 3), TIN comb with its hyphen separators (Item 4), RDO comb (Item 5), ZIP comb (Item 7A) and the amount combs of Items 14-19 including the negative balances of Items 16 and 18 (-11111.12). Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
