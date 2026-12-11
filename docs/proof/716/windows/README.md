driver: gpui-agent-cli 0.5.0

# Proof of #716 on Windows — the 2551Q print preview on the native canvas

- commit proved: f34a984326c028873f5fce326b3763d85bd0149e (feat/nsh-print-preview) for everything below. The BEFORE set is main at b02e339a.
- date: 2026-12-11
- system: Windows on x64, one screen of 1600 x 1200 at 96 dpi (scale 100%)
- commands: `just e2e check <suite>` and `just e2e windows <suite>` for p718-suite (once on main for BEFORE), p716-suite and p716-other-suite. The runner pins the dry-run, test-environment, no-keychain and sign-in-bypass settings; the data is the demo taxpayer only.
- the other systems: macOS in `../README.md`, Linux in `../linux/README.md`.

## Results

| what | result |
|---|---|
| `just e2e check`, the three suites | 0 problems each |
| p718-suite on main (BEFORE) | setup-2551q, proof: 2 pass |
| p718-suite | setup-2551q, proof: 2 pass |
| p716-suite | setup-2551q, toolbar-and-keys, form-guide, outline, info: 5 pass |
| p716-other-suite | setup-other-form, other-form: 2 pass |
| Rust, the app crate | `cargo test --manifest-path nsh/Cargo.toml --no-fail-fast`: 206 pass, 0 fail, 2 ignored |
| type check and build | `nsh check -v` passes; `nsh build` passes and prints no warning |
| headless | `PreviewWindow.test.tsx` 17 of 17, `print.test.tsx` 7 of 7, `focusBridge.test.ts` 4 of 4, `titles.test.ts` 12 of 12, `controller.test.ts` 23 of 23, `session.test.ts` 29 of 29 |

The recipes ran as committed. Two runs were repeated, for the reasons under Findings: p718-suite after the main window was set wide, and p716-suite after the app was given the focus. The pictures and receipts here are the passing runs'.

## What each picture shows

The preview window is 940 x 1100, the main window 766 x 583.

`before/` — today's preview on main, where Windows shows the sheet as pictures the app draws from the HTML page:

- `fit-light.png`, `100-light.png` — the text toolbar ("Fit width / 100%", the caption "A4 · 2 pages · Folio sheet at 88%", Save as PDF and Print in words) and the sheet at fit width and at 100%.

`p718/` — the same recipe on the branch, now the native canvas:

- `shot-fit-light-explicit.png`, `shot-100-light-explicit.png` — the icon toolbar and the sheet at fit width and at 100%. The sheet's text is set in Arial and Times New Roman.
- `shot-fit-dark-explicit.png`, `shot-100-dark-explicit.png` — the dark appearance: the toolbar and the desk are dark, the paper stays white.

`p716/` — the toolbar, the keys and the Form guide:

- `shot-fit/100/120/80-explicit.png` — fit, 100%, 120% and 80% by the toolbar's buttons.
- `shot-key-fit/100/120/80-explicit.png` — the same four states by the preview's keys (ctrl-shift-0, ctrl-0, ctrl-=, ctrl--), fired as keybinding steps.
- `shot-off-explicit.png` — a press on Item 17's amount boxes with the Form guide off: nothing lights.
- `shot-on-explicit.png` — the Form guide switched on (blue switch, top right).
- `shot-form-explicit.png` — the form page after the same press with the guide on: Part II · Total Tax Payable has unfolded and Item 17 is lit.
- `shot-preview-explicit.png`, `shot-tin-preview-explicit.png` — the preview at those moments. They are the same bytes as `shot-on-explicit.png`: the lit item shows on the form page, not in the preview.
- `shot-tin-form-explicit.png` — a press on the TIN's second group: the form page shows Item 6 lit.
- `shot-outline-explicit.png` — after a drag inside the sheet, the blue outline around Item 17's amount boxes.
- `shot-info-explicit.png` — the info popover: sheet facts, "Showing at 100%", and the shortcuts with Ctrl.

`p716-other/` — another form (1701Q), which keeps today's drawn pictures; the toolbar has no Form guide switch:

- `shot-fit/100/110-explicit.png` — fit width, 100% and 110%.
- `shot-fit-info-explicit.png` — Fit width with the info popover open: "Showing at 114%", what the pictures are fitted at in this window.
- `shot-fit-in-explicit.png` — one press of zoom in from Fit width: "Showing at 115%".
- `shot-fit-out-explicit.png` — Fit width again, then one press of zoom out: "Showing at 110%". The recipe waits for each of the two lines by its words.

The receipts beside the pictures are the runner's own reports, home paths stripped.

## The recording

`media/pr1160-windows.mp4` and `media/pr1160-windows.gif` live on the proof-media/1160 branch, never here. It is a camera on the test machine's screen, recorded at cd2d8dafb, before the review's changes: 2 minutes 13 seconds of the toolbar, the keys and the Form guide. `compare.md` sets the camera's frames against the driver's pictures of that run.

## Findings

- The sheet's text. The kit's canvas lays text out with the system's font collection on Windows, so the canvas names Arial and Times New Roman there, which the sheet's own faces (Arimo, Tinos) are metric-compatible with: places and widths hold, the letter shapes are Arial's. Upstream: longbridge/nsh#5624.
- The keys. The key op of gpui-agent 0.5.0 cannot give the preview native focus on Windows, where only a text input takes it. The suite runs the toolbar recipe's keybinding variant here (`p716-toolbar-keybindings.json`); the four chords resolved from the app's live keybinding catalog.
- A keybinding step needs the app to be the window the system has in front. One p716-suite run began while another window had the focus and stopped at `key-100`: "keybinding_unavailable: app not focused (a focused-scope binding needs the OS-focused window; pass activate=true / --activate to bring it to front first)". The same run, repeated as committed, passed 5 of 5.
- The p718 recipe presses the title bar's theme button, which the wide layout has and the phone layout (a main window under 600 points wide) has not. The test machine's stored size for the main window was 584 x 492 when this job began, and that run stopped at `theme1`: "target_gone: tb-theme", after its two light pictures. The driver's viewport op set the window to 850 x 625, and the suite passed 2 of 2 as committed. A picture run on Windows should set the main window's size first.
- The p718 recipe's dark pictures depend on the theme setting it starts from (#1174). This run started from "System", checked through the driver, and its four pictures are four different pictures, the dark two in the dark appearance.
