# macOS build-machine setup proof

- Machine: `ip-172-16-4-2.us-west-2.compute.internal`
- macOS: 26.6.2
- Xcode: 26.6 (build 17F113)
- App commit: `608d51bfe19336607e4469a70df2a3c7b1f07436`
- NSH pinned ref: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- NSH checkout: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- nsh tool: `nsh 0.6.1 (8c78cfd)`
- gpui-agent: `gpui-agent-cli 0.5.0`
- Build folder for these proofs: `~/BuwizNsh/target-nsh` (one checkout only; no comparison build)

Safety environment for app runs: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; `BIR_SFTP_LIVE` was never set. The gpui-agent run used a scratch database, reported `"database": "test"`, and removed that database afterwards.

## Required proofs

| proof | result | log tail |
|---|---|---|
| `just nsh-check` | PASS | `✓ checked nsh-app-ebirforms (1m 5s, 1 warning: -v shows it)`; `✓ built the Rust crate nsh-app-ebirforms (1m 17s, 1 warning: -v shows it)`; `exit-code: 0` |
| `just nsh-build` | PASS | `✓ built the Rust crate nsh-app-ebirforms (685ms, 1 warning: -v shows it)`; `✓ built App.tsx into .nsh/out (1.2 MB js, 3.6 MB bytecode, 66 assets, 232ms)`; `exit-code: 0` |
| iPhone 17 Pro Simulator screenshot | PASS | `Wrote screenshot to: /Users/devin/build-machine-proof/artifacts/iphone-17-pro-proof.png`; `exit-code: 0` |

The simulator proof booted iPhone 17 Pro `405F45A9-B471-47B7-A5D9-E545EA624713` (iOS 26.5). Its screenshot is `artifacts/iphone-17-pro-proof.png`.

## gpui-agent cross-platform recipe proof

New suite: `agent-recipes/e2e/machine-ready.json`.

It is deliberately small and portable: every platform can run

```sh
just e2e check machine-ready
just e2e <target> machine-ready
```

where `<target>` is `macos`, `linux`, `windows`, `ios`, or `android`. The suite has no send step and types no secret:

1. `machine-first-run.wants` proves the window plane can launch first-run setup, press **Just me**, and reach the New taxpayer form.
2. `machine-data-plane.json` proves the data plane answers `app.info` and `profile.list`.

Validation with gpui-agent-cli 0.5.0: PASS (`machine-ready.json: 2 recipes, 2 files validated ..., 0 problem(s)`).

Real macOS run: PASS, 2/2 recipes:

| recipe | result | ms |
|---|---|---|
| first-run | pass | 825 |
| data-plane | pass | 96 |

Evidence: `e2e-machine-ready/report.md`, screenshots in `e2e-machine-ready/01-first-run/`, and the screen recording `artifacts/machine-ready-e2e.mp4`.

## Logs

One log per step is kept under `logs/`:

- `setup-macos.log`
- `nsh-check.log`
- `nsh-build.log`
- `simulator-proof.log`
- `gpui-recipe-check.log`
- `gpui-e2e-macos.log`

## Simulators available

iOS 26.5: iPhone 17 Pro, iPhone 17 Pro Max, iPhone 17e, iPhone Air, iPad Pro 13-inch (M5), iPad Pro 11-inch (M5), iPad mini (A17 Pro), iPad Air 13-inch (M4), iPad Air 11-inch (M4), iPad (A16).

iOS 27.0: iPhone 18 Pro, iPhone 18 Pro Max, iPhone 17e, iPhone Air, iPad Pro 13-inch (M5), iPad Pro 11-inch (M5), iPad mini (A17 Pro), iPad Air 13-inch (M4), iPad Air 11-inch (M4), iPad (A16).
