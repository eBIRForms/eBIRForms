# machine-linux-1 proof

Free disk after the proof and cache cleanup: **40 GB**.

## Machine and pinned inputs

- Machine: `devin-box`
- OS: Ubuntu 22.04.5 LTS, x86_64
- App checkout: `hexuria/buwiz-forms` at `608d51bfe19336607e4469a70df2a3c7b1f07436`
- NSH checkout: `../nsh` at pinned `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- NSH CLI: `nsh 0.6.1 (8c78cfd)`
- Android runtime provenance: dev and release `classes.dex` sha256 `73b3126db70bdca7e03f0ee3acb39c63437efc1f606c7232d0324445a1788e17`, recorded in `e2e-android-container/app.log`
- Build folder used for the pinned NSH Android proof: `~/BuwizNsh/target-machine-linux-1-608d51bf`
- Build system for NSH/Android: the pinned Ubuntu 24.04 `buwiz-nsh-2404` container through `~/BuwizNsh/nsh2404.sh` (needed on this Ubuntu 22.04 host)
- Android SDK: `~/Android/Sdk`; NDK `27.2.12479018`; platform `android-36`; AVD `buwiz`
- `ANDROID_HOME` and `ANDROID_SDK_ROOT` are in both `~/.bashrc` and `~/.profile`
- valgrind: `valgrind-3.18.1`

## Acceleration and emulator

- `/dev/kvm`: `crw-rw---- 1 root kvm 10, 232`; CPU acceleration flags counted: `16`
- `~/Android/Sdk/emulator/emulator -accel-check`: `KVM (version 12) is installed and usable.`
- Emulator command: `DISPLAY=:0 ~/Android/Sdk/emulator/emulator -avd buwiz -no-snapshot-save -no-audio`
- No manual GPU fallback flag was needed; the emulator booted.
- Boot time: **47 seconds** (`Boot completed in 47055 ms` in `logs/emulator-boot.log`)
- `show_touches` was enabled before the Android recording (`logs/android-show-touches.log`).

## Proof results

| Proof | Result | Evidence / last lines |
|---|---|---|
| `bash scripts/setup-linux.sh --compositor` | PASS, exit 0 | `All required tooling present`; see `logs/setup-linux.log` |
| `bash scripts/setup-linux-nsh.sh` | PASS, exit 0 | `NSH toolchain ready`; dev/release Android runtimes at `8c78cfd`; see `logs/setup-linux-nsh.log` |
| `sudo apt-get install -y valgrind` | PASS, exit 0 | `Setting up valgrind (1:3.18.1-1ubuntu2)`; see `logs/valgrind-install.log` |
| `xvfb-run -a just test` | PASS, exit 0 | **4177 passed, 0 failed, 24 ignored**; final log lines are the zero-failure doc-test results in `logs/just-test.log` |
| `~/BuwizNsh/nsh2404.sh nsh check` | PASS, exit 0 | `checked nsh-app-ebirforms`; `built the Rust crate nsh-app-ebirforms`; `no type errors` in `logs/nsh-check.log` and `logs/nsh-check-verbose.log` |
| Emulator boot | PASS | KVM usable; booted in 47 seconds; home screenshot: `android-home.png` |
| `just mock-account` | PASS | `listening on http://127.0.0.1:3008`; loopback only; see `logs/mock-account.log` |
| `adb reverse tcp:3008 tcp:3008` | PASS, exit 0 | log output `3008`; see `logs/adb-reverse.log` |
| `nsh run --target android --port 8792` | PASS | built x86_64, armeabi-v7a and arm64-v8a; installed the Android development host; emulator connected; see `logs/android-run.log` |
| Raw Android first screen | PASS | `android-first-screen.png` shows the app's first sign-in screen |
| gpui-agent recipe validation | PASS | `machine-readiness.json: 1 recipes, 1 files validated by gpui-agent-cli 0.5.0, 0 problem(s)`; see `logs/machine-readiness-check.log` |
| gpui-agent Android machine-readiness suite | PASS | `1 pass`; report: `e2e-android-container/report.md`; recording: `e2e-android-container/01-machine-start/recording.mp4` |

## gpui-agent cross-platform recipe

The recipe added with this proof is:

- `agent-recipes/e2e/machine-start.wants`
- `agent-recipes/e2e/machine-readiness.json`

It uses only stable semantic IDs: wait for `setup-solo`, press it, then wait for `new-tp-name`. It is intentionally small enough to run as a machine-readiness check across desktop and mobile targets.

The Android run was executed through the pinned Ubuntu 24.04 container, with the exact command in `logs/e2e-android-container.cmd`. The generated report says:

- App commit: `608d51bf`
- CLI: `gpui-agent-cli 0.5.0`
- Platform/OS: mobile Android phone
- Database: test
- Recipe: `machine-start`, PASS in 3673 ms

Screenshots:

- `e2e-android-container/01-machine-start/001-s1.png`: first-run “Who will use eBIRForms on this device?”
- `e2e-android-container/01-machine-start/003-s3.png`: “New tax profile” after the semantic press

`e2e-android-container/recording-contact-sheet.png` is a contact sheet for the single platform recording. The receipt notes the press as `delivered_unverified` by immediate read-back; the next semantic wait passed because the app reached `new-tp-name`, so the suite result is PASS.

## Final device/process state

The emulator is still booted as `emulator-5554` and is back on the Android home screen. The app and mock account server were stopped after proof. `adb forward` and `adb reverse` entries were removed. No secret, token, certificate, key or `.env` value is intentionally stored in this evidence.
