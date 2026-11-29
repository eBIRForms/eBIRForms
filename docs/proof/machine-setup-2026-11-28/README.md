# Build-machine setup proof, 2026-11-28

Machine: `ip-172-16-5-2.us-west-2.compute.internal`, macOS 26.6.2 (25G83), Xcode 26.6 (17F113).

The app checkout was `main` commit `608d51bfe19336607e4469a70df2a3c7b1f07436` when every binary used here was built. The sibling NSH checkout and the installed `nsh` CLI were both pinned at `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`; `nsh --version` printed `nsh 0.6.1 (8c78cfd)`. gpui-agent was the pinned prebuilt `gpui-agent-cli 0.5.0`.

Every app run used `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; the gpui-agent end-to-end run also verified through the data plane that the scratch database answered `"database": "test"`. No live SFTP or production relay variable was set.

## Results

| Proof | Result | Log tail |
| --- | --- | --- |
| `bash scripts/setup-macos.sh` | PASS | `All required tooling present` |
| `just nsh-check` | PASS | `✓ checked nsh-app-ebirforms`; `✓ built the Rust crate nsh-app-ebirforms` |
| `just nsh-build` | PASS | `✓ built the Rust crate nsh-app-ebirforms`; `✓ built App.tsx into .nsh/out (1.2 MB js, 3.6 MB bytecode, 66 assets)` |
| iPhone 17 Pro boot and screenshot | PASS | `Wrote screenshot to: …/iphone-17-pro.png` |
| gpui-agent recipe validation | PASS | `machine-proof.json: 1 recipes, 1 files validated by gpui-agent-cli 0.5.0, 0 problem(s)` |
| gpui-agent recipe run, macOS desktop | PASS | `recipe machine-proof pass`; `app.info database test` |

The non-verbose check/build commands pass but report one Rust warning; verbose logs identify it as the existing `page_gate_refusal` dead-code warning in `crates/bir-app-api/src/screen_form_module.rs`. Cargo also prints unused-patch warnings for optional NSH patches and a future-incompatibility note for upstream `imap-proto v0.10.2`.

Runtime `*.log` files are not committed here because this repository intentionally ignores runtime logs. The full untouched logs remain on the machine under `$HOME/BuwizNsh/machine-proof/20261128-163116/`; each step has its own file and no proof log was overwritten.

## gpui-agent cross-platform recipe

This proof adds two files:

- `agent-recipes/machine-proof.json` — the platform-independent window-plane recipe: first-run setup appears, “Just me or my business” is pressed, and the New taxpayer form opens.
- `agent-recipes/e2e/machine-proof.json` — the suite wrapper, so any machine can run the same proof as `just e2e <target> machine-proof` with `<target>` one of the runner's supported platforms.

The macOS run passed in 826 ms after the first agent-feature host build. `e2e/machine-proof-receipt.json` is gpui-agent's receipt; `e2e/report.md` and the two `macos-*.png` files are the run's evidence.

## Simulator media

- `iphone-17-pro.png` — explicit screenshot of the required iPhone 17 Pro simulator (`405F45A9-B471-47B7-A5D9-E545EA624713`).
- `iphone-17-pro-settings.mov` — the one screen recording: 10.36 seconds of that simulator opening Settings, H.264, 1206×2622.
- `iphone-booted.png` — output of the literal requested `xcrun simctl io booted screenshot` command. Two other iPhone simulators were already booted on this shared machine, so `booted` did not deterministically select the iPhone 17 Pro; the explicit-UDID screenshot above is the device-specific proof.
