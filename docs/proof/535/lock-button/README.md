# #535 lock-page Face ID button proof

Audit tree: main `30e95c1a6` plus PR #974 `6ec239993`, with the lock-button fix at local audit commit `738db6dfe`. The pull request carries the same five-file change as `04de75601` on plain main.

Devices: iPhone 17 simulator and iPad Pro 11-inch simulator, iOS 27.0. Loopback mock accounts only, per-run scratch databases/device folders, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, and real LocalAuthentication with `SIMCTL_CHILD_EBIR_TEST_OS_LOGIN=1`. No production account, relay, BIR service, real taxpayer, or secret.

The before images and receipts are the clean audit tree without the fix. Biometric enablement persisted, but `lock-biometric` was absent on both devices. The after images and receipts are the same audit tree plus the fix.

## After-fix cells

| device | offer enrolled+match | unlock enrolled+match | unlock enrolled+no-match |
|---|---|---|---|
| iPhone | passed: offer appeared, match completed, setup reached | passed: `Unlock with Face ID` appeared and unlocked | passed: no-match stayed locked, Cancel left PIN, correct PIN unlocked |
| iPad | passed: offer appeared, match completed, setup reached | passed: `Unlock with Face ID` appeared and unlocked | covered on iPhone; not separately rerun after the fix |

The no-match offer cell did not enable biometrics. After the simulator's Face Not Recognized sheet was cancelled, the app continued first setup because the owner PIN had just been entered; this is recorded as observed behavior, not as a biometric enablement failure.

Files:

- `before-iphone-lock-no-faceid-button.png`, `before-ipad-lock-no-faceid-button.png`
- `after-iphone-lock-faceid-button.png`, `after-ipad-lock-faceid-button.png`
- `after-iphone-faceid-match-unlocked.png`, `after-ipad-faceid-match-unlocked.png`
- `after-iphone-faceid-nomatch-pin-fallback.png`
- `before-*-receipt.json` and `after-*-receipt.json`

The trimmed unlock GIF/MP4 for the pull-request evidence comment is on `proof-media/1027`, never merged.
