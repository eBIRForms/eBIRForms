# iOS native print fixes: Simulator proof

Code: `html-removal/ios-print-fixes` at 29e0b3aa (from `html-removal/union-next` 8dac8b73).
Suite: `agent-recipes/e2e/ios-native-print-suite.json`, 33 recipes, run with
`just e2e ios ios-native-print-suite` under `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`.

| Device | Simulator | Result |
|---|---|---|
| iPhone 17 | iOS 26.5 | 33 of 33 passed (`iphone/report.md`) |
| iPad Pro 13-inch (M5) | iOS 26.5 | 33 of 33 passed (`ipad/report.md`) |

Each folder holds:

1. `1-real-print-sheet.png`: Print preview on a real 2551Q return opens the system print sheet.
2. `2-second-preview-sheet.png`: a second preview (0619-E) opened while the first preview's sheet was up. Only
   the second preview's sheet is up, and its handoff matches that preview's final native PDF byte for byte.
3. `3-before-taxpayer-switch.png`: the form page after the other taxpayer was saved and the first one chosen again.
4. `4-after-taxpayer-switch-sheet-down.png`: the sheet is down at once after a taxpayer switch (the host's
   closeAll, the path a lock and a sign-out take too).
5. `5-after-leaving-return-sheet-down.png`: the sheet is down at once after leaving the return for Home.

`iphone/recording-suite.mp4` (18 s) is the iPhone run's recipes from start to end, recorded with
`xcrun simctl io recordVideo`.

The sheets show "No Printer Selected" and "US Letter": the Simulator has no printer, and UIKit asks the
delegate's `printInteractionController:choosePaper:` for A4 only once a printer is chosen.
