driver: gpui-agent-cli 0.5.0
recipe: agent-recipes/e2e/machine-proof.json (`machine-proof.wants`)

# Machine setup proof

Proof that this macOS machine is a pinned eBIRForms build and test machine. No keychain, live SFTP, production relay, production account server, real database, or real BIR endpoint was used. The gpui-agent run used a fresh scratch database, reported `"database": "test"`, and removed that database afterwards.

## Commits and build folders

| binary / artifact | source commit | build folder |
|---|---|---|
| `~/BuwizNsh/tools/bin/nsh`, `nsh 0.6.1 (8c78cfd)` | hexuria/nsh `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf` (the `NSH_PINNED_REF`) | `/Users/devin/repos/nsh/target` |
| `nsh/.nsh/out` bundle and bytecode | hexuria/buwiz-forms `608d51bfe19336607e4469a70df2a3c7b1f07436`, with sibling nsh `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf` | `/Users/devin/BuwizNsh/target-nsh` |
| iOS Simulator development host used by the gpui-agent run | the same buwiz-forms and nsh commits | `/Users/devin/BuwizNsh/target-nsh` |

Only one checkout/commit combination was built, so one `CARGO_TARGET_DIR` was correct here. Any before/after comparison must use separate target folders.

## Results

| step | result | log |
|---|---|---|
| `bash scripts/setup-macos.sh` | PASS | `logs/setup-macos.txt` |
| `just nsh-check` | PASS, exit 0 | `logs/nsh-check.txt` |
| `just nsh-build` | PASS, exit 0 | `logs/nsh-build.txt` |
| iPhone 17 Pro boot + `xcrun simctl io booted screenshot` | PASS | `logs/simulator-proof-final.txt` |
| `just e2e check machine-proof` | PASS, 1 recipe validated by gpui-agent-cli 0.5.0 | `logs/gpui-machine-proof-check.txt` |
| `just e2e ios machine-proof --record` | PASS, 1 recipe pass | `logs/gpui-machine-proof-ios.txt` |

`nsh-check` and `nsh-build` pass with the existing warning `page_gate_refusal is never used` in `crates/bir-app-api/src/screen_form_module.rs`; Cargo also reports future incompatibility in upstream `imap-proto v0.10.2`. Those warnings are visible in the verbose warm reruns appended to the same step logs. No new warning was introduced by this proof.

## Machine facts at proof time

- Machine name: `Apple-Virtual-Machine-1` (host `ip-172-16-4-2.us-west-2.compute.internal`)
- macOS 26.6.2 (25G83), Xcode 26.6 (17F113)
- Free disk after the proof: 16 GB (`df -g /`); the warm eBIRForms build folder is retained for future orders
- Available required simulators: iPhone 17 Pro `405F45A9-B471-47B7-A5D9-E545EA624713`; iPad Pro 13-inch (M5) `41A2AFE3-9E35-4EE8-BEF0-21AA02B68BC3` on iOS 26.5 and `DF9B049C-5D97-4DEB-BEA9-E63ECF1B694D` on iOS 27.0

## Artifacts

| file | what it proves |
|---|---|
| `iphone-17-pro-screenshot.png` | the booted iPhone 17 Pro Simulator home screen, captured with `xcrun simctl io booted screenshot` |
| `iphone-17-pro-home.mp4` | a short Simulator screen recording |
| `gpui-machine-proof/001-first-run-setup.png` | gpui-agent saw the first-run setup screen in the real iOS Simulator app |
| `gpui-machine-proof/003-new-taxpayer-form.png` | gpui-agent pressed “Just me or my business” and the New tax profile form appeared |
| `gpui-machine-proof/recording.mp4` | the gpui-agent recipe running in the Simulator |
| `gpui-machine-proof/report.md` / `report.json` | the runner's machine-readable proof report |
| `gpui-machine-proof/run.txt` / `app.txt` | the run and app output with the scratch database cleanup line |

`logs/simulator-screenshot-first-attempt.txt` is retained because a second non-Pro iPhone was booted during the first screenshot attempt; it was shut down and the final screenshot above was retaken with only the iPhone 17 Pro booted.
