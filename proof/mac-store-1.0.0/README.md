driver: gpui-agent-cli 0.5.0

# eBIRForms Mac App Store 1.0.0 proof

App commit: `b02e339ac299c7249bc53f218778987414ebd013` (main after #1143). Target: macOS. Accounts: loopback mock only. No production relay, production account server, real BIR traffic, real TIN, or owner data. `BIR_SFTP_LIVE` was never set.

Mock-account mode refuses `BIR_AUTH_BYPASS=1`, so these runs used the runner-required `BIR_AUTH_BYPASS=0` with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`.

## Screenshots

Command run: `python3 scripts/store_shots_apple_run.py macos` (the repo's `just e2e macos store-shots-apple --accounts mock` path). Result: 8 pass, 5 skipped desktop-inapplicable orientation/phone variants; see `evidence/store-shots-runner-report.md`.

This VM's backing scale is 1, so the captured opaque 1440x900 PNGs were resized with `sips` to the required 2880x1800. `scripts/store_shots_apple_check.py proof/mac-store-1.0.0/screenshots` validates every file as 2880x1800, bit depth 8, colour type 2, no transparency.

- `screenshots/sign-in.png` — first run / sign-in
- `screenshots/home.png` — home
- `screenshots/form-library.png` — form library
- `screenshots/form-filled.png` — 2551Q being filled
- `screenshots/totals.png` — totals
- `screenshots/print-preview.png` — print preview
- `screenshots/profile.png` — tax profile
- `screenshots/settings.png` — settings

Store-shot taxpayer: invented `Sampaguita Trading (Sample)`, TIN `11111111400000`.

## Video

`mac-store-1.0.0-demo.mp4`: 37.8 seconds. The recorded `video-suite` passed all 7 recipes: mock sign-in, PIN setup, invented taxpayer `Juana Santos (Sample)`, 2551Q, typed amount, Check, print preview. See `evidence/video-runner-report.md`.

## Menu proof

`gpui-agent-cli 0.5.0` cannot visually open or read the macOS menu bar. For catalogued menu shortcuts it instead fires the installed `NSMenu` item through AppKit's `performActionForItemAtIndex`, the menu-item action path a click takes; it is not OS HID. The live catalog is `evidence/menu-keybindings.json`.

The menu suite passed all 9 recipes; see `evidence/menu-runner-report.md`. Because menu action ids are runtime-generated, the exact catalogued ids were read from the live app during the run and written into the proof recipes before those recipes executed. The ids in these files are evidence of this run, not stable reusable ids.

| menu item | result |
|---|---|
| eBIRForms > Settings… | PASS: Settings appeared (`menu-settings`) |
| eBIRForms > Quit eBIRForms | PASS: connection closed; runner relaunched the same scratch device and the owner PIN unlocked it (`menu-quit`) |
| File > New Return… | PASS: New Return dialog opened and cancelled (`menu-file`) |
| View > Command Palette… | PASS: command palette opened (`menu-view`) |
| View > Toggle Sidebar | PASS: sidebar hid, then returned on the second menu action (`menu-view`) |
| eBIRForms > About eBIRForms | NOT TESTABLE with this driver: About has no shortcut, so gpui-agent does not catalogue it |
| Edit menu | NOT TESTABLE: role items all catalogue as `menu.Edit/#0` |
| Window menu | NOT TESTABLE: minimize is a tag-0 role item; Bring All to Front has no shortcut |
| Help menu | NOT TESTABLE: its macOS items have no shortcuts |
| Profiles menu | NOT TESTABLE: its items have no shortcuts |

No menu item was observed dead. The untested rows are driver limitations, not app failures.

Relevant app code: menu model `nsh/shell/desktop/menu_model.ts:323-435`; actions `nsh/shell/desktop/actions.ts:239-299`; installed application menu `nsh/shell/desktop/Desktop.tsx:209-215`; About dialog `nsh/shell/desktop/Desktop.tsx:55-74`. In pinned gpui-agent, shortcutless menu actions are skipped (`semantic_dev_surface.rs:491-494`); menu actions are performed through `NSMenu.performActionForItemAtIndex` (`strict.rs:160-184`, `strict.rs:294-300`).

## Contents

- `screenshots/`: eight opaque 2880x1800 PNGs
- `mac-store-1.0.0-demo.mp4`: annotated 37.8 second demo
- `recipes/`: video, menu, and copied store-shot recipes used for the proof
- `report.json`, `report.md`: consolidated machine and human reports
- `evidence/`: runner reports and the live menu keybinding catalog
