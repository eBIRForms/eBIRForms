# #535 box 2 proof at tree 323044ce

App commit `b6cad0d5182787d872243dd7924be38cf506a598`; worktree tree `323044ceea3095648fbc6f62dee2950b77bf4c06` (the exact batch tree). Every run used a scratch database, loopback mock accounts, `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1`, and no production account, relay, BIR service, taxpayer data, or secret.

## Results

| proof | result |
|---|---|
| iPhone 17 Pro simulator, Face ID enrolled, positive matrix | 5/5 PASS (`iphone-run1` ... `iphone-run5`) |
| iPad Pro 11-inch simulator, Face ID enrolled, positive matrix | 5/5 PASS (`ipad-run1` ... `ipad-run5`); one additional recorded PASS in `ipad-recorded` |
| iPhone, Face ID not enrolled | PASS (`iphone-nobio`) |
| iPad, Face ID not enrolled | PASS (`ipad-nobio`) |
| macOS, Touch ID hardware present but no finger enrolled | PASS (`macos-nobio`) |

Each positive iPhone/iPad run proved, through gpui-agent and per-step screenshots: Settings > Security shows `settings-biometric-switch`; enabling it completes the real Face ID sheet; the lock page shows `lock-biometric`; Face ID unlocks to Home; the PIN also unlocks; switching the setting off removes `lock-biometric`; and the PIN still unlocks afterward.

Each unenrolled iPhone/iPad run proved there is no biometric offer page, no Settings biometric switch that could not work, and no lock-page biometric button, while the owner PIN remains visible and unlocks. The macOS run proved the same no-unusable-offer boundary with the real LocalAuthentication probe on this Mac, which has Touch ID hardware but no enrolled finger; a positive Touch ID unlock remains an owner/hardware check.

## Recordings

- iPhone: `iphone-run1/02-faceid-535-positive-phone/recording.mp4`.
- iPad: `ipad-recorded/desktop-recording.mp4`, a desktop capture of the booted iPad simulator during the complete positive run. The Simulator host video recorder had a stale recording session after the earlier unenrolled iPhone run, so the canonical iPad recording was captured from the desktop instead; the recipes and assertions are the same exact-tree gpui-agent runs.

## Slow biometric answer

The real simulator LocalAuthentication probe has no test seam by which this harness can slow only its answer without changing the exact tree under test. The five positive device runs therefore used the natural asynchronous answer; every receipt shows `lockpage` followed by a passing `biobutton` wait. The tree also carries the component test `phone: a biometric answer arriving after the lock page opens adds its button`; a local attempt to execute that supplemental test was interrupted by this machine running out of disk while building an unrelated macOS host dependency, so it is not claimed as evidence here.

## Reading the evidence

`iphone-run*`, `ipad-run*`, and `ipad-recorded` contain the run report, receipts, app/mock logs, and per-step PNGs. `iphone-nobio`, `ipad-nobio`, and `macos-nobio` contain the negative-boundary screenshots (`security`/`noswitch`, `lockpage`/`nobutton`, and PIN unlock). Receipts are redacted by the runner and contain fixture placeholders, not secrets.
