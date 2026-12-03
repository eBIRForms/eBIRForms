# App Store screenshot evidence for PR #901 at 428e41c

Recipe PR: https://github.com/eBIRForms/eBIRForms/pull/901
Capture app commit: `428e41c593a9e9d6a36e3c80210ec2366e999e9d` (the simulator captures were taken at `7b900d71fce995f1732c2f1cd8e8cb3091f56a8d`; `428e41c` changes only the desktop recipe JSON)
Kit pin: `88cc9f247be48ced75e5146843efcff13b8dcb67`; `nsh 0.6.1 (88cc9f2)`; driver `gpui-agent-cli 0.5.0`
Suite: `store-shots-apple` (iPhone and iPad use the phone layout)

Every run used a scratch device store and database, mock sign-in on loopback, invented taxpayer `STORE DEMO TAXPAYER` / invented TIN `111-111-114-00000`, and `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`; simulator runs used the matching `SIMCTL_CHILD_*` variables. Mock mode leaves `BIR_AUTH_BYPASS` absent because sign-in is pinned to loopback and the account gate must be exercised. No production sign-in, relay, BIR submission, real TIN, or sign-in code is present.

| device | run | result | pixels |
|---|---|---|---|
| iPhone 17 Pro Max simulator, iOS 27.0 | `iphone` | 7/7 pass; capture 17,148 ms | 1320x2868 portrait |
| iPad Pro 13-inch (M5) simulator, iOS 27.0 | `ipad-portrait` | 7/7 pass; capture 16,950 ms | 2064x2752 portrait |
| iPad Pro 13-inch (M5) simulator, iOS 27.0 | `ipad-landscape` | 7/7 pass; capture 17,127 ms | 2752x2064 landscape |
| macOS desktop run 1 | `macos/run1` | 7/7 pass; capture 6,975 ms | desktop screenshot set |
| macOS desktop run 2 | `macos/run2` | 7/7 pass; capture 6,966 ms | desktop screenshot set |

Screens in each mobile folder: sign-in, a 2551Q being filled, totals, print preview, home after the print-preparation note is gone, form library, taxpayer profile, and settings. `iphone/store-capture.gif` and the iPad GIFs are inline proof clips; each mobile folder's `store-capture.mp4` is the full capture recording. Reports and receipts have machine-local paths replaced by `<evidence-run>` / `<scratch-device>` / `<job>`.

`before-630316d` preserves key screenshots from the previous proof-media evidence commit `5af5795c92d9c8af10516623c5c4363bd51d25d6` so the updated evidence comment can show before/after comparisons without depending on overwritten branch paths.

macOS validation: the corrected desktop recipe passed twice. It now uses desktop chrome ids (`nav-home`, `nav-library`, `sb-search`, `account-row`, `menu-account`). The runner has no desktop recorder; `macos/macos-store-shots-two-runs.mp4` is an external annotated screen recording of both passing runs.

Visual inspection: no keyboard over content, no transient note in the final home captures, current logo, no clipped text found in the kept screenshots, and no sign-in codes. The print preview is dismissed before home with the driver `system back`; exact own-control clicking is driver-blocked by https://github.com/hexuria/nsh-gpui-agent/issues/50.
