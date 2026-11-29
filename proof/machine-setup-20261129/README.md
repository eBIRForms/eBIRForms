# macOS build/test machine setup proof

Free disk after proof cleanup: **16 GB** (`df -H /`).

Date: 2026-11-29 UTC (2026-11-28 local machine time).

## Machine

- Machine: `ip-172-16-5-2.us-west-2.compute.internal` — Apple Virtual Machine 1 / VirtualMac2,1, Apple M4 Pro (Virtual), 12 cores, 16 GB memory
- macOS: 26.6.2 (25G83)
- Xcode: 26.6 (17F113), selected at `/Applications/Xcode.app/Contents/Developer`
- iOS Simulator runtimes: iOS 26.5 (23F73), iOS 27.0 (24A434)
- Required devices present: iPhone 17 Pro `405F45A9-B471-47B7-A5D9-E545EA624713`; iPad Pro 13-inch (M5) `41A2AFE3-9E35-4EE8-BEF0-21AA02B68BC3` (iOS 26.5) and `DF9B049C-5D97-4DEB-BEA9-E63ECF1B694D` (iOS 27.0)

## Exact sources and tools

- App checkout: `hexuria/buwiz-forms` main `608d51bfe19336607e4469a70df2a3c7b1f07436`
- NSH checkout: `hexuria/nsh` detached at pinned `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`, clean
- `nsh --version`: `nsh 0.6.1 (8c78cfd)`; installed at `~/BuwizNsh/tools/bin/nsh` by `cargo install --locked --path crates/nsh-cli --root ~/BuwizNsh/tools` from the pinned checkout
- gpui-agent CLI: 0.5.0, installed from the pinned `hexuria/gpui-agent` v0.5.0 macOS arm64 release archive after sha256 verification
- Rust used for the app proof: cargo/rustc 1.99.0; NSH CLI built with the `stable` toolchain required by the pinned NSH checkout
- Agent-host provenance printed by the run: `build: app 608d51bf, nsh 8c78cfd6 beside it, tool nsh 0.6.1 (8c78cfd), cargo 1.99.0`

## Isolation and cleanup

The proof build used one per-checkout Cargo target through a fake HOME: `~/BuwizNsh/job-machine-setup-20261129/home/BuwizNsh/target-nsh`, with the pinned tools symlinked in. It was not shared with any other checkout. The finished proof target (5.8G) was deleted after the run. Earlier, rebuildable Cargo build-script output left by the pinned CLI install (`../nsh/target/release/build`, 3.9G) was also removed. Xcode simulators, simulator devices/data, `~/.cargo`, and `~/.rustup` were not touched.

## Results

| Step | Result | Evidence |
|---|---|---|
| `bash scripts/setup-macos.sh` | PASS | `logs/setup-macos.log` |
| `just nsh-check` | PASS, exit 0; cargo warnings are in `logs/nsh-check-verbose.log` | `logs/nsh-check.log` |
| `just nsh-build` | PASS, exit 0; same warning class as check | `logs/nsh-build.log` |
| Boot iPhone simulator and `xcrun simctl io booted screenshot` | PASS | `media/iphone-simulator-booted.png`, `logs/simulator-screenshot.log` |
| iPhone 17 Pro boot/screenshot/recording | PASS | `media/iphone-17-pro.png`, `media/iphone-17-pro-recording.mov` |
| `gpui-agent recipe validate agent-recipes/e2e/machine-setup.wants` | PASS, 5 steps | `logs/gpui-agent-recipe-validate.log` |
| `just e2e check machine-setup` | PASS, validated by gpui-agent-cli 0.5.0 | `logs/just-e2e-check-machine-setup.log` |
| `just e2e macos machine-setup` | PASS, 1 recipe passed in 1186 ms on a test database | `e2e-macos/report.md`, `logs/e2e-macos-machine-setup.log` |

`just nsh-check` last lines:

```text
✓ checked nsh-app-ebirforms (1m 13s, 1 warning: -v shows it)
✓ built the Rust crate nsh-app-ebirforms (2m 8s, 1 warning: -v shows it)
```

`just nsh-build` last lines:

```text
✓ built the Rust crate nsh-app-ebirforms (320ms, 1 warning: -v shows it)
✓ built App.tsx into .nsh/out (1.2 MB js, 3.6 MB bytecode, 66 assets, 232ms)
```

End-to-end gpui-agent proof last lines:

```text
2026-11-29T00:53:24.775Z	wait	window plane	ready	156481ms
2026-11-29T00:53:24.828Z	wait	data plane	ready	52ms
2026-11-29T00:53:24.880Z	app.info	database	test	51ms
2026-11-29T00:53:26.067Z	recipe	machine-setup	pass	1186ms
2026-11-29T00:53:26.214Z	stop	app	stopped	147ms
2026-11-29T00:53:26.215Z	clean	…/e2e-macos-20261128-165048.db	scratch database removed	0ms
e2e machine-setup on macos: 1 pass.
```

## gpui-agent recipe added

The cross-platform proof recipe is:

- `agent-recipes/e2e/machine-setup.wants` — the recipe itself: first-run setup appears, choose “Just me or my business”, then the New tax profile form appears
- `agent-recipes/e2e/machine-setup.json` — the suite wrapper usable as `just e2e <target> machine-setup` on `macos`, `linux`, `windows`, `ios`, or `android`

The recipe uses semantic ids only. It has no send step, no sign-in step, no secret box interaction, no fixed coordinates, and no OS input injection. The macOS run used the mandatory dry-run environment (`BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, `BIR_SFTP_DRY_RUN=1`) and a scratch database, which the runner removed.

## Screenshots and recording

App, driven through gpui-agent:

- `e2e-macos/01-machine-setup/001-s1.png` — first-run setup
- `e2e-macos/01-machine-setup/002-s2.png` — setup assertion
- `e2e-macos/01-machine-setup/004-s4.png` — New tax profile form

Simulator:

- `media/iphone-simulator-booted.png` — screenshot made with the requested `xcrun simctl io booted screenshot` command
- `media/iphone-17-pro.png` — iPhone 17 Pro screenshot by UDID
- `media/iphone-17-pro-recording.mov` — iPhone 17 Pro screen recording

## Notes

Two iPhone 17 simulators were already booted before this job. The requested `io booted` screenshot command succeeded without shutting them down; the iPhone 17 Pro was then booted and proven separately by UDID. No simulator device or data was erased.

The verbose check log shows existing compile warnings: unused `page_gate_refusal`, unused patch warnings for optional/lockfile graph entries, and an `imap-proto` future-incompatibility warning. They did not fail the proof commands.
