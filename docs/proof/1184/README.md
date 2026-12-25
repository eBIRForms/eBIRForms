driver: gpui-agent-cli 0.5.0

# Proof: BIR Form 2553 on the native NSH Canvas (PR #1184)

- **Form:** BIR Form 2553 (slug `2553-1999`, 1 page)
- **Branch:** `feat/canvas-2553` (merges base `feat/nsh-print-preview` @ `2f2e92e6521bd78163478048d2d03804d5253be9`, [#1183](https://github.com/eBIRForms/eBIRForms/pull/1183) `feat/canvas-parser-insets-and-paths` @ `dcaf4eadb7714aeb92f67b4b40d67f95b1fb0d99`, and [#1185](https://github.com/eBIRForms/eBIRForms/pull/1185) `feat/canvas-parser-cell-chrome` @ `06b89e33031fc5f9aa1082636f2185c51d7ea6c9`)
- **Platform:** Linux (Ubuntu 22.04.5 LTS, `nsh 0.8.1+hexuria.1`)
- **Before reference:** HTML print preview at `1aabea541923cef601a3419eb965cccc14d97ee8` (`canvas-2553-before-suite`, 3/3 pass)
- **After build:** Native NSH Canvas preview (`canvas-2553-suite`, 4/4 pass)

## Capture-label correction (before-fit vs. before-100)

The Linux `before-fit.png` and `before-100.png` were originally committed with their names swapped: the file named `before-fit.png` showed the 100% toolbar state and a 794 px sheet, and the file named `before-100.png` showed fit-width and a 908 px sheet. The after-lane captures were correctly named. The two before files were corrected by renaming only — no capture was retaken or edited. Because the pair composites had been built from the misnamed files, each original pair mixed a before half of one zoom with an after half of the other; `pair-fit.png` and `pair-100.png` were recomposed in this commit from the corrected captures (every panel is pixel-identical to its individual capture, verified). The 400% crop pairs below were first derived before the correction from the files as then named, so their before halves came from the fit-width capture. They have since been regenerated from the corrected `before-100.png` and `after-100.png` at the same crop rectangles, so both halves of every crop pair are now true-100% imagery at the same zoom.

## Side-by-side comparison

### Fit width (full page)

![Before vs after fit width](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/pair-fit.png)

- Full window ImageMagick RMSE: `6784.31 (0.103522)` recomputed on the corrected same-zoom pair (see the correction note below; the figure first published here, `18307 (0.2793)`, had been measured on cross-zoom imagery).
- Individual captures:
  - [before-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/before-fit.png)
  - [after-fit.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/after-fit.png)

### 100% zoom

![Before vs after 100% zoom](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/pair-100.png)

- Full window ImageMagick RMSE: `7669.76 (0.117033)` recomputed on the corrected same-zoom pair (the first-published `17797.9 (0.2716)` was likewise cross-zoom).
- Individual captures:
  - [before-100.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/before-100.png)
  - [after-100.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/after-100.png)

## 400% boxed digit row crops

Every boxed digit row in `before-100.png` vs `after-100.png` was cropped and inspected at 400%. The crops were regenerated after the capture-label correction above, so in every pair below both halves are true-100% imagery at the same zoom. Unless a note says otherwise, the judgment on each regenerated pair is: same boxes, same values, same positions, no shift — the canvas sheet matches the HTML sheet digit for digit.

### Item 6 — TIN (`000 | 123 | 453 | 00000`)

![Item 6 TIN 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-item6-tin.png)

- Merging [#1185](https://github.com/eBIRForms/eBIRForms/pull/1185) (`feat/canvas-parser-cell-chrome`) resolved the TIN layout: the four white `.c` boxes (`p1c18`, `p1c20`, `p1c22`, `p1c24`) and three orange `#ffcc99` spacer cells (`p1c19`, `p1c21`, `p1c23`) with `0.72pt #000` inset borders paint over the `.rl` layer, placing `000 | 123 | 453 | 00000` cleanly inside their four groups with no digit under any separator.
- Note on the bottom comb ticks in Item 6: `html-frozen/2553-1999/index.html` declares `background:linear-gradient(#000,#000) right bottom / 0.72pt 5.94pt no-repeat` on each non-final `.s` slot of `p1c18`/`p1c20`/`p1c22`/`p1c24`. Linux WebKitGTK's print-PDF path dropped those `linear-gradient` ticks in `before-100.png`, while the canvas renderer draws them as declared (2 ticks per 3-digit group and 4 ticks in the 5-digit branch group, none under the orange spacers). The regenerated same-zoom crop confirms this is a real renderer difference and not a zoom artifact of the original cross-zoom crop: the digits sit in the same boxes at the same positions in both halves, and only the comb ticks differ.

### Item 7 — RDO Code (`039`)

![Item 7 RDO Code 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-item7-rdo.png)

### Item 2 — Year Ended (`12 / 2026`) and Item 5 — Number of sheets attached (`12`)

![Item 2 Year Ended 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-item2-date.png)

![Item 5 Number of sheets attached 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-item5-sheets.png)

### Item 10 — Telephone Number (`8123456`) and Item 12 — Zip Code (`1100`)

![Item 10 Telephone and Item 12 Zip Code 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-item10-12-tel-zip.png)

### Item 8 — Line of Business/Occupation (`SPECIAL ECONOMIC ZONE ENTERPRISE`)

The wrapped two-line value was compared at 400% in `crop-item8-line-of-business.png` (a side-by-side pair rather than stacked): same box, same wrapped value, no shift.

### Part II — ATC (`14B`–`18B`)

![Part II ATC 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-part2-atc.png)

### Part II — Amounts (`14C/E`–`18C/E`, `19`–`21`, `22A`–`22D`, `23`)

![Part II Amounts 14C/E-18C/E 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-part2-amounts-top.png)

![Part II Amounts 19-21 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-part2-amounts-bot.png)

![Part II Penalties 22A-22D and Total Payable 23 400% crop pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/crop-part2-penalties-23.png)

## Form guide proof

Animated overview ([guide-2553.mp4](https://raw.githubusercontent.com/eBIRForms/eBIRForms/021004f2244be00b6a6a7adb2b458190b3c0dfed/guide-2553.mp4)):

![Form guide animation](https://raw.githubusercontent.com/eBIRForms/eBIRForms/021004f2244be00b6a6a7adb2b458190b3c0dfed/guide-2553.gif)

| Step | Pressed sheet item | Form-side highlight node | Capture |
|---|---|---|---|
| 1 | Item 5 (Number of sheets attached) | `fp-highlight-0:4` | [guide-01-sheets.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/guide-01-sheets.png) |
| 2 | Item 8 (Line of business) | `fp-highlight-1:2` | [guide-02-lob.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/guide-02-lob.png) |
| 3 | Item 13 (Tax relief radio) | `fp-fieldhighlight-radio:1:7` | [guide-03-treaty.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/guide-03-treaty.png) |
| 4 | Item 20B (Creditable tax withheld) | `fp-highlight-2:4` | [guide-04-20b.png](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/guide-04-20b.png) |

## Verification

| Check | Result |
|---|---|
| `cargo test --lib sheetdoc` | 15 passed, 0 failed, 1 ignored |
| `nsh check` + `nsh build` | pass |
| `just e2e check canvas-2553-suite` | 4 recipes, 0 problems |
| `just e2e linux canvas-2553-before-suite` (at `1aabea541`) | 3 pass |
| `just e2e linux canvas-2553-suite` | 4 pass |
| `just e2e linux p718-suite` + `p716-suite` (#1183 vs `2f2e92e65`) | 12/12 byte-for-byte identical |

## Receipts

- [receipt-before.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/receipt-before.json)
- [receipt-after-sheet.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/receipt-after-sheet.json)
- [receipt-after-guide.json](https://raw.githubusercontent.com/eBIRForms/eBIRForms/f84a7c355f44642fe920609e8894911c17c5ff69/docs/proof/1184/receipt-after-guide.json)
