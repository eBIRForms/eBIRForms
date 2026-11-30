driver: gpui-agent-cli 0.5.0

# PR #674 native smoke proof at 2258d13f / c47f05ef

Invented/demo data only. Both runs used `BUWIZ_NO_KEYCHAIN=1`, `EBIR_TEST_ENV=1`, `BIR_AUTH_BYPASS=1` and `BIR_SFTP_DRY_RUN=1`; iOS also received them as `SIMCTL_CHILD_*`. The runner used its own scratch database, no database/data-dir override, dry-run build only, and no production relay or live BIR.

Commands:

```sh
just e2e macos smoke --allow-send
just e2e ios smoke --allow-send --record
```

Revisions:

| fact | commit / version |
|---|---|
| app commit | `2258d13f73745510d199aca8b7c70d71c6ae8d40` |
| app NSH pin | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` |
| installed NSH tool | `nsh 0.6.1 (c47f05e)` = `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` |
| sibling `../nsh` checkout | `c47f05efb2aa2f3f8e6028400a51a060d24e16a6` |
| window-control plug | `365adda2ecfefc9e1c4b8f78be0770274d9798e6` |
| data-plane protocol crate | crates.io `gpui-agent 0.5.0` |

## macOS table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 703 |  |  |
| 2 | sign-up | pass | 7270 |  |  |
| 3 | tax-year | pass | 6053 |  |  |
| 4 | navigate | pass | 8658 |  |  |
| 5 | open-2551q | pass | 1896 |  |  |
| 6 | money-boxes | pass | 16723 |  |  |
| 7 | sheet-press | skipped | 0 |  | no desktop variant |
| 8 | delete-row | setup | 289 |  | $table: no node matches {"id_regex": "^(fp-table-.+)-add$", "group": 1} |
| 9 | queue | fail | 37079 | s18 | `fp-send-line` not found [screenshot](macos/09-queue/failure.png) |
| 10 | birth-date | pass | 4228 |  |  |
| 11 | sign-out | known gap | 11999 | s4 | `locked-screen` not found under mandatory `BIR_AUTH_BYPASS=1` [screenshot](macos/11-sign-out/failure.png) |

## iPhone 17 Pro table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1728 |  |  |
| 2 | sign-up | fail | 19717 | s10 | `new-tp-zip_code-opt-1000` not found [screenshot](ios/02-sign-up/failure.png) |
| 3 | tax-year | not run | 0 |  | sign-up failed and the suite needs it |
| 4 | navigate | not run | 0 |  | sign-up failed and the suite needs it |
| 5 | open-2551q | not run | 0 |  | sign-up failed and the suite needs it |
| 6 | money-boxes | not run | 0 |  | sign-up failed and the suite needs it |
| 7 | sheet-press | not run | 0 |  | sign-up failed and the suite needs it |
| 8 | delete-row | not run | 0 |  | sign-up failed and the suite needs it |
| 9 | queue | not run | 0 |  | sign-up failed and the suite needs it |
| 10 | birth-date | not run | 0 |  | sign-up failed and the suite needs it |
| 11 | sign-out | not run | 0 |  | sign-up failed and the suite needs it |

## iPhone s10 ZIP-picker findings

At s10 the ZIP picker sheet did **not** visibly open. The element tree has `new-tp-zip_code-sheet` at x33 y612 w336 h0 — a zero-height sheet shell — while `new-tp-zip_code-trigger` still reads “ZIP code: nothing chosen”. No `-opt-` rows rendered; the tree contains zero ids matching `-opt-`, so there are no option ids to list. Evidence: [screenshot](ios/02-sign-up/failure.png), [element tree](ios/02-sign-up/failure-tree.json), [recording](ios/02-sign-up/recording.mp4).

## Files

`macos/` and `ios/` hold the runner's `report.md`, `report.json`, `run.log`, redacted `app.log`, screenshots, failure trees, receipts, and the iOS per-recipe recordings. Absolute machine paths in copied text evidence were replaced with `~`.
