driver: gpui-agent-cli 0.5.0

# App Store screenshot proof for PR #901

Recipe PR: https://github.com/eBIRForms/eBIRForms/pull/901
Recipe head: `ae02e599ed01bbf9c4e310587275eaa961c83b77`
Capture app commit: `630316d959a5074b52b4b99ac567ebbffc998a41` (`main` `871bdf34afed7462307bd55f6f1a8fd62825e9c7` plus #873 merged locally only)
Kit pin: `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`; `nsh 0.6.1 (c47f05e)`

Every run used a scratch device store and database, mock sign-in on loopback, invented taxpayer `STORE DEMO TAXPAYER` / invented TIN `111-111-114-00000`, and `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`; mock mode leaves only `BIR_AUTH_BYPASS=0` because sign-in is pinned to loopback. No production sign-in, relay, BIR submission, real TIN, or sign-in code is present.

| device | run | result | pixels |
|---|---|---|---|
| iPhone 18 Pro Max simulator, iOS 27.0 | `iphone` | 7/7 pass | 1320x2868 portrait |
| iPad 13-inch simulator, iOS 27.0 | `ipad-portrait` | 7/7 pass | 2064x2752 portrait |
| iPad 13-inch simulator, iOS 27.0 | `ipad-landscape` | 7/7 pass | 2752x2064 landscape |

Screens in each folder: sign-in, a 2551Q being filled, totals, print preview, home after the print-preparation note is gone, form library, taxpayer profile, settings. The iPad landscape folder keeps the same run's images; `home-landscape.png` is the required landscape home capture.

Visual inspection: no keyboard over content, no transient note in the final home captures, current logo, no clipped text found in the kept screenshots, no sign-in codes. The print preview is dismissed before home with the driver `system back`; exact own-control clicking is driver-blocked by https://github.com/hexuria/nsh-gpui-agent/issues/50.

`iphone/store-capture.gif` is a 9.4 s inline proof clip (1.2 MB); each folder's `store-capture.mp4` is the full capture recording. Reports and receipts have machine-local paths replaced by `<evidence-run>` / `<scratch-device>`.
