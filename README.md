# 2307 print preview on the native canvas - Windows proof (#1258)

System: Windows, gpui-agent-cli 0.5.0, print window 940x1100, demo taxpayer only. Run date 2026-12-13 (Manila).

- BEFORE: `bbd8515e2` (feat/form-2307-sheet; recipe files copied in untracked and removed after)
- AFTER: `03ea431b4` (feat/canvas-2307)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2307-before-suite | before | 3 pass, 1 skipped |
| canvas-2307-suite | after | 4 pass, 1 skipped |

The skipped entry in both is `sign-in-mock-fresh`, which runs only in `--accounts mock` mode; these are bypass-mode runs.

## The Form guide

The Form guide is verified by the highlight state waits, not by pictures: in the after run every row press lit its row on the first try - `fp-highlight-1:0` (payee TIN) 173 ms after the press, `fp-highlight-1:1` (payee name) 168 ms, `fp-highlight-2:0` (payor TIN) 198 ms, `fp-highlight-2:2` (payor address) 226 ms. The highlight itself is the fading border on the form's row in the MAIN window, never in the print preview, so it cannot appear in these pictures: the pictures in this folder cover the print window only. The recipe's `shot-main-*` steps are omitted here because on Windows they captured the print window (byte-identical steady-state captures), not the main window's lit row.

Every press on the sheet raises the main window by design (click-to-edit); before every row press after the first, the recipe re-foregrounds the preview with an idempotent click on `print-zoom-100` (already selected, so it changes no state).

## How the shots are synchronized

Every shot chains on the zoom or scroll step it pictures, and the fit shot chains on a `wait_until` of the fit button's `selected` state (a recipe `wait` step does not delay execution in gpui-agent-cli 0.5.0, so no recipe relies on one). Verified in these captures: no two sheet pictures share an md5, the fit shots are the fit zoom (for this single-page form fit computes to about 100%, so the zoom control reads 100% in them - the page truly fits the window), and the bottom shots show the scrolled page bottom with the final NOTE line fully visible.

## What the pictures show

`pair-fit.png`, `pair-100-p1-top.png` and `pair-100-p1-bottom.png` have the web view left and the canvas right, side by side at native scale (both windows 940x1100). 2307 is a single-page form, so page 1 is every page: the fit pair pictures the whole page in both renderings, the 100% pairs its top and its scrolled bottom. The filled values - payee TIN 222-333-444-000001, ACME SUPPLIES CO, 9 SUPPLIER ROAD, ZIP 3513, foreign address 10 DOWNING ST, payor TIN 000-123-453-00000, JUANA SANTOS, QUEZON CITY, ZIP 1100, ATC WI100 10,000.00 per month / 30,000.00 total / 600.00 withheld, ATC WB010 20,000.00 / 400.00 - sit in the same cells in both renderings. Every digit, comb tick, separator and amount matches; the differences are paper positioning, anti-aliasing and the renderers' own chrome.

## Files

| file | bytes | md5 |
|---|---|---|| after-100-p1-bottom.png | 230,623 | d9169498d98299c588140fd59d7c5cb0 |
| after-100-p1-top.png | 242,422 | b576b24fe12202c8e66ab71d6a8f080a |
| after-fit.png | 223,661 | 916f8b0ed69e5293eda58bc20d95d449 |
| after-report.json | 1,360 | 04e7e708a2cf1e95c53346aeeccfd626 |
| before-100-p1-bottom.png | 311,665 | 057e3ba7d04d8bec9bc2ceb73373b5e1 |
| before-100-p1-top.png | 329,041 | 3e79ac9823e5da0aa5c63128d56a5cd8 |
| before-fit.png | 343,159 | 4b178114a8835f48bf4281c8aa76414c |
| before-report.json | 1,220 | 9dce1f3577ce53b5a071964f55daa8b5 |
| pair-100-p1-bottom.png | 332,915 | b68f5d9113640c06e867cdab6fcf2f15 |
| pair-100-p1-top.png | 354,066 | a293f33edce9403597216c7a5f0a2dae |
| pair-fit.png | 352,079 | a782e41002f9734828039ced58931103 |
