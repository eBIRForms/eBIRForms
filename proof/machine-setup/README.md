# macOS build-machine setup proof

Machine label: `hexuria-mac-2` (the operating-system host name is intentionally not committed).
Proof date: 2026-11-29 UTC.

## Exact source revisions

- `hexuria/buwiz-forms`: `608d51bfe19336607e4469a70df2a3c7b1f07436` (`main` at proof time)
- `hexuria/nsh`: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf` (`NSH_PINNED_REF`, detached, unedited)
- `nsh --version`: `nsh 0.6.1 (8c78cfd)`

## Toolchain and safety environment

- macOS 26.6.2 (25G83), Apple Silicon
- Xcode 26.6 (17F113), developer directory `/Applications/Xcode.app/Contents/Developer`
- iOS simulator runtimes available: iOS 26.5 and iOS 27.0
- Rust `cargo 1.99.0 (5f94df478 2026-08-27)`
- Required run environment used for the proof commands: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` was unset.
- `CARGO_INCREMENTAL=0`; the NSH app build cache was `~/BuwizNsh/target-nsh`.

## Proof results

| proof | result | log tail |
|---|---|---|
| `just nsh-check` | PASS, exit 0 | `✓ checked nsh-app-ebirforms (54.0s, 1 warning: -v shows it)`; `✓ built the Rust crate nsh-app-ebirforms (1m 9s, 1 warning: -v shows it)` |
| `just nsh-build` | PASS, exit 0 | `✓ built the Rust crate nsh-app-ebirforms (375ms, 1 warning: -v shows it)`; `✓ built App.tsx into .nsh/out (1.2 MB js, 3.6 MB bytecode, 66 assets, 205ms)` |
| iPhone 17 Pro boot + `xcrun simctl io booted screenshot` | PASS, exit 0 | `iPhone 17 Pro (405F45A9-B471-47B7-A5D9-E545EA624713) (Booted)`; `Wrote screenshot`; `screenshot_rc=0` |

The verbose diagnostic re-run showed the warning text behind the summary: an unused `nsh-bundler` patch warning, `page_gate_refusal` dead code in `bir-app-api`, and a future-incompatibility warning for `imap-proto v0.10.2`. These warnings did not make either proof command fail.

## Files

- `iphone-17-pro-booted.png` — the required booted-simulator screenshot.
- `iphone-17-pro-booted.mov` — a short screen recording of the same booted simulator, opening Settings.

The full command logs are machine-local, one per proof step:

- `/Users/devin/machine-proof/nsh-check/nsh-check.log`
- `/Users/devin/machine-proof/nsh-build/nsh-build.log`
- `/Users/devin/machine-proof/simulator/simulator-screenshot.log`
- `/Users/devin/machine-proof/simulator/simulator-recording.log`

## Available simulators at proof time

iOS 26.5: iPhone 17 Pro, iPhone 17 Pro Max, iPhone 17e, iPhone Air, iPhone 17, iPad Pro 13-inch (M5), iPad Pro 11-inch (M5), iPad mini (A17 Pro), iPad Air 13-inch (M4), iPad Air 11-inch (M4), iPad (A16).

iOS 27.0: iPhone 18 Pro, iPhone 18 Pro Max, iPhone 17e, iPhone Air, iPhone 17, iPad Pro 13-inch (M5), iPad Pro 11-inch (M5), iPad mini (A17 Pro), iPad Air 13-inch (M4), iPad Air 11-inch (M4), iPad (A16).
