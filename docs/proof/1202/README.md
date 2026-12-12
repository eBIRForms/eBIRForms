driver: gpui-agent-cli 0.5.0

# Proof for PR #1202 (`feat/canvas-field-lines`)

## Linux 400% crop — BIR Form 2553 Item 8 (Line of Business/Occupation)

HTML (`before-100.png`) beside Canvas (`feat/canvas-field-lines` merged into `feat/canvas-2553`, `canvas-2553-suite` 4/4 pass), both cropped at identical dimensions and scaled 400%:

![2553 Item 8 HTML beside Canvas (400%)](https://raw.githubusercontent.com/eBIRForms/eBIRForms/b13560f7dc51c3689a976e5bfd82dba95a46a866/docs/proof/1202/crop-2553-item8.png)

## 2551Q regression check (Linux vs `2f2e92e65`)

- `p718-suite`: 2/2 pass, **4/4** pictures byte-for-byte identical to `2f2e92e65`.
- `p716-suite`: 5/5 pass, **14/14** preview canvas pictures byte-for-byte identical to `2f2e92e65` (the remaining 2 pictures, `03-form-guide/shot-form-explicit.png` and `03-form-guide/shot-tin-form-explicit.png`, are the main form window without a canvas).
- Total: **18/20** byte-for-byte identical (**18/18** canvas pictures identical).
