# eBIRForms Mac App Store 1.0.0 proof report

- App: `b02e339ac299c7249bc53f218778987414ebd013`
- Driver: `gpui-agent-cli 0.5.0`
- Target: macOS
- Accounts/data: loopback mock accounts; invented taxpayers only (`Juana Santos (Sample)` in the video, `Sampaguita Trading (Sample)` in the store shots); no real TIN or owner data
- Safety: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` never set. Mock mode required `BIR_AUTH_BYPASS=0` and refuses `BIR_AUTH_BYPASS=1`.
- Production: no production relay, production account server, or real BIR traffic

## Results

| area | result |
|---|---|
| Store screenshots | PASS — 8 opaque RGB PNGs, each 2880x1800 |
| Video flow | PASS — `video-suite` 7/7; MP4 duration 37.8 s |
| Menu action proof | PASS for File/View/Settings/Quit rows below — `menu-suite` 9/9 |

## Screenshot files

All are opaque 2880x1800 PNGs. The VM backing scale is 1, so opaque 1440x900 captures were resized with `sips`; the repo checker validates dimensions, bit depth, colour type and no transparency.

| file | scene |
|---|---|
| `screenshots/sign-in.png` | first run / sign-in |
| `screenshots/home.png` | home |
| `screenshots/form-library.png` | form library |
| `screenshots/form-filled.png` | 2551Q being filled |
| `screenshots/totals.png` | totals |
| `screenshots/print-preview.png` | print preview |
| `screenshots/profile.png` | tax profile |
| `screenshots/settings.png` | settings |

## Menu results per item

`gpui-agent-cli 0.5.0` cannot visually open/read the macOS menu bar. Catalogued menu shortcut actions were fired through the installed `NSMenu` by AppKit `performActionForItemAtIndex`, not OS HID.

| menu item | result |
|---|---|
| eBIRForms > Settings… | PASS — Settings appeared |
| eBIRForms > Quit eBIRForms | PASS — app connection closed, runner relaunched same scratch device, owner PIN unlocked it |
| File > New Return… | PASS — New Return dialog opened and cancelled |
| View > Command Palette… | PASS — command palette opened |
| View > Toggle Sidebar | PASS — sidebar hid and returned |
| eBIRForms > About eBIRForms | NOT TESTABLE — no shortcut, so the pinned driver does not catalogue it |
| Edit menu | NOT TESTABLE — role items all catalogue as `menu.Edit/#0` |
| Window menu | NOT TESTABLE — minimize is a tag-0 role item; Bring All to Front has no shortcut |
| Help menu | NOT TESTABLE — no shortcut-bearing items on macOS |
| Profiles menu | NOT TESTABLE — no shortcut-bearing items |

No menu item was observed dead. The untested rows are driver limitations, not app failures.

## Evidence files

- `evidence/store-shots-runner-report.md/json` — store-shot run: 8 pass, 5 desktop-inapplicable skips
- `evidence/video-runner-report.md/json` — recorded flow: 7 pass
- `evidence/menu-runner-report.md/json` — menu proof: 9 pass
- `evidence/menu-keybindings.json` — live menu shortcut catalog
- `recipes/` — proof recipes, including copied store-shot inputs
- `report.json` — machine-readable consolidated report with hashes
