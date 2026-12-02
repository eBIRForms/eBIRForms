# iPhone smoke proof for #735

Run at app commit `9d55267d` (`9d55267d781c587fd6746ab1c2ce393b2a214dd4`) on an iPhone 17 Pro simulator, with gpui-agent-cli 0.5.0 and the NSH kit at `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`.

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
| 1 | sign-in-mock | pass | 6479 |  |  |
| 2 | setup-start | pass | 1714 |  |  |
| 3 | sign-up | pass | 23979 |  | no iOS sign-up gap |
| 4 | tax-year | pass | 15046 |  |  |
| 5 | navigate | pass | 3722 |  |  |
| 6 | open-2551q | pass | 3871 |  |  |
| 7 | money-boxes | pass | 21096 |  | no fallback |
| 8 | sheet-press | pass | 12590 |  | phone variant |
| 9 | delete-row | pass | 14843 |  |  |
| 10 | queue-send | pass | 39011 |  | dry-run send only |
| 11 | queue | pass | 32776 |  |  |
| 12 | birth-date | pass | 9359 |  |  |
| 13 | sign-out | known gap | 13415 | s4 | `locked-screen` did not appear; issue #450: a fresh database has no local PIN or authenticator, and the suite safety rules forbid typing into a PIN box |

The generated table is in [report.md](report.md), machine-readable results in [report.json](report.json), and each recipe folder holds its receipt, screenshots/failure tree where produced, and `recording.mp4`.

## Interpretation

There are no failed or skipped recipes. The remaining known gap is not a regression in this run: Log out reaches the menu action, but a fresh first-run database has no local PIN or authenticator for `endSession` to lock into, and the suite may not type one. That gap remains issue #450.

`money-boxes` no longer uses the fallback. The pinned gpui-agent kit still does not list or implement `system.keyboard_hide`/`system.keyboard_show` on iOS: those operations are Android-only in the plug, and the iOS adapter can report the keyboard frame but has no keyboard show/hide operation. The iOS recipe instead uses UIKit's tap-to-dismiss behavior by pressing the already-selected amended-return radio before continuing; because it is already selected, the press is harmless if the keyboard is not up.

`sheet-press` now has a real phone variant. It waits for the form, opens the Part IV row sheet, presses inside the painted sheet, types at 80 ms, verifies the value, presses Done, and waits for the save.
