# #570 macOS App Store screenshot proof

Fix branch `devin/570-macos-store-shots`, commit `7264ef38dcec2ef642b4acef4ffaba88f60c51f9`, branched from batch commit `1a7af3d994b01287489cc719ba9b7a75c7e8ae6a`. Suite `store-shots-apple`; driver `gpui-agent-cli 0.5.0`; NSH pin `88cc9f247be48ced75e5146843efcff13b8dcb67`; `nsh 0.6.1 (88cc9f2)`; gpui-agent plug pin `262d5753745ca8f054858daf4c09fef4ccc4725a` for targeted second-window capture.

Command for each run: `just store-shots-apple macos --record --out <out>` with `--accounts mock` from the recipe. Both runs used a scratch device/database, the loopback mock account server, invented taxpayer data only, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, and no production relay, real account, store page or submission. The macOS appearance was light for `light/` and dark for `dark/`; it was restored to light afterward.

Both runs passed 7/7 recipes. This VM gives 1x captures: every final capture is **1440x900 px**, an accepted Mac App Store size. `python3 scripts/store_shots_apple_check.py <out>` passes for both evidence folders. The sidebar taxpayer name is fully visible, the bottom pager sits over the reserved blank clearance rather than a field, and the print preview is captured as its own window.

| picture | light pixels | dark pixels | Mac App Store size? | visual check |
|---|---:|---:|---|---|
| sign-in | [1440x900](light/shot-signin.png) | [1440x900](dark/shot-signin.png) | yes | current logo; clean in both appearances |
| 2551Q being filled | [1440x900](light/shot-form-filled.png) | [1440x900](dark/shot-form-filled.png) | yes | sidebar taxpayer name visible; pager over blank clearance, not a field |
| 2551Q totals | [1440x900](light/shot-totals.png) | [1440x900](dark/shot-totals.png) | yes | sidebar taxpayer name visible; pager over blank clearance, not a field |
| print preview | [1440x900](light/shot-print.png) | [1440x900](dark/shot-print.png) | yes | real print-preview window, not the main window |
| home | [1440x900](light/shot-home.png) | [1440x900](dark/shot-home.png) | yes | sidebar taxpayer name visible |
| form library | [1440x900](light/shot-library.png) | [1440x900](dark/shot-library.png) | yes | sidebar taxpayer name visible |
| profile | [1440x900](light/shot-profile.png) | [1440x900](dark/shot-profile.png) | yes | sidebar taxpayer name visible |
| settings | [1440x900](light/shot-settings.png) | [1440x900](dark/shot-settings.png) | yes | sidebar taxpayer name visible |

Contact sheet (light rows first, dark rows second; each row: sign-in, form, totals, print preview, home, form library, profile, settings): [contact-sheet.png](contact-sheet.png).

Pager person-visible before/after (left: the former capture with the pager over Item 17; right: the fixed bottom clearance): [pager-before-after.png](pager-before-after.png).

Reports: [light](light/report.md), [dark](dark/report.md).
