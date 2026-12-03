# #531 phone background-lock proof

Mock-account mode only; invented account and PIN.

- `iphone-lock-after-background.png`: after the iPhone app goes to the background it returns locked.
- `iphone-switcher-logo-cover.png`: the iPhone app switcher shows only the logo cover, not filing data.

The macOS screen-lock implementation is covered by `nsh/src/desktop.rs` test `a_screen_lock_or_unlock_notice_counts_as_a_lock_event` and `nsh/shell/lockEvents.test.ts` test `the first screen-lock count is only the baseline; a later change locks`.
- `macos-screen-lock-injection-cloud-gate.png`: posting a synthetic distributed `com.apple.screenIsLocked` notice changed the unlocked Home surface to a locked surface, proving the notice is heard, but the visible end state is again the cloud sign-in gate rather than the owner lock page.

## Merged-head runtime check (b6d73142, 2026-12-02)

`merged-head-screenlock-pass.png` is the owner PIN lock page after posting only a synthetic distributed `com.apple.screenIsLocked` notification to an unlocked Home window; no real screen lock, system password or production service was used. `gate-start` was absent in the agent snapshot. Because the pure empty-device sign-in still blanks before Home, the unlocked starting state used the disclosed scratch `access_mode=helpdesk` workaround. Receipt: `merged-head-screenlock-pass-receipt.json`.

## Fixed runtime pass (2026-12-02)

`fixed-screenlock-pass.png` is the owner PIN lock page after posting only a synthetic distributed `com.apple.screenIsLocked` notification to the unlocked Home reached by the pure empty-device first sign-in. `gate-start` was absent in the agent snapshot. No real screen lock, system password or production service was used. Receipt: `fixed-screenlock-pass-receipt.json`.

## Final-head runtime check (a7a700a5, 2026-12-02)

At commit a7a700a5998da7bb13007f757e6662c59a13d963, synthetic distributed posts of both `com.apple.screenIsLocked` and `com.apple.screenIsUnlocked` independently returned the unlocked Home surface to the owner PIN lock page; `gate-start` was absent in each agent snapshot. Evidence: `a7a700-screenlock-pass.png`, `a7a700-screenunlock-locks-pass.png`, receipt `a7a700-screenlock-pass-receipt.json`. The run used the existing setup-complete scratch room because the pure empty-device sign-in is blocked by the blank-after-Set-PIN defect. No real screen lock or system password was used.

## Android Recents privacy (2026-12-03)

Mock-account mode only; invented taxpayer and values, Android 36 emulator (`google_apis` x86_64), no production service.

- `android/recents-capture-enabled.png`: control run with `BIR_ANDROID_CAPTURES=1`; the unlocked 2551Q form's data is visible in Recents, and the same run proves agent/test captures still work when the test environment explicitly asks for them.
- `android/task-snapshot-protected.png`: the actual Android task snapshot written for the same unlocked form with captures off. It is blank apart from the system status-bar strip: no filing data is present for the app switcher.
- `android/recents-protected.png` and `android/protected-app.png`: black because `FLAG_SECURE` also blocks `adb screencap`; they demonstrate the capture cost rather than the Recents layout.
- Receipt: `android/android-recents-privacy-receipt.json`.
