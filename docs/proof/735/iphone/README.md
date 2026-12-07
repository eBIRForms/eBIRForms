# iPhone smoke proof for #735

Two runs at app commit `772ee91a` on the proof-bed iPhone simulator `Upgrade020-iPhone17ProMax` (iPhone 17 Pro Max, iOS 26.5), with gpui-agent-cli 0.5.0. Each run used the exact mock-account command:

```sh
just e2e ios smoke --accounts mock --allow-send
```

The proof-bed helper pinned the run to simulator `35F11655-46FB-4274-A32F-C18C743A8F19`. The runner pinned sign-in to the loopback mock account server, signed in only as its invented mock account, used a per-run rooms-mode device folder and scratch database (both removed by the runner), and ran with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`. Mock mode deliberately sets `BIR_AUTH_BYPASS=0`; no production sign-in, production relay, live SFTP, real BIR, or store Submit was used. `--allow-send` enabled only the suite's guarded dry-run send rehearsal; no `--record` was used, so the runs produced screenshots but no recordings.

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
| 11 | queue-send | pass |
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
| 11 | queue-send | pass |
| 12 | queue | pass |
| 13 | birth-date | pass |
| 14 | sign-out | pass |

The generated table of run 1 is in [report.md](report.md), its machine-readable results in [report.json](report.json), run 2 in [report-run2.md](report-run2.md) and [report-run2.json](report-run2.json), and each recipe folder holds its redacted receipt (`$HOME` for host-local paths) plus `final.png` when that recipe emitted a screenshot. `sign-in-mock-fresh` and the data-plane `profile-facts` recipe emitted no screenshot, so those two folders have receipts only.

## Interpretation

Both runs are identical: 14 pass, 0 fail, 0 skipped. There are no failed and no known-gap recipes. `sign-up` is required and passes as written on iPhone in both runs. `queue-send` passes only inside the runner's explicit dry-run send rehearsal; `queue` then passes after it. This page is the current iPhone half of the issue at merged main `772ee91a`; the older `ios/` folder is the earlier recorded proof shape and is left unchanged.
