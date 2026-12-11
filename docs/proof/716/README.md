driver: gpui-agent-cli 0.5.0

# Proof of #716 on macOS — the 2551Q print preview on the native canvas

- commit proved: 59905f38b09be92f686944e827f9370f2c087f22 (feat/nsh-print-preview). The BEFORE set is main at b02e339a, the merge-base when the proof was first made; main's preview has not changed since.
- date: 2026-12-11
- machine: Apple Silicon Mac, macOS 26.6.2
- commands: `just e2e macos p718-suite` (once on main for BEFORE, once on the branch for AFTER), then `just e2e macos p716-suite`, `just e2e macos p716-other-suite`, `just e2e macos p716-video-suite` on the branch. The runner pins the dry-run, test-environment, no-keychain and sign-in-bypass settings; the data is the demo taxpayer only.
- proved twice: first at 90f9b6ce6, then again at 59905f38b after the window's code changed (it mounts one view of the sheet, and the list of canvas forms lives in Rust). Every suite passed again as written. Of the 23 AFTER pictures 22 came back byte for byte; `shot-form-explicit.png` differs only in the main window's theme button (the setting read System this time, Light the first time). The pictures and receipts here are the second run's; the BEFORE set is the first run's.
- the other systems: Linux in `linux/README.md`.

## Results

| suite | recipes | result |
|---|---|---|
| p718-suite on main (BEFORE) | setup-2551q, proof | 2 pass |
| p718-suite on the branch (AFTER) | setup-2551q, proof | 2 pass |
| p716-suite | setup-2551q, toolbar-and-keys, form-guide, outline, info | 5 pass |
| p716-other-suite | setup-other-form, other-form | 2 pass |
| p716-video-suite | setup-2551q-q2, video | 2 pass |

No recipe file needed any change; every suite passed as written on the first run, both times. `just e2e check` reports 0 problems for each of the four suites.

The same Mac at the same commit:

| what | result |
|---|---|
| Rust, the app crate | `only_a_form_the_canvases_draw_is_parsed_for_them` passes; the `sheetdoc` tests: 5 pass, 1 ignored |
| headless | `PreviewWindow.test.tsx` 14 of 14, `SheetCanvas.test.ts` 7 of 7, `print.test.tsx` 6 of 6; `just nsh-check` clean |
| real windows | `just nsh-shots print` and `just nsh-shots nshhtml` pass; the print test's "page loads" reads 1 |

## What each picture shows

`macos/before/` — today's HTML preview on main; `macos/after/` — the same four shots on the branch, now the native canvas. In each name, fit/100 is the zoom, light/dark the appearance.

- `shot-fit-light-explicit.png` / `shot-fit-dark-explicit.png` — the sheet at fit-width zoom.
- `shot-100-light-explicit.png` / `shot-100-dark-explicit.png` — the sheet at 100%.

BEFORE against AFTER, checked at pixel level. `macos/compare/` holds three pictures made from the four light shots with ImageMagick (crop, double every pixel, label; nothing redrawn): `fit-light.png` is the two windows side by side; `100-part1.png` and `100-part2.png` are the same rows of the sheet at 100%, the HTML preview above and the canvas below.

- The toolbar: the text toolbar ("Fit width / 100%", the caption "A4 · 2 pages · Folio sheet at 88%", Save as PDF and Print in words) becomes the icon toolbar: 100%, fit width, zoom out and zoom in on the left; the Form guide switch, info, save and print on the right. The caption's facts moved into the info popover.
- At 100% the sheet has the same place and the same size in both (665 px wide). Rules, boxes, shading, the barcode, the typed digits and the X marks match.
- Captions are within about a pixel of the web view's, not identical. Where it shows: a hair of space before the period after "Taxpayer" and before "(From Schedule 1 Item 7)"; the italic notes such as "(attach proof)" sit about a pixel lower; the "T" of "Tax Paid" in Item 16, a run of its own in the sheet, reads a little smaller; some comb ticks are a shade lighter. The sheet's HTML turns kerning off and the kit's canvas has no switch for it, which accounts for the spaces.
- At Fit width the canvas sheet is 761 px wide and the web view's 747 px: the web view keeps room for its scroll bar.
- The dark appearance darkens the window around the sheet in both; the paper stays white.

`macos/` flat — the p716-suite and p716-other-suite shots on the branch:

- `shot-fit/100/120/80-explicit.png` — the canvas at fit, 100%, 120% (four presses of zoom-in) and 80% (eight of zoom-out) driven by the toolbar buttons; the measured sheet widths are 761, 665, 797 and 530 px.
- `shot-key-fit/100/120/80-explicit.png` — the same four zoom states reached by the keys mod+shift+0, mod+0, mod+plus, mod+minus; the measured widths are identical to the button shots, so every key works.
- `shot-off-explicit.png` — a press on Item 17's amount box with the Form guide OFF: nothing lights, Part II stays folded.
- `shot-on-explicit.png` — the Form guide switched on (blue switch, top right).
- `shot-form-explicit.png` — the form page after the same press with the guide on: Part II · Total Tax Payable has unfolded, the page scrolled to Item 17 and the whole item glows; before the press the field did not exist in the tree (Part II starts folded).
- `shot-preview-explicit.png` — the preview at that moment; the press itself draws no outline on the sheet.
- `shot-tin-form-explicit.png` / `shot-tin-preview-explicit.png` — a press on the TIN's second group lights and scrolls to the TIN on the form page.
- `shot-outline-explicit.png` — after a drag inside the sheet, the blue hover outline shows around Item 17's amount boxes.
- `shot-info-explicit.png` — the info popover: sheet facts and the zoom/print shortcuts.
- `other-shot-fit/100/110-explicit.png` — another form (1701Q): the preview keeps today's rendering and the toolbar has no Form guide switch.

The receipts (`receipt-*.json`, paths stripped) are the runner's own reports.

## The recording

`media/pr1160-macos.mp4` and `media/pr1160-macos.gif` live on the proof-media/1160 branch (commit 1c86361cc), never here. Recorded at 59905f38b; 14 seconds, cropped to the app's two windows and trimmed to the app's run: the preview opens on the canvas, the zoom buttons run in and out, the Form guide is switched on, a press on the TIN's second group brings the form page to the TIN lit, a press on Item 17 unfolds Part II and lights it, the guide is switched off.

## After the proved commit

The commits after 59905f38b on this branch do not change what these pictures show: the merge of main (cd2d8dafb: the ZIP codes and version 1.0.1 of #1168 and a setup script of #1161, nothing under the print preview), and proof and docs files.

## Findings

- The hover outline does not appear after a plain press (only after moving the pointer over the sheet, as in the drag); the press still lights the field on the form page. This matches how the feature is meant to work: the outline follows the pointer, the guide press acts on the form.
- The video recipe's paced holds sum to more wall time than the runner's measured recipe time; the visible sequence in the recording is the real one.
- The p718 recipe starts from the theme setting System on a light desktop: it presses the theme button twice before its dark shots (System, Light, Dark) and once after them. The setting outlives a run, so a run that starts from Light takes its "dark" shots in the light appearance. Read the button's label ("Theme: system, press to change") before a picture run.
- Nothing else: no dead keys, no mis-aimed presses, no missing sheets.
