# main baseline 20f9e601 (Apple)

driver: gpui-agent-cli 0.5.0

- app: `20f9e601cb5bea41c42f75b35c25345fcda8a2d0` (`origin/main` when fetched)
- NSH kit beside it: `8c78cfd6d8ffcef260728ad2503d43c3bc9e86bf`
- nsh CLI: `nsh 0.6.1 (8c78cfd)`; stamp matched the pin
- cargo: `cargo 1.99.0 (5f94df478 2026-08-27)`
- iPhone: iPhone 17 Pro, iOS 26.5, erased before the run; the only simulator device left booted
- safety environment: `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1`; no live SFTP, no production relay, scratch database only

## Disk cleanup before the baseline

Free disk was 6.5 GB before cleanup and 42 GB after cleanup. User simulator device data went from 19 GB to 18 MB before the kept iPhone was booted again. The kept iPhone 17 Pro was erased, every other simulator device was deleted, the unused iOS 27.0 runtime was deleted, and user cache contents were removed. The repositories, Cargo cache, Rust toolchains, Xcode, `~/BuwizNsh/tools`, and `~/BuwizNsh/agents` were kept.

## macOS smoke

Command: `just e2e macos smoke --allow-send`

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 767 |  |  |
| 2 | sign-up | pass | 7955 |  |  |
| 3 | tax-year | pass | 6633 |  |  |
| 4 | navigate | pass | 9409 |  |  |
| 5 | open-2551q | pass | 2009 |  |  |
| 6 | money-boxes | pass | 17284 |  |  |
| 7 | sheet-press | skipped | 0 |  | no desktop variant |
| 8 | delete-row | setup | 238 |  | $table: no node matches {"id_regex": "^(fp-table-.+)-add$", "group": 1} |
| 9 | queue | fail | 37865 | s18 `wait_until fp-send-line --timeout-ms 20000 --screenshot` | wait_until timed out: node `fp-send-line` not found [screenshot](macos/09-queue/failure.png) |
| 10 | birth-date | pass | 3872 |  |  |
| 11 | sign-out | known gap | 11943 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: under the mandatory BIR_AUTH_BYPASS=1 there is no lock gate: Log out is pressed (nb-menu-logout) but no locked-screen ever appears, so the wait can never pass in this environment) [screenshot](macos/11-sign-out/failure.png) |

Summary: 7 pass, 1 fail, 1 setup, 1 known gap, 1 skipped. The runner's original table is in `macos/report.md`.

## iPhone smoke

Command: `just e2e ios smoke --allow-send --record`

The iOS development host did not build, so no recipe launched and the runner's report table is empty:

```text
error[E0433]: cannot find `logging` in the crate root
   --> crates/bir-submit/src/ios_storage.rs:367:20
    |
367 |             crate::logging::redact_secrets(&file_name)
    |                    ^^^^^^^ could not find `logging` in the crate root
```

`logging` exists in `bir-core`, not `bir-submit`, on this unmodified main checkout. Because the app never launched:

- sign-up s10 (the ZIP picker) was not reached; there is no main-line iPhone s10 baseline result;
- there is no recording;
- the runner report is `ios/report.md`, with an empty recipe table;
- the build failure is preserved in `ios/app.log`.

## Evidence hygiene

The copied reports and logs had local absolute home paths rewritten to `$HOME` before commit. No recording over 20 MB exists in this evidence set. No product file, recipe, or test was changed.
