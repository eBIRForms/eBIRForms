# Proof for #771

Functional proof head: `99d570c294d24b9251e53ba2977beee042fc1500`. The first proof-evidence commit was `bf2cd186f`; it added only this proof folder, and the replacement iPhone recording run reports that evidence commit as its app commit. The pinned NSH checkout and tool were `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf` (`nsh 0.6.1 (8c78cfd)`).

Safety environment on app runs: `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1`, `BIR_SFTP_DRY_RUN=1`; scratch databases were removed by the runner. No live SFTP, production relay, or real BIR send was used.

## iOS compile guard

Before the fix, `cargo check --locked -p bir-submit --target aarch64-apple-ios-sim` failed with `E0433: could not find logging in the crate root` ([before log](logs/ios-cargo-check-before.log)). At the proof head the same command passes rc 0 ([log](logs/ios-cargo-check.log)). The iPhone simulator development host also built in the e2e run (`built the development host for the iOS simulator` in [app.log](ios-smoke/app.log)).

## iPhone smoke

Command: `just e2e ios smoke --allow-send --record --out <out>`.

App bf2cd186, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1914 |  |  |
| 2 | sign-up | pass | 23919 |  |  |
| 3 | tax-year | pass | 8193 |  |  |
| 4 | navigate | pass | 3773 |  |  |
| 5 | open-2551q | fail | 8402 | s2 `wait_until new-return-2551Q --timeout-ms 5000` | wait_until timed out: node `new-return-2551Q` not found [screenshot](ios-smoke/05-open-2551q/failure.png) |
| 6 | money-boxes | not run | 0 |  | open-2551q failed and the suite needs it |
| 7 | sheet-press | not run | 0 |  | open-2551q failed and the suite needs it |
| 8 | delete-row | not run | 0 |  | open-2551q failed and the suite needs it |
| 9 | queue | not run | 0 |  | open-2551q failed and the suite needs it |
| 10 | birth-date | not run | 0 |  | open-2551q failed and the suite needs it |
| 11 | sign-out | not run | 0 |  | open-2551q failed and the suite needs it |

The required sign-up proof passes. Its receipt shows the corrected targeted settle steps: `s8f` waited for `new-tp-zip_code-trigger` in 10 ms and `s19y` waited for `new-tp-save` in 7 ms ([receipt](ios-smoke/02-sign-up/receipt.json), [recording](ios-smoke/02-sign-up/recording.mp4)).

The suite then stops at `open-2551q`: the tap on `nb-new` is delivered, but the New return menu never appears on the phone ([failure screenshot](ios-smoke/05-open-2551q/failure.png), [failure tree](ios-smoke/05-open-2551q/failure-tree.json), [recording](ios-smoke/05-open-2551q/recording.mp4)). Because that recipe is required, money-boxes through sign-out are marked not run and queue s5/#746 is not reached. This failure is outside the two changes here: the compile fix only changes a warning path in `bir-submit`, and the recipe change is inside sign-up, which passes.

## macOS smoke

Command: `just e2e macos smoke --allow-send --out <out>`.

App 99d570c2, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 691 |  |  |
| 2 | sign-up | pass | 7196 |  |  |
| 3 | tax-year | pass | 6070 |  |  |
| 4 | navigate | pass | 8581 |  |  |
| 5 | open-2551q | pass | 1967 |  |  |
| 6 | money-boxes | pass | 16918 |  |  |
| 7 | sheet-press | skipped | 0 |  | no desktop variant |
| 8 | delete-row | setup | 271 |  | $table: no node matches {"id_regex": "^(fp-table-.+)-add$", "group": 1} |
| 9 | queue | fail | 36834 | s18 `wait_until fp-send-line --timeout-ms 20000 --screenshot` | wait_until timed out: node `fp-send-line` not found [screenshot](macos-smoke/09-queue/failure.png) |
| 10 | birth-date | pass | 3944 |  |  |
| 11 | sign-out | known gap | 12029 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: under the mandatory BIR_AUTH_BYPASS=1 there is no lock gate: Log out is pressed (nb-menu-logout) but no locked-screen ever appears, so the wait can never pass in this environment) [screenshot](macos-smoke/11-sign-out/failure.png) |

macOS sign-up passes. The delete-row setup, queue validation/send wait, and sign-out lock-screen results match the suite's documented unresolved gaps in `docs/proof/E2E.md`; they are not caused by this branch.

## Static and Rust gates

- `just e2e check smoke`: rc 0, `11 recipes, 30 files validated by gpui-agent-cli 0.5.0, 0 problem(s)` ([log](logs/e2e-check-smoke.log)).
- `just nsh-check`: rc 0 ([log](logs/nsh-check.log)).
- `cargo test --locked --workspace`: rc 0; 76 suites, 4,420 passed, 0 failed, 29 ignored, 28,016 filtered ([log](logs/cargo-test-workspace.log)). The workspace test ran before the recipe-only wait refinement commit; `agent-recipes` and proof documentation are not inputs to the Rust workspace.
- Focused filename-mask tests: 2 passed, 0 failed ([log](logs/bir-submit-logging-test.log)).

## CI change

`.github/workflows/nsh.yml` keeps every existing job name. In the existing macOS job step `The agent feature builds, with one NSH in the host`, after its existing `rustup target add aarch64-apple-ios-sim` and NSH-app simulator check, the branch adds:

```sh
cargo check --locked -p bir-submit --target aarch64-apple-ios-sim
```

That directly compiles the leaf crate's iOS-only `cfg` code on the existing macOS lane.
