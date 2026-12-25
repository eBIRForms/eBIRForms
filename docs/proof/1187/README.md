driver: gpui-agent-cli 0.5.0

# BIR Form 0605 native canvas print preview proof (PR #1187)

- **Branch**: `feat/canvas-0605` (base `feat/nsh-print-preview`)
- **Before binary**: HTML/WebView path (`241a372f`, built in `~/build-before`)
- **After binary**: Native NSH canvas path (`22c788e7`, built in `~/build-after`)
- **Merged parser PRs**:
  - PR #1183 (`feat/canvas-parser-insets-and-paths`, `0605a5a2b`): SVG `<path>` rules (pointer triangles, decimal dots) and decimal-split money span insets.
  - PR #1185 (`feat/canvas-parser-cell-chrome`, `14f7a1ee4`): `.c` inline `background`/`box-shadow:inset` borders and `.s` `linear-gradient` comb ticks (Item 9 TIN boxes and spacers).
- **Receipts (home paths stripped)**:
  - `before-sheet-receipt.json`
  - `after-sheet-receipt.json`
  - `after-guide-receipt.json`

## BEFORE (`canvas-0605-before-suite`, App `241a372f`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-0605` | pass | 165 |
| 2 | `fill-0605` | pass | 16175 |
| 3 | `sheet-0605` | pass | 2948 |

## AFTER (`canvas-0605-suite`, App `22c788e7`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-0605` | pass | 166 |
| 2 | `fill-0605` | pass | 15984 |
| 3 | `sheet-0605` | pass | 3077 |
| 4 | `guide-0605` | pass | 23797 |

## Regression suites (App `22c788e7`)

| suite | result | recipes |
|---|---|---|
| `p718-suite` | pass | 2/2 |
| `p716-suite` | pass | 5/5 |
| `p716-other-suite` | pass | 2/2 |

## Visual comparison (sheet-only crop `940x1048+0+52`, excluding toolbar)

| pair | `compare -metric AE -fuzz 5%` | `compare -metric AE -fuzz 10%` | inspection |
|---|---:|---:|---|
| Fit width | 167,054 | 139,675 | Zero missing or shifted cells; pointer triangles, TIN comb boxes/spacers/ticks, decimal-split money amounts, captions, and seal all align. Remaining pixel delta is the ~1-2 px paper-frame offset, stroke anti-aliasing, and documented caption kerning. |
| 100% page 1 top | 156,275 | 141,772 | Header, Items 1-8, Part I (Items 9-18 including Item 9 TIN boxes and ticks), and Part II match cell for cell. |
| 100% page 1 bottom | 151,400 | 137,892 | Part II totals (Items 19-21), signature/declaration boxes (22A/22B), and Part III payment table (Items 23-26D) match cell for cell. |

### Fit width (before vs after)

![pair-fit](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/pair-fit.png)

### 100% page 1 top (before vs after)

![pair-100-p1-top](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/pair-100-p1-top.png)

### 100% page 1 bottom (before vs after)

![pair-100-p1-bottom](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/pair-100-p1-bottom.png)

## Form guide walkthrough (`guide-0605`)

Four distinct cell kinds pressed on `print-sheet-1` with Form guide enabled, each focusing and lighting the matching form-page highlight target (`fp-highlight-0:2` Quarter checkbox, `fp-highlight-0:4` No. of Sheets digit comb, `fp-highlight-1:4` Taxpayer's Name text box, `fp-highlight-2:0` Item 19 money cell), then toggling Form guide off and verifying `print-hover-box` clears:

![canvas-0605-guide](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4f56d6f4bb0624cc55a1dd92822aefb9fdee7b9b/canvas-0605-guide.gif)

- MP4 recording: [canvas-0605-guide.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/4f56d6f4bb0624cc55a1dd92822aefb9fdee7b9b/canvas-0605-guide.mp4)
- Individual guide frames:
  - [guide-quarter.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/guide-quarter.png)
  - [guide-sheets.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/guide-sheets.png)
  - [guide-name.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/guide-name.png)
  - [guide-tax19.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b884b6b0e75c16113eb3aa34bb1b452023c7daa8/docs/proof/1187/guide-tax19.png)

## 400% boxed-digit crop pairs (HTML above, Canvas below)

- Header dates & No. of Sheets (Items 1–6): ![0605 header dates 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d41248a3419571d80c4b389d158cff3ae63b8b1b/docs/proof/1187/crop-header-dates.png)
- Return Period & Tax Type Code (Items 7–8): ![0605 return period 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d41248a3419571d80c4b389d158cff3ae63b8b1b/docs/proof/1187/crop-return-period.png)
- TIN and RDO (Items 9–12): ![0605 TIN and RDO 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d41248a3419571d80c4b389d158cff3ae63b8b1b/docs/proof/1187/crop-tin-rdo.png)
- Telephone and ZIP Code (Items 14–16): ![0605 ZIP and tel 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d41248a3419571d80c4b389d158cff3ae63b8b1b/docs/proof/1187/crop-zip-tel.png)
- Amounts Part II (Items 19–21): ![0605 amounts 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/d41248a3419571d80c4b389d158cff3ae63b8b1b/docs/proof/1187/crop-amounts.png)

Inspection of all five 400% crops: every digit sits in the matching group, none under a separator, and Items 1–8, 10 (RDO), 14 (Tel), 16 (ZIP), and 19–21 (amounts) match HTML tick-for-tick. On Item 9 (TIN), `html-frozen/0605-1999/index.html` defines `background:linear-gradient(#000,#000) right bottom / 0.72pt 5.76pt no-repeat` comb ticks on `.s` slots; Canvas renders those ticks (via #1185) while the Linux WebKitGTK HTML picture drops them at 100% zoom.

## 400% two-line split crop (#1202, HTML left, Canvas right)

- **Box**: Item 12 Line of Business/Occupation (`frm0605:txtLineBus`, `p1c33`, `158.4pt × 18.96pt`)
- **Value**: `RETAIL TRADE AND GENERAL MERCHANDISE SERVICES`
- **Observation**: Merged `origin/feat/canvas-field-lines` (#1202) and retook BEFORE (3/3 pass) and AFTER (4/4 pass). Both HTML and Canvas wrap the value identically onto two lines (`RETAIL TRADE AND GENERAL` / `MERCHANDISE SERVICES`) at the same line height and position with zero clipping.

![0605 Item 12 two-line split 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/23827c79c41e205aac0507ad4b0e36cfba1554cd/docs/proof/1187/crop-split-item12.png)
