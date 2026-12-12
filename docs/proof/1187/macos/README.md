driver: gpui-agent-cli 0.5.0

# #1187 — BIR Form 0605 print preview on the native canvas — macOS proof

- **System**: macOS (Apple Silicon), `nsh 0.8.1+hexuria.1` at `719b986`, gpui-agent-cli 0.5.0
- **BEFORE commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (HTML web-view preview)
- **AFTER commit**: `75dd202ffc613fa31703074a759d6e748c053b4b` (`feat/canvas-0605`, native Canvas preview, merges the field-lines change of #1202)

## Suite results (just e2e macos)

| suite | app commit | result |
|---|---|---|
| `canvas-0605-before-suite` | `2f2e92e6` | 3/3 pass (setup, fill, sheet) |
| `canvas-0605-suite` | `75dd202f` | 4/4 pass (setup, fill, sheet, guide) |
| `p718-suite` | `75dd202f` | 2/2 pass |
| `p716-suite` | `75dd202f` | 5/5 pass |

## macOS notes

- **Re-proof at the field-lines head**: all after pictures, pairs and crops refreshed. `crops/split-item12-lob-side.png` is the Item 12 Line of Business proof, web view beside canvas at the same scale and width: "RETAIL TRADE AND GENERAL" / "MERCHANDISE SERVICES" sits in two lines as in the web view.
- Item 12 is on page 1 within the 100% viewport, so the web side is a straight before-shot crop.
- No `may_scroll` entries or fill variants were needed on macOS for this form.

## What the pictures show

Inspected the pair pictures and every crop pair in `crops/` (web view above, canvas below, 400%): the year-ended comb (Item 2, with the preprinted bold "20"), sheets comb (Item 5), TIN comb with tick marks (Item 9), RDO comb (Item 10), ZIP comb (Item 16), telephone box (Item 14), the text amounts of Items 19-21 with their decimal-point cells, and the Part III detail combs. Every digit, comb tick, decimal point and separator matches the web-view reference. Differences are limited to a uniform vertical shift of the paper (~7-8 px at 100%, constant down the page) and glyph anti-aliasing. Item 12 is the only multi-line field value and is proven in the split crop; no other value wraps or is cut at its box in either rendering.
