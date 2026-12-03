# Android device proof for #535
App commit `b146efc8ad5ec90990cf99c4010daf6649fdd63c`; emulator Android 36 google_apis x86_64; `gpui-agent-cli 0.5.0`; mock accounts only.


- [ ] The offer says that anyone whose face or fingerprint is set up on this device can unlock, with Yes and Not now: NOT SHOWN — Apple-platform feature box; Android `os_login` reports no biometric unlock, so the Android proof is the negative control below.
- [ ] Settings > Security has the switch, and the lock page has the button: NOT SHOWN — Apple-platform feature box; on Android the lock-page biometric control is absent.
- [ ] On iPhone and iPad, Forgot PIN asks for the passcode when one is set: NOT SHOWN — iPhone/iPad only.
- [ ] The iOS app carries the Face ID usage sentence, with a build check that fails without it: NOT SHOWN — iOS build box, outside Android.
- [ ] The prompt never names the account or a TIN: NOT SHOWN — No biometric prompt exists on Android in this build.
- [ ] The system prompt is never awaited on the main thread: NOT SHOWN — No Android system biometric prompt exists to await.

## Android negative control

- [x] Android must not offer biometric unlock when `os_login` reports none: MET — `android-lock-no-biometric.png`, `no-biometric-receipt.json`

#536 note: Windows Hello boxes are Windows-only comparison evidence and are not shown by this Android job.

