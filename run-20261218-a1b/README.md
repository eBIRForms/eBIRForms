# Android native print: emulator proof, 2026-12-18

- **Head:** html-removal/union-next `09bef3a227` + A1b `576ca1ed1` (html-removal/android-print-return-token) + the replace
  recipe `519adfbb6` (html-removal/android-print-replace-recipe), as a local merge `904845852`.
- **Build:** app `90484585`, NSH `c88038ba`, nsh CLI 0.8.1+hexuria.1, cargo 1.99.0, 2 jobs, niced; RANLIB not set in the
  environment (the justfile's nsh-run-agent supplies it).
- **Device:** Android Emulator, Pixel 7, API 35 google_apis arm64-v8a; `scripts/e2e android android-native-print-suite
  --accounts mock --record`, with BUWIZ_NO_KEYCHAIN=1, EBIR_TEST_ENV=1 and BIR_SFTP_DRY_RUN=1.
- **Result:** 13 of 13 pass.

| # | recipe | plane | result | evidence |
|---|---|---|---|---|
| 1 | sign-in-mock-fresh | window | pass | frames/01-…-12.8.png |
| 2 | setup-2307 | data | pass | frames/02-…-1.2.png |
| 3 | android-native-print-open | window | pass | frames/03-…, spooler/190353, 190357, recordings/03-open.mp4 |
| 4 | android-native-print-shown-cancel | data | pass | (data plane, no frames) |
| 5 | android-native-print-cancel-ended | window | pass | frames/05-…-0.png: the form, unlocked |
| 6 | android-native-print-cancel-not-shown | data | pass | the data plane answers, so the room is not locked |
| 7 | android-native-print-open-again | window | pass | frames/07-…, spooler/190409, 190413, 190415 |
| 8 | android-native-print-shown-again | data | pass | frames/08-…-0.png |
| 9 | android-native-print-replace | data | pass | test.open_print_state with its own key |
| 10 | android-native-print-replaced | window | pass | frames/10-…, spooler/190420, 190422, recordings/10-replaced.mp4 |
| 11 | android-native-print-one-shown-leave | data | pass | |
| 12 | android-native-print-leave-ended | window | pass | |
| 13 | android-native-print-leave-not-shown | data | pass | the data plane answers after leaving, so the room is not locked |

Frames come from the recipes' own recordings; zero-length data-plane recordings have none. `spooler/` holds adb screencaps
taken whenever the system print activity was on top (the agent cannot capture that window).
`lifecycle-events-a1b.txt` is the Android event log for the run: each preview pauses the app once (no stop); the app's own
dismissal on replace (19:04:16.722) and leave (19:04:23.496) resumes it without a lock.

## Manual passes (adb input)

- `manual-printer-picker-a1/` (A1 build `45d9b56d7`): "All printers…" opens SelectPrinterActivity, which is opaque. The
  app is stopped (background) and locks, and the lock's closeAll brings the app forward over the picker, so the person
  lands on "Unlock Buwiz Forms".
- `manual-save-as-pdf-a1b/` (this build): "Save to PDF" opens DocumentsUI PickActivity (opaque). The app is stopped at
  19:16:36.075 and locks; the lock's closeAll brings the app forward and PickActivity and PrintActivity finish, so no PDF
  is saved. See `lifecycle-events-save-as-pdf.txt`. This is followed up as A1c.
- `before-a1b/`: on A1 alone, replacing a shown preview locked the app (the PIN screen at the start of the replaced
  recipe). A1b fixes it.
