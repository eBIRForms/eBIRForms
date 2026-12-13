driver: gpui-agent-cli 0.5.0

# 2307 print preview on the native canvas — macOS proof (#1258)

System: macOS (aarch64), gpui-agent-cli 0.5.0, window 940x1030, demo taxpayer only.

- BEFORE: `bbd8515e2` (feat/form-2307-sheet; recipe files copied in untracked and removed after)
- AFTER: `a0c351528` (feat/canvas-2307)

## Suite results

| suite | commit | result |
|---|---|---|
| canvas-2307-before-suite | before | 3 pass, 1 skipped, 1 fail at `scroll-p1-bottom` |
| canvas-2307-suite | after | 4 pass, 1 skipped |

The skipped entry in both is `sign-in-mock-fresh`, which runs only in `--accounts mock` mode; these are bypass-mode runs. The before-suite failure is the known macOS web-view limitation below, after the fit and 100% shots used here were already captured; it is not a form regression.

## How the shots are synchronized

Every shot chains on the zoom or scroll step it pictures, and the fit shot chains on a `wait_until` of the fit button's `selected` state, which the tree exposes exactly while fit zoom is active (a recipe `wait` step does not delay execution in gpui-agent-cli 0.5.0, so no recipe relies on one). The numeric zooms expose no positive state and the grammar has no bounds matcher, so the 100% and bottom shots are DAG-chained only. Verified in these captures: no two pictures in this folder share an md5, and the paper widths measured in the shots are the zoom states' own — canvas fit 907 px, canvas 100% 793 px, web fit 891 px, web 100% 793 px.

## Window keying on macOS

macOS viewport screenshots capture whichever window is key, and the preview window only becomes key some time after it opens. Both suites therefore age the preview before shooting it:

- AFTER (`canvas-2307-suite`): the form-guide recipe runs before the sheet recipe. It opens the preview itself and exercises it for about half a minute, so by the time the sheet shots fire the preview is key. The sheet recipe must not click `fp-print` again: re-clicking with the preview already open undoes the keying and the shots capture the main window. It waits for the preview the guide opened instead. The before-suite's copy (`canvas-2307-sheet-open.json`) keeps the opening click because nothing else opens the preview there.

The guide's row presses work against the windowing by design: every press on the sheet raises the main window (click-to-edit), and the `fp-highlight` it lights is the fading border on the form row in the MAIN window, never in the print preview. Before every row press after the first, the recipe re-foregrounds the preview with an idempotent click on `print-zoom-100` (already selected, so it changes no state). The guide shots — the `shot-main-*` steps, named for the window they are meant to picture — fire while the row is lit and are meant to picture the main window's lit row; on macOS they still capture the key print preview instead, because a synthesized press does not re-key windows here, so on this platform they carry no visual information — the lit-row captures come from the Windows and Linux runs, where raising the main window takes effect.
- BEFORE (`canvas-2307-before-suite` on the base): the proof run opened the preview first, then ran the fill recipe (about two and a half minutes of typing in the main window), then shot. The web preview shows the filled values, so the sheet reads the data live or on render. This ordering lives only in the untracked proof-run copies on the base commit; the committed before-suite keeps the shared fill-then-sheet order, which is correct on Linux and Windows where no keying problem exists.

## What the pictures show

`pair-fit.png` and `pair-100-p1-top.png` have the web view left and the canvas right, side by side at native scale. At 100% both renderers measure the same 793 px paper width; the fit widths differ a little (web 891, canvas 907) because fit-to-window is each renderer's own computation. 2307 is a single-page form, so page 1 is every page: the fit pair pictures the whole page in both renderings, the 100% pair its top; `after-100-p1-bottom.png` is the page bottom on the canvas (the canvas sheet scrolls; the macOS web view cannot be scrolled through the driver — `scroll` on it fails with "node is not scrollable" — so the web side of a bottom pair comes from the Linux captures when they land).

The 400% crops in `crops/` have the web view above and the canvas below: the payee TIN comb, name and address rows (`crop-1`), the payor TIN, name and address rows (`crop-2`) and the Part III amount rows (`crop-3`). The filled values — payee TIN 222-333-444-000001, ACME SUPPLIES CO, 9 SUPPLIER ROAD, ZIP 3513, foreign address 10 DOWNING ST, payor TIN 000-123-453-00000, JUANA SANTOS, QUEZON CITY, ZIP 1100, ATC WI100 10,000.00 per month / 30,000.00 total / 600.00 withheld, ATC WB010 20,000.00 / 400.00 — sit in the same cells in both renderings. Every digit, comb tick, separator and amount matches; the differences are paper positioning and anti-aliasing. No field value takes more than one line or is cut at its box in either rendering.
