driver: gpui-agent-cli 0.5.0

# BIR Form 2000-OT Canvas Print-Preview Proof (PR #1193)

## Splittable-box proof (`#1202`)

Merges `#1202` (`origin/feat/canvas-field-lines`). Schedule 1.B row 1 Name of Corporate Stock (`p2c71`, `frm2000OT:sched1B:txtNameOfCorpStock0`, `198.2 × 19.2pt`) is filled with `"NORTHERN LUZON INDUSTRIAL HOLDINGS CORPORATION"`.

![2000OT Schedule 1.B p2c71 HTML beside Canvas (400%)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/8eabddc8cac694924bb079e5edb3b2b5f6f7110a/docs/proof/1193/crop-split-sched1b-stock.png)

- **Form**: BIR Form 2000-OT (`2000-ot-2018`, 2 printed pages)
- **Base commit**: `2f2e92e6521bd78163478048d2d03804d5253be9` (`feat/nsh-print-preview`)
- **Port commit**: `059bd4606` (`feat/canvas-2000ot`)
- **Platform**: Ubuntu 22.04.5 LTS (Linux, `nsh 0.8.1+hexuria.1`)
- **Suites**:
  - `canvas-2000ot-before-suite`: 3/3 pass (`setup-2000ot`, `fill-2000ot`, `sheet-2000ot`)
  - `canvas-2000ot-suite`: 4/4 pass (`setup-2000ot`, `fill-2000ot`, `sheet-2000ot`, `guide-2000ot`)
  - `p718-suite`: 2/2 pass (2551Q regression)
  - `p716-other-suite`: 2/2 pass (unported form HTML fallback regression)
  - `cargo test --manifest-path nsh/Cargo.toml --lib print::tests sheetdoc::tests::parses_2000ot_whole_with_filled_values`: 41/41 pass

## Side-by-Side Pairs (HTML Before vs Canvas After)

| View | RMSE (0..1) | Pair |
|---|---|---|
| Fit width | `0.1214` | ![Fit width pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/pair-fit.png) |
| 100% Page 1 | `0.1456` | ![100% Page 1 pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/pair-100-p1.png) |
| 100% Page 2 | `0.0641` | ![100% Page 2 pair](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/pair-100-p2.png) |

## Equal-Width 400% Boxed-Digit Crop Pairs

Every boxed digit row on both pages was cropped at the same scale and equal final width and inspected at 400%:

- **Page 1 Item 4 (Number of Sheet/s Attached — `0 4`)**:
  ![Item 4 Sheets 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p1-item4-sheets.png)
- **Page 1 Item 5 TIN (`000 123 453 00000`) & Item 6 RDO (`039`)**:
  ![Item 5 TIN and Item 6 RDO 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p1-item5-6-tin-rdo.png)
- **Page 1 Item 8A ZIP Code (`1100`)**:
  ![Item 8A ZIP 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p1-item8a-zip.png)
- **Page 1 Item 9 Contact Number (`09171234567`)**:
  ![Item 9 Contact 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p1-item9-contact.png)
- **Page 1 Item 11B Other Party TIN (`123 456 789 00000`)**:
  ![Item 11B Other TIN 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p1-item11b-other-tin.png)
- **Page 1 Part II Amounts (Items 14–21, including `12,345.67` and `-12,345.67`)**:
  ![Part II Amounts 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p1-part2-amounts.png)
- **Page 2 Header TIN (`000 123 453 00000`)**:
  ![Page 2 Header TIN 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p2-tin.png)
- **Page 2 Schedule 2 Amounts (Items 1A `2,345,678.90`, 1B `1,234,567.89`, 2)**:
  ![Page 2 Schedule 2 Amounts 400%](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/crop-p2-sched2-amounts.png)

## Form Guide Verification

Four presses across both sheets lit the matching field rows in the form window:

1. Page 2 Schedule 1A OCT No (`print-sheet-2` @ `(151, 227)`) -> `fp-row-frm2000OT:sched1A:txtOCTNo0-0-highlight`:
   ![Guide Page 2 OCT No](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/guide-01-p2-oct.png)
2. Page 1 Item 4 Sheets (`print-sheet-1` @ `(651, 170)`) -> `fp-highlight-0:3`:
   ![Guide Item 4 Sheets](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/guide-02-sheets.png)
3. Page 1 Item 11A Other Party Name (`print-sheet-1` @ `(396, 381)`) -> `fp-highlight-1:8`:
   ![Guide Item 11A Name](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/guide-03-other-name.png)
4. Page 1 Item 18 Tax Paid (`print-sheet-1` @ `(571, 602)`) -> `fp-highlight-2:4`:
   ![Guide Item 18 Tax Paid](https://raw.githubusercontent.com/eBIRForms/eBIRForms/ce675db7903f38b4b206b70c596ef39d05471a30/docs/proof/1193/guide-04-tax18.png)

## Receipts

- `receipt-before-sheet.json`
- `receipt-after-sheet.json`
- `receipt-after-guide.json`
