# Windows main fb6a129d lock proof

App commit: `fb6a129dfb452a733f17d2301499e90e422bb8a4`.

All live app behavior here was driven by gpui-agent recipes with loopback mock accounts, scratch databases/device stores, `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`, no production account/relay/BIR service/real taxpayer/secret, no `--allow-send`, no firewall-profile change, and no Windows session lock. Each `windows-*.mp4` is a full-desktop ffmpeg gdigrab recording of the exact run beside it; each `.mp4.json` records the command, UTC span and exit codes.

## Results

| proof | runner evidence | result |
| --- | --- | --- |
| Close Window accelerator, then choose Hide to tray, reopen | `windows-20261204-091001` | not proven: recipe setup failed because the live Windows keybinding catalog exposed no `cmd-w`/`ctrl-w` binding; `sign-in-mock` passed |
| Hide, reopen same process | `windows-20261204-091316` | pass: owner PIN page first after reactivation and no unlocked frame |
| Quit, relaunch same scratch device/data | `windows-20261204-091445` | pass: owner PIN page first after relaunch, unlock returns to the frame, and no setup gate remains |

`close-suite-source` contains the exact proof-only close/reopen suite and recipe used for the close probe. It is outside the shipped recipes because the pinned gpui-agent Windows catalog does not expose the File > Close Window accelerator as a resolvable keybinding, and this proof branch must remain evidence-only.

## VM limits

A real Windows secure-workstation lock/wake proof cannot be newly recorded on this VM without violating the conductor's no-session-lock rule. The older in-tree `windows-session-lock-proof.txt` records that locking the foreground workstation produced the expected Windows lock behavior, but unlocking that secure desktop would have required the forbidden machine password. A hardware TPM/Windows Hello biometric/proximity path also cannot be proven on this VM because it has no TPM or biometric hardware.

The Windows minimize behavior is not an open locking claim: the existing shipped recipe catalog has only the macOS minimize entry, and prior Windows proof recorded that minimise did not lock the app. The pinned Windows gpui-agent surface used here has no system window-minimize action or Windows minimize recipe variant, so no new independent minimize recording is included.
