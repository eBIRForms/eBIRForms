# macOS build and test machine proof

Proof that this Devin machine is ready as an eBIRForms build and test machine.
Captured on 2026-11-29 from branch `try/macos-build-machine-hexuria-mac-1`.

## Machine

- Machine name: Apple Virtual Machine 1
- macOS: 26.6.2 (25G83)
- Xcode: 26.6 (Build version 17F113), selected at `/Applications/Xcode.app/Contents/Developer`
- Free disk after setup and proof builds: 28 GB (26 GiB) available
- Rust in this checkout: rustc 1.99.0 (b940084d7 2026-09-28)
- Cargo in this checkout: cargo 1.99.0 (5f94df478 2026-08-27)
- just: 1.59.0
- nsh: nsh 0.6.1 (8c78cfd)
- NSH pinned ref checked out in `../nsh`: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- buwiz-forms commit built and checked: `608d51bfe19336607e4469a70df2a3c7b1f07436`
- nsh commit the pinned CLI was built from: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- Build folder: `/Users/devin/BuwizNsh/target-nsh`

## Safety configuration

The proof commands were run with:

```sh
BUWIZ_NO_KEYCHAIN=1
EBIR_TEST_ENV=1
BIR_AUTH_BYPASS=1
BIR_SFTP_DRY_RUN=1
```

`BIR_SFTP_LIVE` was not set. These proof steps did not run the app or submit a return; nothing was sent to the real BIR or the production relay.

## Proof results

| Step | Result | Log | Last lines |
| --- | --- | --- | --- |
| `bash scripts/setup-macos.sh` | PASS | [logs/setup-macos.log](logs/setup-macos.log) | `nsh-source /Users/devin/repos/nsh at 8c78cfd`; `nsh nsh 0.6.1 (8c78cfd)`; `All required tooling present` |
| Disk cleanup | PASS | [logs/brew-cleanup.log](logs/brew-cleanup.log) | `This operation has freed approximately 100.9MB of disk space.` |
| `just nsh-check` | PASS | [logs/nsh-check.log](logs/nsh-check.log) | `✓ checked nsh-app-ebirforms (1m 11s, 1 warning: -v shows it)`; `✓ built the Rust crate nsh-app-ebirforms (1m 25s, 1 warning: -v shows it)` |
| `just nsh-build` | PASS | [logs/nsh-build.log](logs/nsh-build.log) | `✓ built the Rust crate nsh-app-ebirforms (1.6s, 1 warning: -v shows it)`; `✓ built App.tsx into .nsh/out (1.2 MB js, 3.6 MB bytecode, 66 assets, 212ms)` |
| Boot iPhone 17 Pro simulator and `xcrun simctl io booted screenshot` | PASS | [logs/iphone-simulator.log](logs/iphone-simulator.log) | `Wrote screenshot to: /Users/devin/machine-proof/iphone-17-pro-booted.png`; `iphone-simulator exit: 0` |

The nonzero-warning text is in [logs/nsh-check-verbose.log](logs/nsh-check-verbose.log) and [logs/nsh-build-verbose.log](logs/nsh-build-verbose.log): existing unused-patch warnings, `page_gate_refusal` dead code in `bir-app-api`, and an `imap-proto v0.10.2` future-incompatibility notice. They did not fail either proof step.

## Visual proof

iPhone 17 Pro screenshot:

![iPhone 17 Pro simulator home screen](iphone-17-pro-screenshot.png)

Desktop proof summary beside the booted simulator:

![Terminal proof summary beside iPhone 17 Pro](desktop-proof-summary.png)

Screen recording: [macos-build-proof.mp4](macos-build-proof.mp4)

## Simulator coverage

The machine has available iOS 26.5 and iOS 27.0 runtimes. Required devices are present:

- iPhone 17 Pro (`405F45A9-B471-47B7-A5D9-E545EA624713`) — booted for the proof
- iPad Pro 13-inch (M5) (`41A2AFE3-9E35-4EE8-BEF0-21AA02B68BC3`, iOS 26.5)
- iPad Pro 13-inch (M5) (`DF9B049C-5D97-4DEB-BEA9-E63ECF1B694D`, iOS 27.0)

Complete inventories: [simctl-devices.txt](simctl-devices.txt), [simctl-runtimes.txt](simctl-runtimes.txt), [machine-info.txt](machine-info.txt). The proof driver is [run-proofs.sh](run-proofs.sh).
