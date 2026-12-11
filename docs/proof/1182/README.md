# #1182 — BIR Form 0619-F print preview on the native canvas

- **Platform**: Ubuntu 22.04.5 LTS (`nsh 0.8.1+hexuria.1` at `719b986`, `gpui-agent-cli 0.5.0`)
- **Base / BEFORE commit**: `1aabea541` (`feat/nsh-print-preview`, HTML preview)
- **AFTER commit**: `e03a14365` (`feat/canvas-0619f`, native Canvas preview)
- **Proof media branch**: `proof-media/1182` (`1532be556`)

## E2E runs

### BEFORE (`canvas-0619f-before-suite`, App `1aabea541`)

| # | recipe | result | ms |
|---|---|---|---|
| 1 | `setup-0619f` | pass | 207 |
| 2 | `fill-0619f` | pass | 25842 |
| 3 | `sheet-0619f` | pass | 3611 |

### AFTER (`canvas-0619f-suite`, App `e03a14365`)

| # | recipe | result | ms |
|---|---|---|---|
| 1 | `setup-0619f` | pass | 170 |
| 2 | `fill-0619f` | pass | 25906 |
| 3 | `sheet-0619f` | pass | 4018 |
| 4 | `guide-0619f` | pass | 23866 |

### Regression suites (App `e03a14365`)

| suite | result | recipes |
|---|---|---|
| `p718-suite` | pass | 2/2 (`setup-2551q`, `proof`) |
| `p716-suite` | pass | 5/5 (`setup-2551q`, `toolbar-and-keys`, `form-guide`, `outline`, `info`) |
| `p716-other-suite` | pass | 2/2 (`setup-other-form`, `other-form`) |

## Before / After visual comparison

All 3 pairs (`940x1100`) were inspected at full size cell by cell (rules, grey bands, BIR seal, barcode, captions, comb digits, marks, and amounts):

| view | full AE (`-fuzz 5%`) | sheet-only AE (`-fuzz 5%`) | sheet-only AE (`-fuzz 10%`) | side-by-side |
|---|---:|---:|---:|---|
| Fit width | 215,381 | 214,722 | 184,436 | `0619f/pair-fit.png` |
| 100% page 1 top | 203,663 | 203,004 | 182,186 | `0619f/pair-100-p1-top.png` |
| 100% page 1 bottom | 193,753 | 193,094 | 173,019 | `0619f/pair-100-p1-bottom.png` |

### Inspection notes

- Pixel differences come solely from the ~1-2 px vertical paper-frame offset between the Blitz HTML picture path and the native Canvas path, stroke/glyph anti-aliasing, and the documented kerning difference on captions.
- Every rule, grey shading band, BIR seal, barcode (`0619-F 01/18 P1`), header digit comb (`01 2026`, `02 10 2026`), checkboxes/radios (Items 3, 4, 11), TIN/RDO/name/address/ZIP/contact/email comb characters, and all Part II money digits (Items 13–19, including 11-digit amounts and centavos) match the HTML reference with zero missing or shifted cells.
- Form guide verified across 4 distinct cell kinds: Item 2 Due Date (`fp-highlight-0:1`), Item 3 Amended Form checkbox (`fp-highlight-0:2`), Item 11 Withholding Agent Category radio (`fp-highlight-1:6`), and Item 18A Surcharge amount (`fp-highlight-2:5`), plus guide-off cleanup.

## Media (`proof-media/1182`)

- `0619f/pair-fit.png`, `0619f/pair-100-p1-top.png`, `0619f/pair-100-p1-bottom.png`
- `0619f/before-fit.png`, `0619f/after-fit.png`
- `0619f/before-100-p1-top.png`, `0619f/after-100-p1-top.png`
- `0619f/before-100-p1-bottom.png`, `0619f/after-100-p1-bottom.png`
- `0619f/guide-dueday.png`, `0619f/guide-amend.png`, `0619f/guide-category.png`, `0619f/guide-tax18a.png`
- `0619f/guide-0619f.gif` (8.8 s, 395 KB) and `0619f/guide-0619f.mp4` (8.7 s, 344 KB)
