# Desktop click caret — Linux rig proof (B1c)

Kit branch `fix/otp-input-desktop-click`, exact tested head `97db81be5494cfb1c63a67f3c1a6bacaf4c6b7f4`
(parent `07313d52f622e5f5d18ab244a42532d8c6b82b8f`). The app was hexuria/buwiz-forms main
`608d51bfe19336607e4469a70df2a3c7b1f07436`.

**Build line:** `nsh -V` = `0.6.1 (97db81b)` · cargo `1.99.0 (5f94df478 2026-08-27)` · fresh target folder
(sanitized here as `<fresh-target>`) · Ubuntu 24.04 `buwiz-nsh-2404` Docker image on an Ubuntu 22.04 host ·
mock account server only on loopback `localhost:3008` · scratch database ·
`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`.
`GSK_RENDERER=cairo` was needed because this VNC/nested X display otherwise produced a transparent GTK window;
the input path under test was unchanged.

## What is here

- `desktopclick-cases.mp4` — one take in the real app’s New tax profile TIN cells, driven by real OS mouse/keyboard input.
- `rig-transcript.txt` — exact head, environment, geometry, inputs, observed values and PASS/FAIL.
- `window-context.png` — the real window and field context.
- `selection-before-click.png`, `double-click-selection.png`, `drag-held-selection.png` — selections drawn on the cells; the drag image was captured while the mouse button was still held.
- `field-final.png` — final keyboard-matrix state (`153`).

## Results

All PASS. Real clicks: click after digit 2 + Backspace → `13`; click before digit 1 + type 9 → `9123`;
click inside the selected digit 3 collapses to the nearest edge and typing gives `1293`; double-click selects the run
(type 7 → `7`, Ctrl-X → empty); drag edge2→edge0 selects digits 1–2 (type 9 → `93`). Keyboard matrix unchanged:
cut first/middle/last → `23`/`13`/`12`, select-all delete → empty, bare Backspace → `12`, type over middle → `153`.
