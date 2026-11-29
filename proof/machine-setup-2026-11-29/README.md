# Linux + Android build/test machine proof, 2026-11-29

Machine `devin-box`, Ubuntu 22.04.5 LTS. `/dev/kvm` exists; CPU virtualization flags are present on 16 CPU threads. `emulator -accel-check` prints `KVM (version 12) is installed and usable.` The emulator booted in 43 seconds. QEMU's GPU log warns about host GPU drivers and uses software GL, but the emulator process has `/dev/kvm` open: CPU acceleration is active. `-gpu swiftshader_indirect` was not needed.

## Commits and inputs

- App proof source: `02221fb00646ef5c8d4f743a5aaf05cbae71be54` on `try/linux-android-machine-setup`.
- Base `main`: `608d51bfe19336607e4469a70df2a3c7b1f07436`.
- NSH source: `/home/ubuntu/repos/nsh` at `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`, read-only.
- NSH tool: `nsh 0.6.1 (8c78cfd)`.
- `NSH_PINNED_REF`: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`.
- Android SDK: `/home/ubuntu/Android/Sdk`; NDK `27.2.12479018`; AVD `buwiz` (Pixel 7, API 35, x86_64); device `emulator-5554`.
- `gpui-agent-cli` 0.5.0.
- One Cargo target folder was used for this one checkout: `/home/ubuntu/BuwizNsh/target-nsh`.

## What is proved

| Step | Result | Evidence |
|---|---|---|
| `bash scripts/setup-linux.sh --compositor` | PASS | `logs/01-setup-linux.log` |
| `bash scripts/setup-linux-nsh.sh` | PASS after one environment repair | `logs/02-setup-linux-nsh.log`, `logs/02a-android-platform-35.log`, `logs/02b-setup-linux-nsh-rerun.log` |
| valgrind installed | PASS | `logs/03-valgrind.log` (`valgrind-3.18.1`) |
| `xvfb-run -a just test` with the mandated dry-run environment | PASS | `logs/10b-xvfb-just-test-safe-env.log` |
| `~/BuwizNsh/nsh2404.sh nsh check` | PASS | `logs/11-nsh-check.log`, verbose warning detail in `logs/11b-nsh-check-verbose.log` |
| pinned NSH version | PASS | `logs/12-nsh-version.log` |
| machine-proof recipe valid | PASS | `logs/20-gpui-recipe-validate.log`, `logs/21c-e2e-check-machine-proof.log` |
| emulator accelerated start and boot wait | PASS, 43 s | `logs/30-emulator-accel-check.log`, `logs/32-emulator.log`, `logs/33-emulator-boot-wait.log` |
| mock account + `adb reverse tcp:3008 tcp:3008` | PASS | `logs/40-mock-account.log`, `logs/41-adb-reverse.log` |
| `nsh run --target android --port 8792`, three ABIs, install and launch | PASS | `logs/50-nsh-run-android.log`, `shots/android-first-screen.png` |
| first Android screen screenshot | PASS | `shots/android-first-screen.png` |
| gpui-agent e2e machine proof on Android, recorded | PASS | `logs/60c-e2e-machine-proof.log`, `e2e/report.md`, `video/android-machine-proof.mp4` |

## Visual evidence

- `shots/android-first-screen.png`: the non-agent proof app's first screen, the Buwiz Forms account gate.
- `shots/android-agent-first-run-setup.png`: the agent-driven fresh test database at first-run setup.
- `shots/android-agent-new-tax-profile.png`: after the semantic press on `setup-solo`, the New tax profile screen.
- `video/android-machine-proof.mp4`: Android `screenrecord` of the gpui-agent machine proof (2.1435 s). Android `show_touches` was set to `1` (`logs/61-show-touches.log`). The proof action is a platform-delivered semantic `press` on `setup-solo`, not coordinates and not OS keystroke injection.
- `SHA256SUMS`: hashes of the PNGs and video.

## Recipe

`agent-recipes/e2e/machine-proof.wants` is deliberately small and cross-platform:

```text
wait_until setup-solo --timeout-ms 30000 --screenshot
assert setup-solo visible=true
press setup-solo
wait_until new-tp-name --timeout-ms 5000 --screenshot
```

It runs through `just e2e <target> machine-proof`; on Android here: `just e2e android machine-proof --record`.

## Repairs and caveats found while proving the machine

1. The first `setup-linux-nsh.sh` run failed because the script installed Android target platform 36 but NSH's Android compile SDK is 35. Installing `platforms;android-35` and rerunning the same setup script succeeded; both logs are kept.
2. A bare `xvfb-run -a just test` without the mandated dry-run environment failed with sign-in errors. That failing log is `logs/10-xvfb-just-test.log`; the valid proof rerun used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1` in `logs/10b-xvfb-just-test-safe-env.log`.
3. `nsh-run-agent` initially tried to build on Ubuntu 22.04 directly and failed on missing GTK/GStreamer development libraries. Commit `02221fb00646ef5c8d4f743a5aaf05cbae71be54` makes it use the checkout-validated Ubuntu 24.04 NSH wrapper on Linux, matching `play-bundle`.
4. `gpui-agent` prints a weak-version warning about `GLIBC_2.39` on Ubuntu 22.04 but executed validation and the Android recipe successfully.
5. `nsh check` passes with the existing dead-code warning in `bir-app-api` and the pre-existing `imap-proto` future-incompatibility note; see `logs/11b-nsh-check-verbose.log`.
6. The Android emulator's rendering is software GL, but CPU acceleration is KVM. The exact prescribed emulator command was used without adding `-gpu swiftshader_indirect`.

## Safety

Every app run was a development/test run with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; the Android development environment baked in by the pinned wrapper included `EBIR_TEST_ENV=1`, `BUWIZ_NO_KEYCHAIN=1`, and `BIR_SFTP_DRY_RUN=1`. `BIR_SFTP_LIVE` was never set. The mock account server listened only on `127.0.0.1:3008`. No key, token, certificate, or `.env` value is in this proof. The e2e scratch database was removed by the runner.
