driver: gpui-agent-cli 0.5.0
recipe: agent-recipes/e2e/machine-proof.json (`machine-ready.wants`)

# Machine setup proof

macOS build/test machine bring-up for `hexuria/buwiz-forms`, branch `try/machine-setup`.

## Build provenance

- App checkout used for the proof binaries: `608d51bfe19336607e4469a70df2a3c7b1f07436` (`main` at bring-up; the proof branch adds only this recipe and evidence)
- NSH checkout/tool: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`, `nsh 0.6.1 (8c78cfd)`
- Rust build folder: `/Users/devin/BuwizNsh/target-main-608d51bf` (this checkout/commit only)
- Machine: `ip-172-16-5-2.us-west-2.compute.internal` / `Apple Virtual Machine 1`
- macOS 26.6.2 (25G83), Xcode 26.6 (17F113)

Every app run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`, a scratch database, and no `BIR_SFTP_LIVE`.

## Proof results

| Step | Result | Evidence |
| --- | --- | --- |
| `just nsh-check` | PASS | `logs/nsh-check.log` |
| `just nsh-build` | PASS | `logs/nsh-build.log` |
| iPhone 17 Pro Simulator screenshot | PASS | `ios-simulator/iphone-17-pro-home.png`, `logs/simulator-screenshot.log` |
| gpui-agent recipe validation | PASS | `logs/e2e-check-machine-proof.log` |
| `just e2e macos machine-proof` | PASS, 1 recipe | `macos-e2e/report.md`, `macos-e2e/report.json`, `macos-e2e/run.log` |

`nsh-check` passes with the checkout's existing warnings (unused `page_gate_refusal`, unused patch warnings, and the `imap-proto` future-incompatibility note); the verbose rerun in the same log shows them. `app.log` ends with `recipe 'nsh-run-agent' was terminated by signal 2` because the e2e runner stops the app after the pass.

The click step in `macos-e2e/01-machine-ready/receipt.json` is `delivered_unverified`; the following `wait_until new-tp-name` passed and `003-s3.png` shows the resulting New tax profile form.

## gpui-agent proof, macOS

| First-run setup | New tax profile reached |
| --- | --- |
| ![first-run setup](macos-e2e/01-machine-ready/001-s1.png) | ![new tax profile](macos-e2e/01-machine-ready/003-s3.png) |

Recording: `macos-e2e/machine-proof-macos.mp4`.

## iOS Simulator proof

- `ios-simulator/iphone-17-pro-booted.png` — the first capture, taken while the newly booted device was still finishing startup
- `ios-simulator/iphone-17-pro-home.png` — the booted iPhone 17 Pro home screen
- `ios-simulator/iphone-17-pro-screen.mov` — the simulator screen recording
- `logs/simulator-screenshot.log` and `logs/simulator-recording.log`

## Cross-platform recipe

`agent-recipes/e2e/machine-proof.json` selects the same `machine-ready.wants` file on every target. A machine can validate it without launching the app:

```sh
just e2e check machine-proof
```

and run it on a fresh scratch database through gpui-agent with:

```sh
just e2e macos machine-proof
just e2e linux machine-proof
just e2e windows machine-proof
just e2e ios machine-proof
just e2e android machine-proof
```

Only macOS is proven in this folder; the other commands are the portable bring-up check for their machines.
