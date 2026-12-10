# Android device proof for #531
App commit `07f1ab7c1820a15b806cf0e5539de74124d27fab`; emulator Android 36 google_apis x86_64; `gpui-agent-cli 0.5.0`; mock accounts only.


- [ ] On macOS and Windows, close, hide, quit, screen lock and wake each lead to the lock page: NOT SHOWN — Android job only; those platform boxes belong to their platform proofs.
- [ ] On iPhone, iPad and Android, going to the background locks, and the app switcher shows the logo cover: NOT SHOWN — Android Home/background `home-return-owner-lock.png`, Recents `recents-thumbnail.png`, screen `screen-off-on-owner-lock.png`, process death `process-death-relaunch-owner-lock.png`; iPhone/iPad not shown here.
- [ ] On Linux it locks on screen lock where the system reports it, and the limit is written down where it does not: NOT SHOWN — Linux is outside this Android device job.
- [ ] Minimising alone does not lock: NOT SHOWN — Android has no desktop minimise equivalent in this matrix; the desktop box is not shown here.

Privacy gap: `recents-thumbnail.png` shows filing data in the Android Recents thumbnail. That row was captured in the capture-enabled test mode, which switches the protection off by design; further investigation showed the shipped protection never engages in any mode (the door-path call never reaches the UI thread). The product gap now tracks in #328; this folder's evidence is historical.


## Android rows

- PASS: mock sign-in and owner PIN, `owner-after-setup.png`
- PASS: filing data visible before background, `owner-filing-data-visible.png`
- PASS: client handoff switch on, `client-handoff-settings.png`
- FAIL: Recents thumbnail cover, `recents-thumbnail.png` — measured in capture-enabled test mode (protection off by design); the protection is inert in every mode, root cause on #328
- PASS: Home/background return locks, `home-return-owner-lock.png`
- PASS: Android lock offers no biometric, `../535/android/android-lock-no-biometric.png`
- PASS: client sign-in scopes the client profile, `client-signin-gate.png`
- PASS: client process death relaunch locks, `client-relaunch-owner-return.png`
- PASS: owner PIN returns, `owner-pin-return-home.png`
- PASS: screen off/on locks, `screen-off-on-owner-lock.png`
- PASS: process death relaunch locks, `process-death-relaunch-owner-lock.png`
- PASS: back on lock never reveals app, `back-from-lock-result.png`
