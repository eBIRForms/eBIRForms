driver: gpui-agent-cli 0.5.0

# #1184 — BIR Form 2553 print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `a9f6997d81358dec9a04c38df26fdf4dff1eb936` (`feat/canvas-2553`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2553-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2553-suite` | `a9f6997d` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `a9f6997d` | 2/2 pass |
| `p716-suite` | `a9f6997d` | 5/5 pass |

## macOS notes

- **Re-proof at the field-lines head**: this commit merges `feat/canvas-field-lines` (#1202); all after pictures, pairs and crops are refreshed. `crops/item8-lob-side.png` is the Item 8 proof, web view left, canvas right, same scale and width: the canvas lays "SPECIAL ECONOMIC ZONE ENTERPRISE" out in two lines placed as in the web view — no clipping.
- The fill needed no `may_scroll` entries on macOS for this form.

## What the pictures show

Inspected `pair-fit.png`, `pair-100.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year-ended comb (Item 2), sheets comb (Item 5), TIN comb (Item 6), RDO comb (Item 7), telephone comb (Item 10), ZIP comb (Item 12), the ATC rows 14A-18E with their amounts, the total rows 19-23 and the Part III detail combs. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant from top to bottom of the page) and glyph anti-aliasing. Item 8 (Line of Business) is the multi-line check: web and canvas both show two lines, same break and placement.
