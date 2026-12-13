driver: gpui-agent-cli 0.5.0

# Proof — BIR Form 1601EQ on the native canvas (PR #1191)

- **Branch**: `feat/canvas-1601eq` (based on `feat/nsh-print-preview` at `2f2e92e6521bd78163478048d2d03804d5253be9`)
- **Parser PRs merged**: `#1183` (`feat/canvas-parser-insets-and-paths`), `#1185` (`feat/canvas-parser-cell-chrome`)
- **Before binary**: `2f2e92e6` (`canvas-1601eq-before-suite`, HTML preview)
- **After binary**: `6337ec01` (`canvas-1601eq-suite`, native NSH Canvas preview)
- **Media branch**: `proof-media/1191` at `11d1e487d4d6b8895fb53aa481354d4bd80d4e2b` (GIF + MP4 only)

## E2E suites

### BEFORE (`canvas-1601eq-before-suite`, App `2f2e92e6`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1601eq` | pass | 188 |
| 2 | `fill-1601eq` | pass | 9143 |
| 3 | `sheet-1601eq` | pass | 4270 |

Receipt: [before-report.md](before-report.md)

### AFTER (`canvas-1601eq-suite`, App `6337ec01`)

| # | recipe | result | ms |
|---|---|---|---:|
| 1 | `setup-1601eq` | pass | 163 |
| 2 | `fill-1601eq` | pass | 9060 |
| 3 | `sheet-1601eq` | pass | 4099 |
| 4 | `guide-1601eq` | pass | 20956 |

Receipt: [after-report.md](after-report.md)

### Regression suites (App `6337ec01`)

| suite | result | recipes | receipt |
|---|---|---|---|
| `p718-suite` | pass | 2/2 | [p718-report.md](p718-report.md) |
| `p716-suite` | pass | 5/5 | [p716-report.md](p716-report.md) |
| `p716-other-suite` | pass | 2/2 | [p716-other-report.md](p716-other-report.md) |

## Before / After pairs (HTML left, Canvas right)

| View | Sheet-only `compare -metric AE` (5% / 10% fuzz) | Pair |
|---|---:|---|
| Fit width | 202,639 / 174,341 | ![Fit width pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/pair-fit.png) |
| 100% page 1 top | 197,142 / 174,069 | ![100% p1 top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/pair-100-p1-top.png) |
| 100% page 1 bottom / page 2 top | 121,294 / 106,656 | ![100% p1 bottom pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/pair-100-p1-bottom.png) |
| 100% page 2 top | 13,700 / 10,298 | ![100% p2 top pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/pair-100-p2-top.png) |

## Form guide proof (4 distinct cell kinds)

| Cell | Kind | Highlight ID | Screenshot |
|---|---|---|---|
| Item 3 Amended Return (`Yes`) | checkbox | `fp-highlight-0:2` | ![Amended](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/guide-amended.png) |
| Item 5 No. of Sheets Attached | comb | `fp-highlight-0:4` | ![Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/guide-sheets.png) |
| Item 8 Withholding Agent's Name | text | `fp-highlight-1:2` | ![Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/guide-name.png) |
| Item 20 Less: Remittances Made (1st Month) | money | `fp-highlight-2:2` | ![Item 20](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/guide-tax20.png) |

## 400% boxed-digit crop pairs (HTML above, Canvas below)

Every digit, negative sign, separator, decimal dot, and comb tick matches HTML across both Page 1 and Page 2 — none under a separator, none extra, none missing.

- [Header year, quarter, amended & sheets (Items 1–5)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/crop-header-year.png)
- [TIN & RDO (Items 6–7)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/crop-tin-rdo.png)
- [ZIP code & Contact Number (Items 9A–11)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/crop-zip-tel.png)
- [Part II Amounts (Items 20–31, incl. negative over-remittance)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/crop-amounts.png)
- [Page 2 TIN & Withholding Agent's Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/6ff8826398ca9b5f4309199a369ebbc155ecf9d9/docs/proof/1191/crop-p2-tin.png)

## Tour media

- [Animated GIF](https://raw.githubusercontent.com/eBIRForms/eBIRForms/11d1e487d4d6b8895fb53aa481354d4bd80d4e2b/canvas-1601eq-tour.gif)
- [MP4 video](https://raw.githubusercontent.com/eBIRForms/eBIRForms/11d1e487d4d6b8895fb53aa481354d4bd80d4e2b/canvas-1601eq-tour.mp4)

## Multi-line field check (#1202)

Merged `origin/feat/canvas-field-lines` (#1202) and re-ran `canvas-1601eq-suite` on Linux (4/4 pass). BIR Form 1601EQ has no editable splittable plain-text box ≥ 15.55 pt (`frm1601EQ:txtTaxRate1`–`6` in `p1c53`/`p1c62`/`p1c71`/`p1c80`/`p1c89`/`p1c98` are read-only numeric ATC rates; all other ≥ 15.55 pt boxes on the sheet are character combs):

- Tax Agent Accreditation No./ Attorney's Roll No. (`txtTaxAgentNo`, `p1c164`): `"kind": "hidden"` under `"1601EQ"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Issue (`txtDateIssue`, `p1c166`): `"kind": "hidden"` under `"1601EQ"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
- Date of Expiry (`txtDateExpiry`, `p1c168`): `"kind": "hidden"` under `"1601EQ"` in `forms/schema-overrides.json`, filed blank, so it never holds a multi-line value.
