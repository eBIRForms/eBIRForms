# #570 macOS App Store screenshot proof

Batch branch `test/linux-windows/batch-941-991-980-911-972-1047-1026-1039-940-901-1048-1049-1051`, app commit `1a7af3d994b01287489cc719ba9b7a75c7e8ae6a`. Suite `store-shots-apple`; driver `gpui-agent-cli 0.5.0`; NSH pin `88cc9f247be48ced75e5146843efcff13b8dcb67`; `nsh 0.6.1 (88cc9f2)`.

Command for each run: `just store-shots-apple macos --record --out <out>` with `--accounts mock` from the recipe. Both runs used a scratch device/database, the loopback mock account server, invented taxpayer data only, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, and no production relay, real account, store page or submission. The macOS appearance was light for `light/` and dark for `dark/`; it was restored to light afterward.

Both runs passed 7/7 recipes. Every final capture is **1200x800 px**, which is not one of the Mac App Store sizes named for this proof (1280x800, 1440x900, 2560x1600, 2880x1800). The macOS desktop capture recipe has no print-preview shot.

| picture | light pixels | dark pixels | Mac App Store size? | visual check |
|---|---:|---:|---|---|
| sign-in | [1200x800](light/shot-signin.png) | [1200x800](dark/shot-signin.png) | no | current logo; clean in both appearances |
| 2551Q being filled | [1200x800](light/shot-form-filled.png) | [1200x800](dark/shot-form-filled.png) | no | persistent bottom pager covers lower fields; sidebar taxpayer name is ellipsized |
| 2551Q totals | [1200x800](light/shot-totals.png) | [1200x800](dark/shot-totals.png) | no | persistent bottom pager covers lower fields; sidebar taxpayer name is ellipsized |
| home | [1200x800](light/shot-home.png) | [1200x800](dark/shot-home.png) | no | content continues below the viewport; sidebar taxpayer name is ellipsized |
| form library | [1200x800](light/shot-library.png) | [1200x800](dark/shot-library.png) | no | otherwise clean; sidebar taxpayer name is ellipsized |
| profile | [1200x800](light/shot-profile.png) | [1200x800](dark/shot-profile.png) | no | bottom warning begins at the viewport edge; sidebar taxpayer name is ellipsized |
| settings | [1200x800](light/shot-settings.png) | [1200x800](dark/shot-settings.png) | no | otherwise clean; sidebar taxpayer name is ellipsized |
| print preview | absent | absent | no picture | `store-capture-desktop.json` captures no print preview step |

Reports: [light](light/report.md), [dark](dark/report.md).
