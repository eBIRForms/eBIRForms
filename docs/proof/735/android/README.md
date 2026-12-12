# Android smoke proof for #735

Two runs at app commit `772ee91a` on an Android emulator (API 35 google_apis/x86_64, Google pixel-class AVD), with gpui-agent-cli 0.5.0. Each run used the exact mock-account command:

```sh
just e2e android smoke --accounts mock
```

The runner pinned sign-in to the loopback mock account server, signed in only as its invented mock account, used a per-run rooms-mode device folder and scratch database (both removed by the runner), and ran with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`. Mock mode deliberately sets `BIR_AUTH_BYPASS=0`; no production sign-in, production relay, live SFTP, real BIR, or store Submit was used. No `--allow-send` and no `--record`: the send row skips by design and the runs produced no recordings.

## Run 1

| # | recipe | result |
|---|---|---|
| 1 | sign-in-mock-fresh | pass |
| 2 | setup-start | pass |
| 3 | sign-up | pass |
| 4 | tax-year | pass |
| 5 | profile-facts | pass |
| 6 | navigate | pass |
| 7 | open-2551q | pass |
| 8 | money-boxes | pass |
| 9 | sheet-press | pass |
| 10 | delete-row | pass |
| 11 | queue-send | skipped (needs --allow-send) |
| 12 | queue | pass |
| 13 | birth-date | pass |
| 14 | sign-out | pass |

## Run 2

| # | recipe | result |
|---|---|---|
| 1 | sign-in-mock-fresh | pass |
| 2 | setup-start | pass |
| 3 | sign-up | pass |
| 4 | tax-year | pass |
| 5 | profile-facts | pass |
| 6 | navigate | pass |
| 7 | open-2551q | pass |
| 8 | money-boxes | pass |
| 9 | sheet-press | pass |
| 10 | delete-row | pass |
| 11 | queue-send | skipped (needs --allow-send) |
| 12 | queue | pass |
| 13 | birth-date | pass |
| 14 | sign-out | pass |

The generated table of run 1 is in [report.md](report.md), its machine-readable results in [report.json](report.json), run 2 in [report-run2.md](report-run2.md) and [report-run2.json](report-run2.json), and each recipe folder holds its redacted receipt (`$HOME` for host-local paths); all folders except `01-sign-in-mock-fresh` and `05-profile-facts` also hold a final screenshot — those two hold receipts only. `queue-send` has no folder: it never runs without `--allow-send`.

## Interpretation

Both runs are identical: 13 pass, 0 fail, 1 skipped. There are no failed and no known-gap recipes. The rows the issue owed an emulator run for pass as written: `sign-up` through sign-up-android.json, `tax-year` through tax-year-android.json with its keyboard_hide steps (that recipe file is named tax-year-narrow.wants on the current main; the reports and receipts here keep the name it ran under), and `delete-row`'s `$table` resolve. The direct row press inside an Android picker sheet stays the documented gpui-agent sheet gap (hexuria/nsh-gpui-agent#13); the queue recipe passes through the picker search and Enter. The older Android proof in this folder ran at the pre-refresh commit `370de144`; this page replaces it at the merged head the issue asks for.
