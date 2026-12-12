driver: gpui-agent-cli 0.5.0

# #1204 — BIR Form 2200-S print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `9c8e7876c1ef66ac9f38db260b232eaa791cce7f` (`feat/canvas-2200s`, native Canvas preview, merges the field-lines change of #1202)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-2200s-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-2200s-suite` | `9c8e7876` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `9c8e7876` | 2/2 pass |
| `p716-suite` | `9c8e7876` | 5/5 pass |

## macOS notes

- **New form, first proof.** This form has no splittable editable box; every value sits in letter/amount combs or single-line boxes.
- **No before page-2 web picture on macOS**: the unscrollable-WKWebView limitation; the before-suite uses the committed `canvas-2200s-sheet-macos-web.json` variant. The AFTER canvas `after-100-p2.png` exists without a web counterpart.
- No `may_scroll` entries or fill variants were needed on macOS for this form.

## What the pictures show

Inspected the pair pictures and every crop pair in `crops/` (web view above, canvas below, 400%): the date comb with slash separators (Item 1), sheets comb (Item 3), TIN comb with hyphen separators (Item 4), RDO comb (Item 5), ZIP comb (Item 7A), the amount combs of Items 18-26 including decimal-point cells, and the Part IV detail combs. Every digit, comb tick, decimal point and separator matches the web-view reference. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant down the page) and glyph anti-aliasing. No field value takes more than one line or is cut at its box, in either rendering.
