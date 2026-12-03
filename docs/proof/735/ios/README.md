# iPhone smoke proof for #735

Run at app commit `e0fea340` on an iPhone 17 Pro simulator (iOS 26.5), with gpui-agent-cli 0.5.0 and the NSH kit at `88cc9f24`. The run used the exact mock-account command:

```sh
just e2e ios smoke --accounts mock --allow-send --record
```

The runner pinned sign-in to the loopback mock account server, signed in only as its invented mock account, used a per-run rooms-mode device folder and scratch database (both removed by the runner), and ran with `BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1`. Mock mode deliberately sets `BIR_AUTH_BYPASS=0`; no production sign-in, production relay, live SFTP, real BIR, or store Submit was used.

## Run table

| # | recipe | result | ms | note |
|---|---|---|---:|---|
| 1 | sign-in-mock-fresh | pass | 13825 |  |
| 2 | setup-start | pass | 1677 |  |
| 3 | sign-up | pass | 26521 | no iOS sign-up gap |
| 4 | tax-year | pass | 13341 |  |
| 5 | navigate | pass | 3465 |  |
| 6 | open-2551q | pass | 3897 |  |
| 7 | money-boxes | pass | 18942 | fallback: host lacks `system.keyboard_hide`; #806 stays open |
| 8 | sheet-press | pass | 12310 |  |
| 9 | delete-row | pass | 14905 | `$table` resolved after the first wait |
| 10 | queue-send | pass | 41608 | dry-run send only |
| 11 | queue | pass | 33230 |  |
| 12 | birth-date | pass | 9480 |  |
| 13 | sign-out | pass | 5218 |  |

The generated table is in [report.md](report.md), machine-readable results in [report.json](report.json), and each recipe folder holds its receipt, screenshots where produced, and a compressed `recording.mp4` of that recipe (390 px wide, 12 fps; the simulator's original videos were 1206 px wide at a nominal 600 fps).

## Interpretation

There are no failed, skipped, or known-gap recipes. `sign-out`, the old iPhone gap, now passes. `money-boxes` passes only through its fallback, so #806 is not fixed: the pinned gpui-agent kit does not list `system.keyboard_hide` or `system.keyboard_show` for iOS.
