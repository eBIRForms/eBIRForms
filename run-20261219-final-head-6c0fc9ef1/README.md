# Android native print suite on html-removal/union-next 6c0fc9ef12

Emulator Pixel 7, Android 15 (API 35) arm64; 2026-12-19 03:01-03:25 UTC. Dev-host app built from 6c0fc9ef12
(app 6c0fc9ef, nsh c88038ba). Local mock account server with the project's synthetic fixtures only; no real account,
nothing sent to the production relay.

`android-native-print-suite`: **13 of 13 pass** (`report.md`, `report.json`, one receipt per recipe in `recipes/`).

| # | recipe | what it shows |
|---|---|---|
| 1 | sign-in-mock-fresh | sign-in on a fresh device against the mock account server |
| 2 | setup-2307 | a 2307 return is set up for printing |
| 3 | android-native-print-open | Print on the form opens the system print preview through the app's print adapter |
| 4 | android-native-print-shown-cancel | the preview is up; cancelling it |
| 5 | android-native-print-cancel-ended | cancel ends the preview |
| 6 | android-native-print-cancel-not-shown | the app no longer reports a preview after cancel |
| 7 | android-native-print-open-again | Print opens the preview again after a cancel |
| 8 | android-native-print-shown-again | the second preview is up |
| 9 | android-native-print-replace | a second print request while a preview is up |
| 10 | android-native-print-replaced | the second request's preview replaces the first |
| 11 | android-native-print-one-shown-leave | exactly one preview is up; leaving the return |
| 12 | android-native-print-leave-ended | leaving the return ends the preview |
| 13 | android-native-print-leave-not-shown | the app no longer reports a preview after leaving |

Pictures (`pictures/`, frames from the recordings): the preview being prepared, the system print preview, Print
again after a cancel, the replacing request's preview with the form drawn, and the home screen after leaving the
return. Window-plane recipes keep a `recording.mp4`; data-plane recipes drive no screen and have none.

The runner's own still at the native preview step was not captured on this run (the recipe passed; the recordings
show the preview). No FATAL or ANR in the app log.

Home, Recents and the screen lock over the preview are proved separately with adb on the release build
(run-20261219-a1c-release-gate) and on the dev build (run-20261219-a1c-final).
