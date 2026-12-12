driver: gpui-agent-cli 0.5.0

# #1186 — BIR Form 1604-C print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `51d6bcd06c37c4f728521c13846fc9928729c178` (`feat/canvas-1604c`, native Canvas preview)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-1604c-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-1604c-suite` | `51d6bcd0` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `51d6bcd0` | 2/2 pass |
| `p716-suite` | `51d6bcd0` | 5/5 pass |

## macOS notes

- **No scrolling sheet steps**: this form's sheet recipe takes Fit width and 100% shots without scrolling, so no portability variant was needed; the fill and sheet recipes run as committed on every system.
- The fill needed no `may_scroll` entries on macOS for this form.

## What the pictures show

Inspected `pair-fit.png`, `pair-100.png` and every crop pair in `crops/` (web view above, canvas below, 400%): the year comb (Item 1), sheets comb (Item 3), TIN comb with its slash separators (Item 4), RDO comb (Item 5), the letter combs of Items 6-7, ZIP comb (Item 7A), the overremittance amount comb (Item 12) and the Part II month tables. Every digit, comb tick, decimal point and separator matches the web-view reference; nothing missing, shifted or misrendered. Differences are limited to the ~1-2 px vertical paper offset between the two paths and glyph anti-aliasing; the canvas digits sit in the same comb cells with the same bottom tick marks.
