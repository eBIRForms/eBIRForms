# iPhone smoke proof for #735

Run at app commit `cc62b53b` on an iPhone 17 Pro simulator, with gpui-agent-cli 0.5.0 and the NSH kit at `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`. That commit carries no Rust or TSX app change over the `main` commit `9d55267d`; the uncommitted changes during the run were the runner, suite and proof files in this PR.

Command:

```sh
just e2e ios smoke --accounts mock --allow-send --record
```

The runner pinned sign-in to the loopback mock account server, signed in only as its invented mock account, used a per-run rooms-mode device folder and scratch database (both removed by the runner), and ran with:

```sh
BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1
```

Mock mode deliberately sets `BIR_AUTH_BYPASS=0`; no production sign-in, production relay, live SFTP, real BIR, or store Submit was used. The mock sign-in code was supplied only on gpui-agent's stdin and is redacted in the evidence.

## Run table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---:|---|---|
| 1 | sign-in-mock | pass | 6390 |  |  |
| 2 | setup-start | pass | 1670 |  |  |
| 3 | sign-up | pass | 23849 |  | no iOS sign-up gap |
| 4 | tax-year | pass | 13307 |  |  |
| 5 | navigate | pass | 3432 |  |  |
| 6 | open-2551q | pass | 3843 |  |  |
| 7 | money-boxes | pass | 19226 |  | fallback: needs a host listing `system.keyboard_hide`; #806 stays open |
| 8 | sheet-press | pass | 12095 |  | phone variant |
| 9 | delete-row | pass | 14870 |  |  |
| 10 | queue-send | pass | 38755 |  | dry-run send only |
| 11 | queue | pass | 32995 |  |  |
| 12 | birth-date | pass | 9683 |  |  |
| 13 | sign-out | known gap | 13389 | s4 | `locked-screen` did not appear; issue #450: a fresh database has no local PIN or authenticator, and the suite safety rules forbid typing into a PIN box |

The generated table is in [report.md](report.md), machine-readable results in [report.json](report.json), and each recipe folder holds its receipt and screenshots/failure tree where produced. The recordings are not committed; they remain in the run folder named by `report.json` (`$HOME/BuwizNsh/evidence/e2e/ios-20261201-194333/`).

## Interpretation

There are no failed or skipped recipes. The runner still exits nonzero because `sign-out` is a known gap: Log out reaches the menu action, but a fresh first-run database has no local PIN or authenticator for `endSession` to lock into, and the suite may not type one. That gap remains issue #450.

`money-boxes` passes only through its fallback, so #806 is not fixed. The pinned gpui-agent kit does not list `system.keyboard_hide` or `system.keyboard_show` for iOS: those operations are Android-only in the plug, while the iOS adapter can report the keyboard frame but has no keyboard show/hide operation.

`sheet-press` has a real phone variant. It waits for the form, opens Part IV, proves the row exists before scrolling farther, opens the row sheet, presses inside it, types at 80 ms, verifies the value, presses Done, and waits for the save.
