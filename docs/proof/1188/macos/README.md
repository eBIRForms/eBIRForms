driver: gpui-agent-cli 0.5.0

# #1188 — BIR Form 2000 print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `ba2eecdb098bcdc39e1f70661f74a800b1bea173` (`feat/canvas-2000`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2000-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2000-suite` | `ba2eecdb` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `ba2eecdb` | 2/2 pass |

`p716-suite` passed 5/5 in the original macOS proof at `f22d69a8`; it was not rerun for this page-2 proof addition.

## macOS notes

- **Fill portability**: `canvas-2000-fill.json` clicks `fp-table-drpATCCode0-done` twice (commit, then close); on macOS the first click already commits and closes the row editor, so the second click fails `target_gone`. The suite entries use the target-variant mechanism: `"file": "canvas-2000-fill.json"` with `"macos": "canvas-2000-fill-macos.json"`, the macOS variant ending at the commit wait. Linux and Windows keep the original recipe.
- **Sheet portability**: the sheet recipe now scrolls the canvas to its page-2 100% capture. The macOS HTML web view cannot be brought to page 2 by driver scrolls, so the before-suite uses `canvas-2000-sheet-macos-web.json`, which stops after the page-1 100% capture. Linux and Windows keep the full sheet recipe.
- The page-2 web-view side of `pair-100-p2.png` is the committed upstream Linux 100% capture `../before-100-p2.png` (same sheet HTML and scale). `macos-webview-zoom40.png` is the macOS web view zoomed out to 40%; it shows both pages in the viewport as corroboration. Fractional-zoom text overlap makes the zoomed capture noisy, so it is not the 100% reference.
- The fill needed no `may_scroll` entries on macOS for this form.

## What the pictures show

Inspected `pair-fit.png`, `pair-100.png`, `pair-100-p2.png` and every crop pair in `crops/` (web view beside or above canvas): the month comb (Item 1), sheets comb (Item 3), TIN comb with its hyphen separators (Item 4), RDO comb (Item 5), ZIP comb (Item 7A), the amount combs of Items 14-19 including the negative balances of Items 16 and 18 (-11111.12), and the Schedule 1 ATC/tax-base/tax-due combs on page 2. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing is missing, shifted, clipped or misrendered. No field value takes more than one line. Differences are limited to the small paper offset between the two paths and glyph anti-aliasing.
