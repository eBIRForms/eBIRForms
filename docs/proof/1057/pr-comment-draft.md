Recorded gpui-agent proof for `1044-server-ending-save` on macOS and iPhone Simulator, with loopback mock accounts/relay only.

## macOS

Result: **14/14 passing**. The pending amount `1234567.895` stayed in its focused box through the server-side session end, the account gate appeared without another click, the mock relay count stayed 0, sign-in again succeeded, and the room readback showed `1,234,567.90`. The recording was redone with the unrelated iPhone Simulator window closed; nothing unrelated covers the proof app.

![short macOS proof GIF](1044-server-ending-save-short-clean.gif)

| moment | before (`docs/proof/1044`) | after (`docs/proof/1057/after`) |
|---|---|---|
| pending amount | ![pending before](../1044/pending-before.png) | ![pending after](after/09-type-pending-amount/006-s6.png) |
| gate after server-side end | ![gate before](../1044/gate-after.png) | ![gate after](after/11-gate-over-form/001-s1.png) |
| readback | ![readback before](../1044/readback-after.png) | ![readback after](after/14-readback-saved-amount/005-s5.png) |

Full macOS recording: [1044-server-ending-save-visible-clean.mp4](1044-server-ending-save-visible-clean.mp4) (to be uploaded on `proof-media/<PR number>`; never merged). Duration 40.866 s, 3.6 MB.

## iPhone Simulator

First iOS run exposed the desktop-only selector: `type-pending-amount` failed at `click fp-nav-2` with `target_gone` because narrow forms use `fp-part-2-toggle` rather than desktop part tabs. The phone variants were added; the rerun passed **14/14**. The pending amount typed as `1234567.895` read back as `1,234,567.90` after the server-side end and sign-in again.

![short iPhone proof GIF](1044-server-ending-save-ios-short.gif)

| moment | iPhone proof |
|---|---|
| pending amount before server end | ![iOS pending](ios/pending-before-server-end.png) |
| gate after server-side end | ![iOS gate](ios/gate-after-server-end.png) |
| readback after sign-in again | ![iOS readback](ios/readback-after-sign-in.png) |

Full iPhone recording: [1044-server-ending-save-ios-visible.mp4](1044-server-ending-save-ios-visible.mp4) (to be uploaded on `proof-media/<PR number>`; never merged). Size 4.8 MB.

<details>
<summary>Run details</summary>

- macOS report: `docs/proof/1057/recorded/report.md` plus the clean re-recording media staged outside the repo
- iPhone report: `docs/proof/1057/ios/report.md`
- iPhone red-run report: `docs/proof/1057/ios-red/report.md`
- Safety: loopback mock account/relay only, relay count unchanged at 0; `BIR_AUTH_BYPASS` unset; `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_SFTP_DRY_RUN=1` set.

</details>
