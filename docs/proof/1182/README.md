driver: gpui-agent-cli 0.5.0

# #1182 — BIR Form 0619-F print preview on the native canvas

- **Platform**: Ubuntu 22.04.5 LTS (`nsh 0.8.1+hexuria.1` at `719b986`, `gpui-agent-cli 0.5.0`)
- **Base / BEFORE commit**: `1aabea541` (`feat/nsh-print-preview`, HTML preview)
- **AFTER commit**: `e03a14365` (`feat/canvas-0619f`, native Canvas preview)
- **PNGs and receipts commit**: `f3525913d18aa1a9a567c69c9d382c7c4a196b99` (`docs/proof/1182/`)
- **GIF and MP4 commit**: `942e34bece22f7c7396ccebbad0ac49ae9886596` (`proof-media/1182`)

## E2E runs

### BEFORE (`canvas-0619f-before-suite`, App `1aabea541`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-0619f` | pass | 207 |
| 2 | `fill-0619f` | pass | 25842 |
| 3 | `sheet-0619f` | pass | 3611 |

### AFTER (`canvas-0619f-suite`, App `e03a14365`)

| # | recipe | result | ms |
|---|---|---|---:|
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
| Fit width | 215,381 | 214,722 | 184,436 | [pair-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/pair-fit.png) |
| 100% page 1 top | 203,663 | 203,004 | 182,186 | [pair-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/pair-100-p1-top.png) |
| 100% page 1 bottom | 193,753 | 193,094 | 173,019 | [pair-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/pair-100-p1-bottom.png) |

### Inspection notes

- Pixel differences come solely from the ~1–2 px vertical paper-frame offset between the Blitz HTML picture path and the native Canvas path, stroke/glyph anti-aliasing, and the documented kerning difference on captions.
- Every rule, grey shading band, BIR seal, barcode (`0619-F 01/18 P1`), header digit comb (`01 2026`, `02 10 2026`), checkboxes/radios (Items 3, 4, 11), TIN/RDO/name/address/ZIP/contact/email comb characters, and all Part II money digits (Items 13–19, including 11-digit amounts and centavos) match the HTML reference with zero missing or shifted cells.
- Form guide verified across 4 distinct cell kinds: Item 2 Due Date (`fp-highlight-0:1`), Item 3 Amended Form checkbox (`fp-highlight-0:2`), Item 11 Withholding Agent Category radio (`fp-highlight-1:6`), and Item 18A Surcharge amount (`fp-highlight-2:5`), plus guide-off cleanup.

## Pictures, receipts, and recordings

- Before / After / Pair PNGs (in `docs/proof/1182/` at `f3525913d18aa1a9a567c69c9d382c7c4a196b99`):
  - [before-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/before-fit.png), [after-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/after-fit.png), [pair-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/pair-fit.png)
  - [before-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/before-100-p1-top.png), [after-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/after-100-p1-top.png), [pair-100-p1-top.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/pair-100-p1-top.png)
  - [before-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/before-100-p1-bottom.png), [after-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/after-100-p1-bottom.png), [pair-100-p1-bottom.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/pair-100-p1-bottom.png)
  - [guide-dueday.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/guide-dueday.png), [guide-amend.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/guide-amend.png), [guide-category.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/guide-category.png), [guide-tax18a.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f3525913d18aa1a9a567c69c9d382c7c4a196b99/docs/proof/1182/guide-tax18a.png)
- Runner receipts (home paths stripped): `before-sheet-receipt.json`, `after-sheet-receipt.json`, `after-guide-receipt.json`
- Form guide recordings (`proof-media/1182` at `942e34bece22f7c7396ccebbad0ac49ae9886596`):
  - [guide-0619f.gif](https://raw.githubusercontent.com/eBIRForms/eBIRForms/942e34bece22f7c7396ccebbad0ac49ae9886596/0619f/guide-0619f.gif) (8.8 s, 395 KB)
  - [guide-0619f.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/942e34bece22f7c7396ccebbad0ac49ae9886596/0619f/guide-0619f.mp4) (8.7 s, 344 KB)

## 400% boxed-digit crop pairs (HTML above, Canvas below)

- Header dates (Items 1–5): ![0619F header dates 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f93fde5355d9e057275aa22a79f04459a5231495/docs/proof/1182/crop-header-dates.png)
- TIN and RDO (Items 6–7): ![0619F TIN and RDO 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f93fde5355d9e057275aa22a79f04459a5231495/docs/proof/1182/crop-tin-rdo.png)
- ZIP and Contact Number (Items 9A–10): ![0619F ZIP and contact 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f93fde5355d9e057275aa22a79f04459a5231495/docs/proof/1182/crop-zip-tel.png)
- Amounts Part II (Items 13–18C): ![0619F amounts 13-18C 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f93fde5355d9e057275aa22a79f04459a5231495/docs/proof/1182/crop-amounts-1.png)
- Amounts Part II (Items 18B–19): ![0619F amounts 18B-19 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f93fde5355d9e057275aa22a79f04459a5231495/docs/proof/1182/crop-amounts-2.png)

Inspection of all five 400% crops: every digit sits in the matching group, none under a separator, no extra ticks, no missing ticks or digits.

## Multi-line field layout (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and re-ran `canvas-0619f-suite` (4/4 pass). BIR Form 0619F has no editable free-text box ≥ 15.55pt that can hold a multi-line value:

- Item 5 Tax Type Code (`frm0619F:txtTaxTypeCode`, `p1c20`, `20.16pt`): fixed two-option select (`WB` or `WF` in `forms/forms-schema.json`), so it never holds a multi-line value.
- Tax Agent Accreditation No. (`txtTaxAgentNo`, `p1c105`, `19.47pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (`0619F.txtTaxAgentNo`), filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c107`, `19.47pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (`0619F.txtDateIssue`), filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c109`, `19.95pt`): `"kind": "hidden"` in `forms/schema-overrides.json` (`0619F.txtDateExpiry`), filed blank, so it never holds a multi-line value.

## macOS

The macOS proof is in `macos/README.md`. The Linux and macOS captures were taken a day apart, so the interest line — and the totals that include it — differ by exactly one day of interest: item 18B Interest is 999,452,054.82 on Linux vs 1,002,739,726.05 on macOS, a difference of 3,287,671.23 = 10,000,000,000 × 12% / 365. Each system's own web and canvas pair agrees.
