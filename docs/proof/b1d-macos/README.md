# Desktop click caret — macOS rig proof (B1d)

Kit sibling detached at `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` (hexuria/nsh), which contains
`6f2afaa8e` ("otp input: Paste kept on the phones, a long press selects the code on Android, desktop
clicks place the caret") — the commit under test. The app was hexuria/buwiz-forms
`e7b3b7ac907df4bb4ef1c237dc0e12233e8ddac4` (branch `try/b1d-macos-check`, exact base of
`origin/kit/pin-buwiz-next`). The Linux fallback pin `97db81be` is superseded: `c47f05ef` is the
current `origin/buwiz-next` the app pins.

**Build line:** `nsh -V` = `0.6.1 (c47f05e)` · cargo `1.99.0 (5f94df478 2026-08-27)` · build folder
`/Users/devin/BuwizNsh/target-b1d` (nothing else writes it) · macOS on arm64, real window on a
1600x1200 display · scratch database `~/BuwizNsh/agents/b1d-macos-proof.db` ·
`BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1` · nothing reached the
network, no Queue/Send/Submit.

**Input method:** every case input was real OS input — CoreGraphics CGEvent posted to
`kCGHIDEventTap` from python3 ctypes (mouse down/up/move/drag, key down/up with explicit
CGEventFlags), exactly as the hardware path delivers them. gpui-agent-cli 0.5.0 was used only for
the semantic tree, geometry and field readbacks, never for a case input.

**Platform modifier:** on macOS the editing modifier is Command, not Ctrl. `ctrl+a`/`ctrl+x` were
tried first and are no-ops in this field (as in native macOS text fields); the runs below use
`cmd+a`/`cmd+x`, the platform equivalent of Linux's `ctrl+a`/`ctrl+x`. The matrix results match
Linux exactly.

## What is here

- `desktopclick-cases.mp4` — one take (71 s) in the real app's New tax profile TIN cells, driven by real OS mouse/keyboard input.
- `rig-transcript.txt` — exact heads, environment, geometry, inputs, observed values and PASS/FAIL.
- `window-context.png` — the real window and field context.
- `selection-before-click.png`, `double-click-selection.png`, `drag-held-selection.png` — selections drawn on the cells; the drag image was captured while the mouse button was still held.
- `field-final.png` — final keyboard-matrix state (`153`).

## Results

All PASS. Real clicks: click after digit 2 + Backspace → `13` YES/PASS; click before digit 1 + type 9 → `9123` YES/PASS;
click inside the selected digit 3 collapses to the nearest edge and typing gives `1293` YES/PASS; double-click selects the run
(type 7 → `7` YES/PASS, cmd+x → empty YES/PASS); drag edge2→edge0 selects digits 1–2 (type 9 → `93`) YES/PASS. Keyboard matrix unchanged:
cut first/middle/last → `23`/`13`/`12` YES/PASS, select-all delete → empty YES/PASS, bare Backspace → `12` YES/PASS, type over middle → `153` YES/PASS.
