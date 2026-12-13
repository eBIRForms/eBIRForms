driver: gpui-agent-cli 0.5.0

# Proof of #716 on Linux — the 2551Q print preview on the native canvas

- commit proved: 0a786087d068b9d067e05443fd4c73ceea8b71de for the three recipe suites. The Rust tests ran at 38c2153a1 and the headless and real-window tests at e1566db7c, two of its ancestors: e1566db7c changes no Rust, and 0a786087d changes only recipe files.
- date: 2026-12-11
- system: the repository's Ubuntu 24.04 build image on an Ubuntu 22.04 host, each run under `dbus-run-session`
- commands: `just e2e check <suite>` and `just e2e linux <suite>` for p718-suite, p716-suite and p716-other-suite. The real-window shot tests ran as `nsh test shots/<name>.test.tsx --target linux` (`just nsh-shots` is a macOS recipe). The runner pins the dry-run, test-environment, no-keychain and sign-in-bypass settings; the data is the demo taxpayer only.

## Results

| what | result |
|---|---|
| `just e2e check`, the three suites | 0 problems each |
| p718-suite | setup-2551q, proof: 2 pass |
| p716-suite | setup-2551q, toolbar-and-keys, form-guide, outline, info: 5 pass |
| p716-other-suite | setup-other-form, other-form: 2 pass |
| Rust, the app crate | `only_a_form_the_canvases_draw_is_parsed_for_them` passes; the `sheetdoc` tests: 5 pass, 1 ignored |
| headless | `PreviewWindow.test.tsx` 14 of 14, `print.test.tsx` 6 of 6, `SheetCanvas.test.ts` 7 of 7; `just nsh-check` clean |
| real windows | `shots/nshhtml.test.tsx` 2 of 2; `shots/print.test.tsx` 2 of 2 with WebKit's sandbox off (see Findings) |

## What each picture shows

The preview window is 940 x 1100, the main window 1412 x 871.

- `p718-fit-light.png`, `p718-100-light.png`, `p718-fit-dark.png`, `p718-100-dark.png` — the 2551Q preview on the canvas at fit width and at 100%, light and dark. The dark appearance darkens the toolbar and the desk around the sheet; the paper stays white.
- `p716-canvas-fit.png`, `p716-canvas-100.png`, `p716-buttons-120.png`, `p716-buttons-80.png` — fit, 100%, 120% and 80% by the toolbar's buttons.
- `p716-keys-fit.png`, `p716-keys-100.png`, `p716-keys-120.png`, `p716-keys-80.png` — the same four states by the preview's keys, fired as keybinding steps. Below the toolbar each is its button picture pixel for pixel (ImageMagick `compare -metric AE`: 0), so every key works.
- `p716-guide-off-press.png` — a press on Item 17's amount boxes with the Form guide off: nothing lights.
- `p716-guide-on.png` — the Form guide switched on (blue switch, top right).
- `p716-guide-click-form.png` — the form page after the same press with the guide on: Part II · Total Tax Payable has unfolded and Item 17 is lit.
- `p716-guide-click-preview.png` — the preview at that moment, with the blue outline around Item 17's amount boxes. Here the driver's press leaves the pointer on the field, so the outline is already up; on macOS it is not.
- `p716-guide-click-tin-form.png`, `p716-guide-click-tin-preview.png` — a press on the TIN's second group: the form page shows Item 6 lit, the preview the outline around the TIN boxes.
- `p716-guide-hover-outline.png` — the outline recipe's picture after its drag inside the sheet: the outline around Item 17's amount boxes, the same bytes as `p716-guide-click-preview.png`.
- `other-form-fit.png`, `other-form-100.png` — another form (1701Q): the preview keeps today's drawn pictures and the toolbar has no Form guide switch. The recipe's third picture (110%) was not copied out of this run.
- `print-wide-light-saved.png`, `print-wide-dark-saved.png` — from `shots/print.test.tsx`: the preview after Save as PDF, the toolbar saying "Saved ebirforms-print-wide-…", the Form guide on.

The pictures are byte-for-byte copies of what the runs wrote; the p718 and p716 ones carry their suite's prefix here (the recipes name them `fit-light.png`, `canvas-fit.png` and so on). The receipts (`receipt-*.json`, home paths stripped) are the runner's own reports.

## Findings

- The key op of gpui-agent 0.5.0 cannot give the preview native focus on Linux, where only a text input takes it: "node 2120 cannot receive native focus" at `key-100`. The suite therefore runs the toolbar recipe's keybinding variant here (`p716-toolbar-keybindings.json`); the four chords (ctrl-0, ctrl-=, ctrl--, ctrl-shift-0) resolved from the app's live keybinding catalog.
- A fault of this branch, found here and fixed: at d8e2d2e27 `shots/print.test.tsx` read "page loads: 2", because the window asked for the drawn pictures and for the canvases' document and counted both. Since 38c2153a1 the window mounts one view of the sheet, and the line reads 1.
- Save as PDF ends the app inside this build container, on main too (#1171). Linux makes the PDF in a WebKitGTK web view of its own; WebKit's sandbox needs user namespaces, and the container refuses them (`unshare --user`: Operation not permitted). With `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1` in the test run's environment only, never in the product, `shots/print.test.tsx` passes both looks to its end: "pdf: 2 pages, 127926 bytes, 248112 drawing, size 595x842, name found".
- In `shots/print.test.tsx` the picture meant to show the main window beside the preview (`…-form-with-preview.png`) comes back as the preview window on Linux. The test asserts nothing on that picture.
- On main the same test stops earlier, at its line 31: it names the preview window by a fixed key, and no window answers to it here. This branch reads the key from the fixture.
