# Issue 957 proof

driver: gpui-agent-cli 0.5.0

iPhone 18 Pro Max simulator, iOS 27.0, mock accounts on loopback, Face ID enrolled; the system sheet was answered with Simulator > Features > Face ID > Matching Face. `SIMCTL_CHILD_EBIR_TEST_OS_LOGIN=1` kept the real LocalAuthentication path inside the test environment.

- `before-cover.png`: red runtime control with the old lifecycle condition; `app-switcher-cover` replaced the biometric offer during the system sheet.
- `after-offer.png`: fixed app during the same inactive edge while its own proof call is pending; the offer remains visible and the cover is absent.
- `after-setup.png`: after Matching Face, first setup reaches the device-use choice (`setup-solo`).
- `green-report.md` / `red-report.md` and the receipts are the runner evidence. Green run `ios-20261203-012752`: 2 pass.
- `red-test.log`: the original regression control fails against the old condition with `expected true to be false` for `app-switcher-cover`.
- `switcher-before-data.png` and `switcher-card.png`: the simulator control for the privacy snapshot. The live agent tree did contain `app-switcher-cover`, but the direct Simulator > Device > App Switcher card still used the pre-cover frame. This is a simulator/native snapshot timing limitation separate from the biometric-offer fix; the semantic cover state itself is regression-tested for plain inactive, prompt-pending inactive, and background.

No real account, taxpayer, secret, code, token, or production service was used. The recording is not kept in main; the privacy-safe MP4 and GIF are on `proof-media/974`.
