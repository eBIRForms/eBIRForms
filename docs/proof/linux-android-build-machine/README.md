# Linux/Android build-machine proof

Machine: `devin-box`, Ubuntu 22.04.5 LTS. `/dev/kvm` exists and `emulator -accel-check` says `KVM (version 12) is installed and usable.` The `buwiz` emulator booted in 85 seconds without `-gpu swiftshader_indirect`.

## Provenance

- App checkout: hexuria/buwiz-forms `608d51bfe19336607e4469a70df2a3c7b1f07436` (`608d51bf`). The proof-only gpui-agent recipe files are the only source-tree additions; they are not compiled into the app.
- NSH checkout and runtime: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`; `nsh 0.6.1 (8c78cfd)`, matching `NSH_PINNED_REF`.
- gpui-agent CLI: `gpui-agent-cli 0.5.0`, the pin in `scripts/impeccable.pin`.
- Android image: `buwiz` AVD, API 36 x86_64; NDK 27.2.12479018.
- Builds used the repository's own pinned toolchain and `~/BuwizNsh/target-nsh`. The failed host-side agent build cache was removed before the successful container run, so the passing Android agent binary was not linked from host-contaminated artifacts.

## Results

| Proof | Result | Evidence |
| --- | --- | --- |
| `bash scripts/setup-linux.sh --compositor` | PASS | all required tooling present |
| `bash scripts/setup-linux-nsh.sh` | PASS | NSH CLI/runtimes/AVD all at `8c78cfd` |
| `xvfb-run -a just test` | PASS with the mandated test environment | `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; every workspace suite passed. Bare without those variables it fails as expected at the account gate. |
| `~/BuwizNsh/nsh2404.sh nsh check` | PASS | checked and built `nsh-app-ebirforms` |
| emulator boot / accel check | PASS | 85 seconds; KVM usable |
| `just mock-account` + `adb reverse tcp:3008 tcp:3008` | PASS | mock account listens only on `127.0.0.1:3008` |
| `~/BuwizNsh/nsh2404.sh nsh run --target android --port 8792` | PASS | built x86_64, armeabi-v7a and arm64-v8a, installed and launched; `android-first-screen.png` is the first screen |
| gpui-agent recipe validation and suite check | PASS | `machine-ready.wants`; `machine-setup.json: 1 recipes, 1 files validated by gpui-agent-cli 0.5.0, 0 problem(s)` |
| Android gpui-agent recipe run | PASS | `machine-ready` passed in 3978 ms; see `e2e-report.md`, `machine-ready-receipt.json`, screenshots and recording |

The successful Android gpui-agent run was executed inside the pinned `buwiz-nsh-2404` Ubuntu 24.04 container. Running the same host-side `just e2e android ...` command directly on Ubuntu 22.04 fails before launching because the host lacks GTK4/WebKit6 pkg-config dependencies; the container is the supported Linux NSH build environment.

## Visual evidence

- `android-first-screen.png` — the direct Android run's first screen, the Buwiz account gate (the required direct Android dev environment does not include `BIR_AUTH_BYPASS`).
- `machine-ready-setup.png` — gpui-agent's first assertion screenshot on the first-run setup screen.
- `machine-ready-new-taxpayer.png` — gpui-agent's screenshot after pressing “Just me or my business”.
- `machine-ready-recording.mp4` — Android `screenrecord` of the same recipe; Android `show_touches` was enabled before recording.

`agent-recipes/e2e/machine-ready.wants` is the cross-platform recipe and `agent-recipes/e2e/machine-setup.json` is its suite. It uses only stable ids through gpui-agent: wait for `setup-solo`, press it, wait for `new-tp-name`, and assert it visible. It has no fixed coordinates, OS key injection, sign-in step, or send step, so it can run as `just e2e <target> machine-setup` on the supported targets.
