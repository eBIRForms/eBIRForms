driver: gpui-agent-cli 0.5.0

# 2307 print preview on the native canvas — macOS proof (#1258)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 940x1030, demo taxpayer only.

- BEFORE: `bbd8515e2` (feat/form-2307-sheet; recipe files copied in untracked and removed after)
- AFTER: `e903828b3` (feat/canvas-2307)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2307-before-suite | before | 4 pass, 1 skipped |
| canvas-2307-suite | after | 4 pass, 1 skipped |

The skipped entry in both is `sign-in-mock-fresh`, which runs only in `--accounts mock` mode; these are bypass-mode runs.

## Window keying on macOS

macOS viewport screenshots capture whichever window is key, and the preview window only becomes key some time after it opens; recipe `wait` steps do not delay execution in gpui-agent-cli 0.5.0, so a settle cannot age it. Both suites therefore age the preview before shooting it:

- AFTER (`canvas-2307-suite`): the form-guide recipe runs before the sheet recipe. It opens the preview itself and exercises it for about half a minute, so by the time the sheet shots fire the preview is key. The sheet recipe must not click `fp-print` again: re-clicking with the preview already open undoes the keying and the shots capture the main window. It waits for the preview the guide opened instead. The before-suite's copy (`canvas-2307-sheet-open.json`) keeps the opening click because nothing else opens the preview there.
- BEFORE (`canvas-2307-before-suite` on the base): the proof run opened the preview first, then ran the fill recipe (about two and a half minutes of typing in the main window), then shot. The web preview shows the filled values, so the sheet reads the data live or on render. This ordering lives only in the untracked proof-run copies on the base commit; the committed before-suite keeps the shared fill-then-sheet order, which is correct on Linux and Windows where no keying problem exists.

## What the pictures show

`pair-100-p1-top.png` and `pair-fit.png` have the web view left and the canvas right, width-matched (the web view's 100% is about 12% wider than the canvas's; both are the renderers' own 100%). 2307 is a single-page form, so page 1 is every page: the fit pair pictures the whole page in both renderings, the 100% pair its top; `after-100-p1-bottom.png` is the page bottom on the canvas (the canvas sheet scrolls; the macOS web view cannot be scrolled through the driver, so the web side of a bottom pair comes from the Linux captures when they land).

The 400% crops in `crops/` have the web view above and the canvas below: the payee TIN comb, name and address rows (`crop-1`), the payor TIN, name and address rows (`crop-2`) and the Part III amount rows (`crop-3`). The filled values — payee TIN 222-333-444-000001, ACME SUPPLIES CO, 9 SUPPLIER ROAD, ZIP 3513, payor TIN 000-123-453-00000, JUANA SANTOS, QUEZON CITY, ZIP 1100, ATC WI100 10,000.00 per month / 30,000.00 total / 600.00 withheld, ATC WB010 20,000.00 / 400.00 — sit in the same cells in both renderings. Every digit, comb tick, separator and amount matches; the differences are paper positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
