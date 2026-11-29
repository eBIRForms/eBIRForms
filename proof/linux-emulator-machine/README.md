driver: gpui-agent-cli 0.5.0
recipe: agent-recipes/e2e/machine-first-run.wants
suite: agent-recipes/e2e/machine-proof.json

# linux-emulator-machine proof

This branch proves a fresh Linux build/test and Android emulator machine for hexuria/buwiz-forms.

App commit under test: `608d51bfe19336607e4469a70df2a3c7b1f07436` (`main` at clone time; this branch adds proof artifacts and the machine-first-run recipe only).

Safety: desktop app runs use `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`. The raw Android proof build uses the user-specified development environment `EBIR_TEST_ENV=1;BUWIZ_NO_KEYCHAIN=1;BIR_SFTP_DRY_RUN=1`; the separate gpui-agent Android proof uses the repository's `nsh-run-agent` environment, which adds `BIR_AUTH_BYPASS=1` for unattended first-run automation. `BIR_SFTP_LIVE` is never set, the mock account server is loopback-only, and no credential, token, certificate, key, or `.env` value is printed or committed.

## Proof layout

- `logs/` — one log per setup/proof step; no log is overwritten by a later step.
- `media/` — screenshots and the screen recording with taps shown.
- `report.json` / `report.md` — gpui-agent recipe outputs once the Android run completes.

## Machine-first-run recipe

`agent-recipes/e2e/machine-first-run.wants` is deliberately small and platform-neutral: a fresh scratch database reaches first-run setup, gpui-agent presses **Just me**, and the New taxpayer form appears. Run it through `gpui-agent recipe run` on any supported target after the app is launched with the repository's pinned NSH agent toolchain.

## Results

| proof step | status | evidence |
| --- | --- | --- |
| gpui-agent recipe validation | PASS | `gpui-agent-cli 0.5.0`; `just e2e check machine-proof` validated 1 recipe, 1 file, 0 problems |
| `xvfb-run -a just test` | PASS | completed with exit 0; no failed test-result lines in `logs/xvfb-just-test.log` |
| Android emulator acceleration and boot | PASS | `KVM (version 12) is installed and usable.`; boot wait completed in 73 seconds without the SwiftShader fallback |
| `scripts/setup-linux-nsh.sh` | PASS after retry | first run stopped because `platforms;android-35` was absent; installing that SDK platform fixed it without source edits, and the retry verified the pinned CLI, both Android runtimes, NDK, API 36, and AVD |
| `~/BuwizNsh/nsh2404.sh nsh check` | PASS | `✓ checked nsh-app-ebirforms`; `✓ built the Rust crate nsh-app-ebirforms`; exit 0 |
| mock account and adb reverse | PASS | mock account listens on loopback `127.0.0.1:3008`; `adb reverse tcp:3008 tcp:3008` exit 0; taps are visible (`show_touches=1`) |
| raw Android `nsh run --target android --port 8792` | PASS | built x86_64, armeabi-v7a, and arm64-v8a; installed the development host on `emulator-5554`; first screen captured in `media/android-first-screen.png` |

Remaining machine proof is in progress.

## First screen

![Android first screen](media/android-first-screen.png)
