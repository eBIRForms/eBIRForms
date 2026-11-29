# Linux eBIRForms build/test and Android emulator machine proof

Machine: `devin-box` (session `hexuria-linux-1`), Ubuntu 22.04.5 LTS, kernel 6.8.0-1061-aws.

App checkout: `608d51bfe19336607e4469a70df2a3c7b1f07436` (`main`). Sibling NSH checkout: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`, exactly `NSH_PINNED_REF`. NSH tool: `nsh 0.6.1 (8c78cfd)`. Android runtime `nsh-ref` files are the same pin; both runtime `classes.dex` files hash to `73b3126db70bdca7e03f0ee3acb39c63437efc1f606c7232d0324445a1788e17`.

Build folders were explicit: desktop tests and `mock-account` used `/home/ubuntu/build-targets/buwiz-forms-main-608d51bf`; the Android app build used `/home/ubuntu/build-targets/buwiz-forms-android-main-608d51bf`.

## Results

| proof | result | log tail |
|---|---|---|
| `scripts/setup-linux.sh --compositor` | PASS | `All required tooling present` |
| `scripts/setup-linux-nsh.sh` | PASS | `../nsh 8c78cfd`, `nsh CLI 8c78cfd`, both Android runtimes `8c78cfd`, `NSH toolchain ready` |
| `apt-get install -y valgrind` | PASS | `Setting up valgrind (1:3.18.1-1ubuntu2)` |
| `xvfb-run -a just test` | PASS | 4,177 passed, 0 failed, 24 ignored across 71 test-result groups; final doctest result `3 passed; 0 failed` |
| `~/BuwizNsh/nsh2404.sh nsh check` | PASS | `checked nsh-app-ebirforms (3m 46s, 1 warning: -v shows it)` |
| emulator launch and boot wait | PASS | `Boot completed in 141371 ms`; adb wait measured 143 seconds |
| `emulator -accel-check` | PASS | `KVM (version 12) is installed and usable.` |
| `just mock-account` and `adb reverse tcp:3008 tcp:3008` | PASS | mock is loopback-only: `listening on http://127.0.0.1:3008`; reverse is present |
| `nsh run --target android --port 8792` | PASS | built `armeabi-v7a`, `arm64-v8a` and `x86_64`; installed the development host; `Android Emulator ... connected` |

The full last lines are in `log-tails.txt`. Machine-local full logs remain under `/home/ubuntu/proof-logs/`, one file per proof step.

## Emulator and evidence

`/dev/kvm` exists and the emulator process has it open. `emulator -accel-check` prints:

```text
accel:
0
KVM (version 12) is installed and usable.
accel
```

The exact requested emulator command was used: `DISPLAY=:0 ~/Android/Sdk/emulator/emulator -avd buwiz -no-snapshot-save -no-audio`. No `-gpu swiftshader_indirect` argument was added. The emulator itself warned that the host GPU driver may have a bug and switched its graphics to software rendering; CPU acceleration still used KVM. Boot time from process start to `sys.boot_completed=1` was 143 seconds.

Files:

- `emulator-booted.png` — the booted Android home screen.
- `android-first-screen.png` — the eBIRForms first screen, captured with `adb exec-out screencap -p`.
- `android-first-screen-proof.mp4` — the same first screen in a screen recording with touch/pointer display enabled; a blank-area touch-drag is visible and does not navigate away.

The Android application was built with `BUWIZ_ANDROID_DEV_ENV='EBIR_TEST_ENV=1;BUWIZ_NO_KEYCHAIN=1;BIR_SFTP_DRY_RUN=1'`. The mock account server is in-memory, development-only, and bound to `127.0.0.1:3008` only. No live BIR or production relay was used.

## Setup repairs needed on this machine

These were environment repairs, not source edits:

1. The first pinned setup run coincided with the VM's background unshallow fetch resetting `../nsh` back to `main`; the run was stopped, `../nsh` was restored to the pinned commit, and setup was rerun.
2. The setup installed Android platform 36 because the app targets API 36, while pinned NSH's runtime compiler requires platform 35. `platforms;android-35` was installed with `sdkmanager`, then `scripts/setup-linux-nsh.sh` was rerun successfully.
3. The ubuntu user initially lacked write access to `/dev/kvm`; access was granted. Docker's first bind of `/run/user/1000` had created it root-owned, making the emulator fail to create its runtime `jwks` directory; ownership was corrected to the ubuntu user before the successful boot.
4. The first emulator launch surfaced the emulator crash-consent and nested-virtualization notice dialogs; both were dismissed, after which the emulator booted normally.

At the proof end the emulator, mock account server, and NSH development server were left running for further orders. Free disk was 42 GB.
