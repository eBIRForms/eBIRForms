# Build-machine setup proof, 2026-11-28

Machine: `ip-172-16-5-2.us-west-2.compute.internal`, macOS 26.6.2 (25G83), Xcode 26.6 (17F113).

The app checkout was `main` commit `608d51bfe19336607e4469a70df2a3c7b1f07436` when every binary used here was built. The sibling NSH checkout and the installed `nsh` CLI were both pinned at `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`; `nsh --version` printed `nsh 0.6.1 (8c78cfd)`. gpui-agent was the pinned prebuilt `gpui-agent-cli 0.5.0`.

Every app run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; the gpui-agent end-to-end run also verified through the data plane that the scratch database answered `"database": "test"`. No live SFTP or production relay variable was set.

## Results

| Proof | Result | Evidence |
| --- | --- | --- |
| `bash scripts/setup-macos.sh` | PASS | `logs/setup-macos.log` ends with “All required tooling present” |
| `just nsh-check` | PASS | `logs/nsh-check.log`; verbose warnings in `logs/nsh-check-verbose.log` |
| `just nsh-build` | PASS | `logs/nsh-build.log`; verbose warnings in `logs/nsh-build-verbose.log` |
| iPhone 17 Pro boot and screenshot | PASS | `iphone-17-pro.png`, `logs/simulator-boot.log`, `logs/simulator-screenshot.log` |
| gpui-agent recipe validation | PASS | `logs/gpui-e2e-check-machine-proof.log` |
| gpui-agent recipe run, macOS desktop | PASS | `e2e/report.md`, `macos-first-run.png`, `macos-taxpayer-form.png` |

The non-verbose check/build commands pass but report one Rust warning; verbose logs identify it as the existing `page_gate_refusal` dead-code warning in `crates/bir-app-api/src/screen_form_module.rs`. Cargo also prints unused-patch warnings for optional NSH patches and a future-incompatibility note for upstream `imap-proto v0.10.2`.

## gpui-agent cross-platform recipe

This proof adds two files:

- `agent-recipes/machine-proof.json` — the platform-independent window-plane recipe: first-run setup appears, “Just me or my business” is pressed, and the New taxpayer form opens.
- `agent-recipes/e2e/machine-proof.json` — the suite wrapper, so any machine can run the same proof as `just e2e <target> machine-proof` with `<target>` one of the runner's supported platforms.

The macOS run passed in 826 ms after the first agent-feature host build. `e2e/machine-proof-receipt.json` is gpui-agent's receipt.

## Simulator media

- `iphone-17-pro.png` — explicit screenshot of the required iPhone 17 Pro simulator (`405F45A9-B471-47B7-A5D9-E545EA624713`).
- `iphone-17-pro-settings.mov` — the one screen recording: 10.36 seconds of that simulator opening Settings, H.264, 1206×2622.
- `iphone-booted.png` — output of the literal requested `xcrun simctl io booted screenshot` command. Two other iPhone simulators were already booted on this shared machine, so `booted` did not deterministically select the iPhone 17 Pro; the explicit-UDID screenshot above is the device-specific proof.

## Logs

`logs/` keeps one file per step; no proof log was overwritten. `logs/environment.log` has the runtime, simulator-device and installed Rust-target inventory. `logs/disk-cleanup*.log` records the requested Homebrew/cache cleanup steps.
