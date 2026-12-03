# #570 macOS App Store screenshot proof

Fix branch `devin/570-macos-store-shots`, commit `db283759c556ff528e904211ba28616b3f0a78f9`. Suite `store-shots-apple`; driver `gpui-agent-cli 0.5.0`; NSH pin `88cc9f247be48ced75e5146843efcff13b8dcb67`; `nsh 0.6.1 (88cc9f2)`; gpui-agent plug pin `8e0968ae5f66615e90816e860a7dbb49f082c75e` (main's pin).

Command for each run: `just store-shots-apple macos --out <out>` with `--accounts mock` from the recipe. Both runs used a scratch device/database, the loopback mock account server, invented taxpayer data only, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, and no production relay, real account, store page or submission. The macOS appearance was light for `light/` and dark for `dark/`; it was restored to light afterward.

Both runs passed 7/7 recipes. This VM gives 1x captures: every final capture is **1440x900 px**, an accepted Mac App Store size. `python3 scripts/store_shots_apple_check.py <out>` passes for both evidence folders. The sidebar taxpayer name is fully visible and the bottom pager sits over the reserved blank clearance rather than a field.

**Known blocker in this run:** main's plug pin `8e0968ae5f66615e90816e860a7dbb49f082c75e` accepts a screenshot target but does not dispatch it to the targeted-window capture backend, so `light/shot-print.png` and `dark/shot-print.png` are the main form window, not the real print-preview window. They are kept as evidence of the blocker, not as valid print-preview Store captures. The required plug feature is the pin-4 dispatch of a screenshot target through `window_screenshot(window)`.

| picture | light pixels | dark pixels | Mac App Store size? | visual check |
|---|---:|---:|---|---|
| sign-in | [1440x900](light/shot-signin.png) | [1440x900](dark/shot-signin.png) | yes | current logo; clean in both appearances |
| 2551Q being filled | [1440x900](light/shot-form-filled.png) | [1440x900](dark/shot-form-filled.png) | yes | sidebar taxpayer name visible; pager over blank clearance, not a field |
| 2551Q totals | [1440x900](light/shot-totals.png) | [1440x900](dark/shot-totals.png) | yes | sidebar taxpayer name visible; pager over blank clearance, not a field |
| print preview | [1440x900](light/shot-print.png) | [1440x900](dark/shot-print.png) | size yes, content no | **invalid as print preview: main form window because main's plug pin lacks targeted-window screenshot dispatch** |
| home | [1440x900](light/shot-home.png) | [1440x900](dark/shot-home.png) | yes | sidebar taxpayer name visible |
| form library | [1440x900](light/shot-library.png) | [1440x900](dark/shot-library.png) | yes | sidebar taxpayer name visible |
| profile | [1440x900](light/shot-profile.png) | [1440x900](dark/shot-profile.png) | yes | sidebar taxpayer name visible |
| settings | [1440x900](light/shot-settings.png) | [1440x900](dark/shot-settings.png) | yes | sidebar taxpayer name visible |

Contact sheet (light rows first, dark rows second; each row: sign-in, form, totals, print preview, home, form library, profile, settings): [contact-sheet.png](contact-sheet.png).

Pager person-visible before/after (left: the former capture with the pager over Item 17; right: the fixed bottom clearance): [pager-before-after.png](pager-before-after.png).

Reports: [light](light/report.md), [dark](dark/report.md).
