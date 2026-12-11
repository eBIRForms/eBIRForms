driver: gpui-agent-cli 0.5.0

# Proof of #716 on macOS — the 2551Q print preview on the native canvas

- commit proved: 90f9b6ce6f33404f71c8c63a21977d379e0f78d4 (feat/nsh-print-preview); the BEFORE set is the merge-base with main, b02e339a
- date: 2026-12-11
- machine: Apple Silicon Mac, macOS 26.6.2
- commands: `just e2e macos p718-suite` (once on the merge-base for BEFORE, once on the branch for AFTER), then `just e2e macos p716-suite`, `just e2e macos p716-other-suite`, `just e2e macos p716-video-suite` on the branch. The runner pins the dry-run, test-environment, no-keychain and sign-in-bypass settings; the data is the demo taxpayer only.

## Results

| suite | recipes | result |
|---|---|---|
| p718-suite on the merge-base (BEFORE) | setup-2551q, proof | 2 pass |
| p718-suite on the branch (AFTER) | setup-2551q, proof | 2 pass |
| p716-suite | setup-2551q, toolbar-and-keys, form-guide, outline, info | 5 pass |
| p716-other-suite | setup-other-form, other-form | 2 pass |
| p716-video-suite | setup-2551q-q2, video | 2 pass |

No recipe file needed any change; every suite passed as written on the first run.

## What each picture shows

`macos/before/` — today's HTML preview on the merge-base; `macos/after/` — the same four shots on the branch, now the native canvas. In each name, fit/100 is the zoom, light/dark the appearance.

- `shot-fit-light-explicit.png` / `shot-fit-dark-explicit.png` — the sheet at fit-width zoom.
- `shot-100-light-explicit.png` / `shot-100-dark-explicit.png` — the sheet at 100%.

BEFORE against AFTER, to the eye: the text toolbar ("Fit width / 100%" with the caption "A4 · 2 pages · Folio sheet at 88%", textual Save as PDF and Print buttons) is replaced by the icon toolbar (zoom percentage, fit and magnifier icons on the left; the Form guide switch, info, save and print icons on the right). The canvas sheet is wider at the same window size (fit width 761 px against 747 px in the HTML preview) and its digits sit heavier and more evenly inside their comb boxes, with a typewriter-like weight; the HTML digits are lighter. Barcode, boxes, margins and layout match; dark mode darkens the chrome around the paper-white sheet in both, with the same structure.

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

`media/pr1160-macos.mp4` and `media/pr1160-macos.gif` live on the proof-media/1160 branch, never here. 17 seconds, cropped to the app's two windows: the preview opens on the canvas, the zoom buttons run in and out, the Form guide is switched on, a press on the TIN's second group brings the form page to the TIN lit, a press on Item 17 unfolds Part II and lights it, the guide is switched off.

## Findings

- The hover outline does not appear after a plain press (only after moving the pointer over the sheet, as in the drag); the press still lights the field on the form page. This matches how the feature is meant to work: the outline follows the pointer, the guide press acts on the form.
- The video recipe's paced holds sum to more wall time than the runner's measured recipe time; the visible sequence in the recording is the real one.
- Nothing else: no dead keys, no mis-aimed presses, no missing sheets.
