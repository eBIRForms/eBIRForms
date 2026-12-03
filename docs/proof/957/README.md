# Issue 957 proof

driver: gpui-agent-cli 0.5.0

iPhone 18 Pro Max simulator, iOS 27.0, mock accounts on loopback, Face ID enrolled; the system sheet was answered with Simulator > Features > Face ID > Matching Face. `SIMCTL_CHILD_EBIR_TEST_OS_LOGIN=1` kept the real LocalAuthentication path inside the test environment.

- `before-cover.png`: red runtime control with the old lifecycle condition; `app-switcher-cover` replaced the biometric offer during the system sheet.
- `after-offer.png`: fixed app during the same inactive edge; the offer remains visible and the cover is absent.
- `after-setup.png`: after Matching Face, first setup reaches the device-use choice (`setup-solo`).
- `faceid-offer-957.gif`: clean recorded green flow (8 seconds, under 8 MB).
- `red-test.log`: the regression test fails against the old condition with `expected true to be false` for `app-switcher-cover`.
- `green-report.md` / `red-report.md` and the receipts are the runner evidence. No real account, taxpayer, secret, code, token, or production service was used.
