# Linux + Android build-machine proof

Machine `devin-box`, Ubuntu 22.04.5 LTS. App checkout `hexuria/buwiz-forms` main commit `608d51bfe19336607e4469a70df2a3c7b1f07436`; the Android binaries in this proof were built from that commit. The added recipe files do not change app code.

Safety: every app run was a test/dry-run build (`EBIR_TEST_ENV=1`, `BUWIZ_NO_KEYCHAIN=1`, `BIR_SFTP_DRY_RUN=1`; agent runs also `BIR_AUTH_BYPASS=1`). `BIR_SFTP_LIVE` was never set. The mock account server stayed on `127.0.0.1:3008`; nothing was exposed publicly or sent to the real BIR or production relay.

## Result

- Hardware acceleration: PASS. `/dev/kvm` exists (`crw-rw---- 1 root kvm`), 16 CPU virtualization flags, and `emulator -accel-check` says `KVM (version 12) is installed and usable.`
- Emulator boot: PASS, 102 seconds, Android 15 x86_64.
- NSH: PASS, `nsh 0.6.1 (8c78cfd)`, sibling checkout pinned at `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`.
- Workspace tests: PASS, 4177 passed, 0 failed, 24 ignored, using the mandated test environment.
- Manual Android launch: PASS. `android-first-screen.png` is the first screen captured with `adb exec-out screencap -p` after the exact requested `nsh run --target android --port 8792` proof.
- gpui-agent proof: PASS with `gpui-agent-cli 0.5.0`. The cross-platform suite `agent-recipes/e2e/machine-ready.json` ran on Android: `machine-ready` passed in 3.760 s.

## gpui-agent evidence

- `machine-ready-setup.png`: first-run setup before the press.
- `machine-ready-new-tax-profile.png`: the New tax profile screen after the press.
- `machine-ready-recording-taps.mp4`: the screen recording with a blue tap marker at the semantic press target.
- `machine-ready-recording-raw.mp4`: the unmodified `adb shell screenrecord` evidence. Android's physical “show touches” overlay does not display gpui-agent's virtual/semantic presses, so the tap-marked copy is an annotation of that raw recording, not a replacement for it.
- `e2e-report.md`, `e2e-report.json`, `e2e-run.log`, `machine-ready-receipt.json`: the runner's own evidence.

Run the same check on another target with:

```sh
just e2e <target> machine-ready
```

On this Ubuntu 22.04 machine's Android emulator, use the pinned Ubuntu 24.04 Docker toolchain through the machine-local shim:

```sh
NSH_TOOLS=$HOME/BuwizNsh/agent-shim EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 BIR_SFTP_LIVE= just e2e android machine-ready --record
```

The shim only delegates to the setup-created `~/BuwizNsh/nsh2404.sh`; inside the container it executes the pinned `~/BuwizNsh/tools/bin/nsh`. It does not update NSH or its runtimes. Direct host linking of the agent build is not valid on Ubuntu 22.04 because the current gtk4 Rust bindings require newer GTK4 symbols than Ubuntu 22.04 ships.

## Proof logs

One log per step is kept on the machine in `/home/ubuntu/machine-proof-logs`. Important tails:

### `setup-linux.log` — PASS

```text
    cargo build --locked -p bir-cli
    GPUI_AGENT=1 GPUI_AGENT_TOKEN=<token> ./target/debug/bir serve &
    GPUI_AGENT_TOKEN=<token> gpui-agent hello
    GPUI_AGENT_TOKEN=<token> gpui-agent snapshot --pretty
```

### `setup-linux-nsh.log` — PASS

```text
==> NSH toolchain ready

Add to your shell profile:
  export ANDROID_HOME=/home/ubuntu/Android/Sdk
  export ANDROID_SDK_ROOT=/home/ubuntu/Android/Sdk
```

### `install-valgrind.log` — PASS

```text
Setting up valgrind (1:3.18.1-1ubuntu2) ...
Setting up libc6-dev:amd64 (2.35-0ubuntu3.18) ...
Processing triggers for man-db (2.10.2-1) ...
Processing triggers for libc-bin (2.35-0ubuntu3.13) ...
```

### `proof-just-test-env.log` — PASS

The valid run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1 xvfb-run -a just test`. Its end:

```text
running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

The earlier invalid attempt without the mandated environment is preserved separately as `proof-just-test.log` and failed sign-in-gated tests; it was not overwritten.

### `proof-nsh-check.log` — PASS

```text
✓ checked nsh-app-ebirforms (1m 19s, 1 warning: -v shows it)
✓ built the Rust crate nsh-app-ebirforms (2m 22s, 1 warning: -v shows it)
```

### `emulator-accel-check.log` — PASS

```text
accel:
0
KVM (version 12) is installed and usable.
accel
```

### `mock-account.log` — PASS

```text
Running `target/debug/mock_account`
[mock-account] listening on http://127.0.0.1:3008 (auto-approve: false, email sign-in: on, code: 246810 and up, one per request, code life: 300s, resend after: 300s)
[mock-account] each email sign-in code is printed below as it is sent ("sign-in code for <email>: <code>")
[mock-account] DEVELOPMENT ONLY: no password verification, all state disappears on exit
```

### `adb-reverse.log` — PASS

```text
3008
```

### `nsh-run-android.log` — PASS

```text
✓ built libnsh.so of nsh-app-ebirforms for armeabi-v7a (1m 30s, 4 warnings: -v shows them)
✓ built libnsh.so of nsh-app-ebirforms for arm64-v8a (1m 24s, 4 warnings: -v shows them)
✓ built the Android development host (11.1s)
✓ installed the Android development host on emulator-5554 (8.5s)
• Android Emulator (sdk_gphone64_x86_64) connected, build 1
```

### `gpui-agent-machine-ready-e2e-docker3.log` — PASS

```text
2026-11-29T01:38:21.903Z	recipe	machine-ready	pass	3760ms
2026-11-29T01:38:22.273Z	stop	app	stopped	367ms
2026-11-29T01:38:22.317Z	close	android	the app stopped on the device	43ms
2026-11-29T01:38:22.317Z	clean	/home/ubuntu/BuwizNsh/agents/e2e-android-20261129-013808.db	scratch database removed	0ms
e2e machine-ready on android: 1 pass. Report: /home/ubuntu/BuwizNsh/evidence/e2e/android-20261129-013808/report.md
```
