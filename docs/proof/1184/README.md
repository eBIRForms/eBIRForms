driver: gpui-agent-cli 0.5.0

# Proof: BIR Form 2553 on the native NSH Canvas (PR #1184)

- **Form:** BIR Form 2553 (slug `2553-1999`, 1 page)
- **Branch:** `feat/canvas-2553` (stacked on [#1183](https://github.com/eBIRForms/eBIRForms/pull/1183) `feat/canvas-parser-insets-and-paths`, base `feat/nsh-print-preview` @ `1aabea541923cef601a3419eb965cccc14d97ee8`)
- **Platform:** Linux (Ubuntu 22.04.5 LTS, `nsh 0.8.1+hexuria.1`)
- **Before reference:** HTML print preview at `1aabea541923cef601a3419eb965cccc14d97ee8` (`canvas-2553-before-suite`, 3/3 pass)
- **After build:** Native NSH Canvas preview (`canvas-2553-suite`, 4/4 pass)

## Side-by-side comparison

### Fit width (full page)

![Before vs after fit width](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/pair-fit.png)

- Full window ImageMagick RMSE: `8944.05 (0.1365)` (includes the Form guide switch in the canvas toolbar and 1-2px subpixel viewport alignment).
- Individual captures:
  - [before-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/before-fit.png)
  - [after-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/after-fit.png)

### 100% zoom

![Before vs after 100% zoom](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/pair-100.png)

- Full window ImageMagick RMSE: `7971.43 (0.1216)`.
- Individual captures:
  - [before-100.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/before-100.png)
  - [after-100.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/after-100.png)

## Form guide proof

Animated overview ([guide-2553.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/021004f2244be00b6a6a7adb2b458190b3c0dfed/guide-2553.mp4)):

![Form guide animation](https://raw.githubusercontent.com/eBIRForms/eBIRForms/021004f2244be00b6a6a7adb2b458190b3c0dfed/guide-2553.gif)

| Step | Pressed sheet item | Form-side highlight node | Capture |
|---|---|---|---|
| 1 | Item 5 (Number of sheets attached) | `fp-highlight-0:4` | [guide-01-sheets.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/guide-01-sheets.png) |
| 2 | Item 8 (Line of business) | `fp-highlight-1:2` | [guide-02-lob.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/guide-02-lob.png) |
| 3 | Item 13 (Tax relief radio) | `fp-fieldhighlight-radio:1:7` | [guide-03-treaty.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/guide-03-treaty.png) |
| 4 | Item 20B (Creditable tax withheld) | `fp-highlight-2:4` | [guide-04-20b.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/guide-04-20b.png) |

## Cell-by-cell inspection

- Header: BIR seal image, title block, form number `2553`, `July 1999 (ENCS)`, DLN and PSIC pointer triangles rendered.
- Part I: Calendar `X`, 1st quarter `X`, Amended Yes `X`, Year Ended `1 2 2 0 2 6`, Number of sheets `1 2`, TIN `0 0 0 1 2 3 4 5 3 0 0 0 0 0`, RDO `0 3 9`, Line of Business `SPECIAL ECONOMIC ZONE ENTERPRISE`, Taxpayer Name `JUANA SANTOS`, Telephone `8 1 2 3 4 5 6`, Registered Address `QUEZON CITY`, Zip `1 1 0 0`, Tax Relief Yes `X` + `SPECIAL RATE`.
- Part II: Dynamic row 14 (`12,345,678 . 90`, `5%`, `617,283 . 95`), row 18 (`OTHERS`, `OT012`, `100,000 . 00`, `5%`, `5,000 . 00`), Total Tax Due `622,283 . 95`, Items 20A `50,000 . 00`, 20B `25,000 . 00`, 20C `75,000 . 00`, Item 21 `547,283 . 95`, Penalties `0 . 00`, Item 23 `547,283 . 95` — all pesos and centavos split cleanly across printed decimal dots with no overlap.
- Part III: Details of Payment grid, pointer triangles, and decimal dots match the HTML baseline.

## Verification

| Check | Result |
|---|---|
| `cargo test --lib` (`sheetdoc::tests`, `print::tests`) | 14 passed, 0 failed |
| `nsh check` + `nsh build` | pass |
| `nsh test` (`SheetCanvas`, `PreviewWindow`, `focusBridge`, `FormPagePreviewClick`) | 36 passed, 0 failed |
| `just e2e check canvas-2553-suite` | 4 recipes, 0 problems |
| `just e2e linux canvas-2553-before-suite` (at `1aabea541`) | 3 pass |
| `just e2e linux canvas-2553-suite` | 4 pass |
| `just e2e linux p718-suite` (2551Q regression) | 2 pass |
| `just e2e linux p716-other-suite` (unported HTML regression) | 2 pass |

## Receipts

- [receipt-before.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/receipt-before.json)
- [receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/receipt-after-sheet.json)
- [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/520b633bd2a42f40167396cd084709cefa0a9b8b/docs/proof/1184/receipt-after-guide.json)
