driver: gpui-agent-cli 0.5.0

# Proof of #716 on macOS — the 2551Q print preview on the native canvas

- commit proved: 20a2f4a96bdcf3e2739437e98b04d5caa33d8390 (feat/nsh-print-preview). The BEFORE set is main at b02e339a, the merge-base when the proof was first made; main's preview has not changed since.
- date: 2026-12-11
- machine: Apple Silicon Mac, macOS 26.6.2
- commands: `just e2e macos p718-suite` (once on main for BEFORE, once on the branch for AFTER), then `just e2e macos p716-suite`, `just e2e macos p716-other-suite`, `just e2e macos p716-video-suite` on the branch. The runner pins the dry-run, test-environment, no-keychain and sign-in-bypass settings; the data is the demo taxpayer only.
- proved six times: at 90f9b6ce6; at 59905f38b after the window's code changed (it mounts one view of the sheet, and the list of canvas forms lives in Rust); at f34a98432 after the review's fixes (Fit width on the web view, the Form guide of a page made again, the paper's color and shadow from the theme, a document with running HTML kept on the HTML path); and at 96f57eaf5 after the review's second round (the Form guide answers for the form page on top, and a page that goes takes only its own bridge; a checkbox is its own target; a value with no place on its page keeps the HTML path); at 55136a8e7 once the form-guide recipe waits for Item 6's lit frame after its press on the TIN; and at 20a2f4a96 once it brings the preview to the front before that press. Every suite passed as written each time. The pictures and receipts here are the sixth run's; the BEFORE set is the first run's.
- the third run against the second: the three earlier pictures of the other form came back byte for byte. In the 18 pictures of the 2551Q preview the sheet is the same pixel for pixel; only the soft shadow around the paper differs, which is the theme's now. The two pictures of the form page differ in the window's corner pixels and, in one, in how far the lit item's glow had faded. Three pictures are new (Fit width's steps on the other form).
- the fourth run against the third: 25 of the 26 driver pictures came back byte for byte. The 26th, `other-shot-fit-info-explicit.png`, differs in 3,231 pixels: the info button's tooltip ("About this preview") is in front of the popover's first line.
- the sixth run against the fourth and against the fifth: 25 of the 26 driver pictures came back byte for byte. The 26th, `shot-form-explicit.png`, differs in 16 pixels, all in the window's three caption buttons.
- the other systems: Linux in `linux/README.md`, Windows in `windows/README.md`.

## Results

| suite | recipes | result |
|---|---|---|
| p718-suite on main (BEFORE) | setup-2551q, proof | 2 pass |
| p718-suite on the branch (AFTER) | setup-2551q, proof | 2 pass |
| p716-suite | setup-2551q, toolbar-and-keys, form-guide, outline, info | 5 pass |
| p716-other-suite | setup-other-form, other-form | 2 pass |
| p716-video-suite | setup-2551q-q2, video | 2 pass |

Every suite passed as written on the first run, each time. `just e2e check` reports 0 problems for each of the four suites. The other form's recipe grew by 20 steps for the third run: Fit width, the info popover, one step in and one step out. The form-guide recipe grew by three steps for the last two runs: after its press on the TIN it waits for Item 6's lit frame (`fp-highlight-1:0`) before the form page's picture, and before that press it presses the preview's 100% button and waits 0.8 s, so the press is made in the window already in front.

The same Mac at 96f57eaf5; from there to the proved commit one recipe file changes and nothing else:

| what | result |
|---|---|
| Rust, the app crate | `cargo test --locked --manifest-path nsh/Cargo.toml --no-fail-fast`: 211 pass, 0 fail, 3 ignored, in 12 test binaries. It ran at 3f79fceab: from there to the proved commit one headless test file and one recipe file change, and no Rust |
| type check and build | `just nsh-check -v` passes; `just nsh-build` passes and prints no warning |
| headless | `focusBridge.test.ts` 6 of 6, `session.test.ts` 32 of 32, `SheetCanvas.test.ts` 7 of 7, `print.test.tsx` 7 of 7, `PreviewWindow.test.tsx` 17 of 17, `FormPagePreviewClick.test.tsx` 8 of 8, `session.previewSync.test.ts` 4 of 4, `session.fixes.test.ts` 64 of 64, `all43.test.ts` 45 of 45. `titles.test.ts` 12 of 12, `controller.test.ts` 23 of 23 and `theme.test.ts` 19 of 19 last ran at f34a98432; what they test has not changed since |

The real-window shot tests (`just nsh-shots print`, `just nsh-shots nshhtml`) last ran on this Mac at 59905f38b and passed there, the print test's "page loads" reading 1. They were not run again since; the headless `print.test.tsx` presses the same fixture at the same window size.

## What each picture shows

`macos/before/` — today's HTML preview on main; `macos/after/` — the same four shots on the branch, now the native canvas. In each name, fit/100 is the zoom, light/dark the appearance.

- `shot-fit-light-explicit.png` / `shot-fit-dark-explicit.png` — the sheet at fit-width zoom.
- `shot-100-light-explicit.png` / `shot-100-dark-explicit.png` — the sheet at 100%.

BEFORE against AFTER, checked at pixel level. `macos/compare/` holds three pictures made from the four light shots with ImageMagick (crop, double every pixel, label; nothing redrawn): `fit-light.png` is the two windows side by side; `100-part1.png` and `100-part2.png` are the same rows of the sheet at 100%, the HTML preview above and the canvas below.

- The toolbar: the text toolbar ("Fit width / 100%", the caption "A4 · 2 pages · Folio sheet at 88%", Save as PDF and Print in words) becomes the icon toolbar: 100%, fit width, zoom out and zoom in on the left; the Form guide switch, info, save and print on the right. The caption's facts moved into the info popover.
- At 100% the sheet has the same place and the same size in both (665 px wide). Rules, boxes, shading, the barcode, the typed digits and the X marks match.
- Captions are within about a pixel of the web view's, not identical. Where it shows: a hair of space before the period after "Taxpayer" and before "(From Schedule 1 Item 7)"; the italic notes such as "(attach proof)" sit about a pixel lower; the "T" of "Tax Paid" in Item 16, a run of its own in the sheet, reads a little smaller; some comb ticks are a shade lighter. The sheet's HTML turns kerning off and the kit's canvas has no switch for it, which accounts for the spaces.
- At Fit width the canvas sheet is 761 px wide and the web view's 747 px: the web view keeps room for its scroll bar.
- The dark appearance darkens the window around the sheet in both; the paper stays white (the theme's `paper` role is white in both appearances).

`macos/` flat — the p716-suite and p716-other-suite shots on the branch:

- `shot-fit/100/120/80-explicit.png` — the canvas at fit, 100%, 120% (four presses of zoom-in) and 80% (eight of zoom-out) driven by the toolbar buttons; the measured sheet widths are 761, 665, 797 and 530 px.
- `shot-key-fit/100/120/80-explicit.png` — the same four zoom states reached by the keys mod+shift+0, mod+0, mod+plus, mod+minus; the measured widths are identical to the button shots, so every key works.
- `shot-off-explicit.png` — a press on Item 17's amount box with the Form guide OFF: nothing lights, Part II stays folded.
- `shot-on-explicit.png` — the Form guide switched on (blue switch, top right).
- `shot-form-explicit.png` — the form page after the same press with the guide on: Part II · Total Tax Payable has unfolded, the page scrolled to Item 17 and the whole item glows; before the press the field did not exist in the tree (Part II starts folded).
- `shot-preview-explicit.png` — the preview at that moment; the press itself draws no outline on the sheet.
- `shot-tin-form-explicit.png` / `shot-tin-preview-explicit.png` — a press on the TIN's second group lights and scrolls to the TIN on the form page. The form page's picture is taken once Item 6's lit frame is in the tree.
- `shot-outline-explicit.png` — after a drag inside the sheet, the blue hover outline shows around Item 17's amount boxes.
- `shot-info-explicit.png` — the info popover: sheet facts and the zoom/print shortcuts.
- `other-shot-fit/100/110-explicit.png` — another form (1701Q): the preview keeps today's rendering and the toolbar has no Form guide switch.
- `other-shot-fit-info-explicit.png` — the same form at Fit width with the info popover open. It reads "Showing at 112%": the zoom the page is fitted at in this 940-point window. In this run the info button's tooltip is in front of the popover's first line.
- `other-shot-fit-in-explicit.png` — one press of zoom in from Fit width: "Showing at 115%", the next step of five above what was shown, and the sheet is wider than the window's fit.
- `other-shot-fit-out-explicit.png` — Fit width again, then one press of zoom out: "Showing at 110%", and the sheet is narrower. The recipe waits for each of the two lines by its words, so a wrong number fails the run.

The receipts (`receipt-*.json`, paths stripped) are the runner's own reports.

## The recording

`media/pr1160-macos.mp4` and `media/pr1160-macos.gif` live on the proof-media/1160 branch (commit 0292b3569), never here. Recorded at 96f57eaf5; 17 seconds of the part of the screen that holds the app's two windows, trimmed to the app's run: the app starts, the form page opens, the preview opens on the canvas, the zoom buttons run in and out, the Form guide is switched on, a press on the TIN's second group brings the form page to the TIN lit, a press on Item 17 unfolds Part II and lights it, the guide is switched off. The camera's whole file (22 seconds, with the empty desktop after) is beside them as `media/p716-preview-macos-fixes2.mp4`.

## After the proved commit

The commits after 20a2f4a96 on this branch are proof and docs files only.

## Not in the pictures

A 2551Q that carries running HTML (BIR's receipt page on a confirmed return, the "Test send: not filed" strip of a test send) keeps the HTML path, whole, and has no Form guide. No recipe reaches such a return, so no picture shows it. What holds it: the app crate's Rust tests read the three real documents (plain, with a receipt, test send) and `PreviewWindow.test.tsx` covers the hand-over from the canvases to the web view and to the drawn pictures. The same holds for a document with a value outside any cell or a caption outside every page (`sheetdoc.rs` and `print.rs` tests on made sheets).

The Form guide between form pages has no picture either: no recipe makes two form pages. A page opened over another and closed again, a page made before the old one goes, and a sample's preview after its page shows a stored return are held by `focusBridge.test.ts` and `session.test.ts`. A checkbox's own focus is held by `session.test.ts` on a made item: 2551Q has only radios.

## Findings

- The hover outline does not appear after a plain press (only after moving the pointer over the sheet, as in the drag); the press still lights the field on the form page. This matches how the feature is meant to work: the outline follows the pointer, the guide press acts on the form.
- The video recipe's paced holds sum to more wall time than the runner's measured recipe time; the visible sequence in the recording is the real one.
- The p718 recipe starts from the theme setting System on a light desktop: it presses the theme button twice before its dark shots (System, Light, Dark) and once after them. The setting outlives a run, so a run that starts from Light takes its "dark" shots in the light appearance. Read the button's label ("Theme: system, press to change") before a picture run.
- Nothing else: no dead keys, no mis-aimed presses, no missing sheets.
