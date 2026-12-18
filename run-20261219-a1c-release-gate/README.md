# Android native print: release-flavour gate on e3d4a9a3d

Emulator Pixel 7, API 35 arm64; 2026-12-18 20:30-20:34 UTC (event times are the emulator's local time, UTC+8).
adb-driven through the launcher and Recents. Signed in to the local mock account server with the project's synthetic
fixtures only (example.com account, mock code, synthetic test PIN and test TIN); never a real account, nothing sent to
the production relay.

## The gate APK (test build only, deleted after the gate)

`nsh package --target android --format apk --abi arm64-v8a --id com.buwiz.ebirforms` of html-removal/android-print-save-pdf
e3d4a9a3d: release profile, bundled JS, no dev server, debug-key signed, carrying these build-time settings:

- `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true`, `BUWIZ_ANDROID_DEV=1` (the mock account server's test trust needs both);
- `BUWIZ_ANDROID_DEV_ENV`: `EBIR_TEST_ENV=1`, `BUWIZ_NO_KEYCHAIN=1`, `BIR_SFTP_DRY_RUN=1`,
  `BUWIZ_SERVER_URL` / `BUWIZ_ACCOUNT_URL=http://127.0.0.1:3008` (the local mock account server),
  `BIR_DEVICE_DIR` / `BIR_DATABASE_PATH` (the app's own engine data folder: mock sign-in runs in rooms mode),
  `BIR_ANDROID_CAPTURES=1` (screenshots for this evidence; without it the app's windows are FLAG_SECURE).

The store build (`just play-bundle`) carries none of these: it unsets them and its bundle check refuses a library with
the development list compiled in.

## Steps

1. `01-release-preview.png`: the 2307 print preview (the spooler's PrintActivity over the app).
2. Home from the preview: `events-01-home.txt` (onStop 22.885, finish-and-remove-task 22.937, task removed 22.970);
   the app has 0 tasks in Recents; `02-recents-after-home.png` "No recent items".
3. Launcher: `03-launcher-unlock.png` "Unlock Buwiz Forms" in a new task (`events-02-relaunch.txt`); unlock:
   `04-unlocked.png`.
4. Open the form and preview again: `05-form-open.png`, `06-preview-again.png`.
5. Save as PDF once: `07-save-picker.png`, then Save: the spooler finishes its own PrintActivity, job completed,
   `09-saved.pdf` (43,633 bytes, 1 page), `08-after-save.png` "Unlock Buwiz Forms" (`events-03-save-as-pdf.txt`).
6. Screen off over the preview: `events-04-screen-off.txt` (onStop 23.282, finish-and-remove-task 23.422, task removed
   23.500); after wake 0 tasks of the app, `10-after-screen-off.png`; launcher: `11-launcher-unlock-after-screen-off.png`.

No FATAL or ANR from the app or the spooler.
