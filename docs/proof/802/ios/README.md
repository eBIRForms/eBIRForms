# iPhone proof for #802

Run at app commit `56658e60` (`56658e60e391551f1c06aa60b95cedcc3930da0b`) on an iPhone 17 Pro simulator (iOS 27.0), with gpui-agent-cli 0.5.0 and the NSH kit at `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`.

Command:

```sh
just e2e ios smoke --only setup-start --only sign-up --only tax-year --only delete-row --only queue-send --only queue --only birth-date --allow-send --record
```

`setup-start`, `sign-up` and `tax-year` are the smoke prerequisites that put the app in the state the four requested recipes expect. The requested cascade then ran in smoke order: `delete-row`, `queue-send`, `queue`, `birth-date`.

The run used a scratch database (`app.info` reported database `test`, removed by the runner) and:

```sh
BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1
```

No live SFTP, production relay, real BIR, or store Submit was used.

## Run table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---:|---|---|
| 1 | setup-start | pass | 1719 |  |  |
| 2 | sign-up | pass | 24689 |  |  |
| 3 | tax-year | pass | 15010 |  |  |
| 4 | delete-row | pass | 15489 |  |  |
| 5 | queue-send | pass | 39885 |  |  |
| 6 | queue | pass | 33070 |  |  |
| 7 | birth-date | pass | 9646 |  |  |

The generated table is in [report.md](report.md), machine-readable results in [report.json](report.json), and each recipe folder holds its receipt, screenshots where produced, and `recording.mp4`.

## What the proof shows

`delete-row` now passes on the phone form factor with the amount field still focused when Delete row is pressed. The row sheet closes and the row is removed. `queue-send`, `queue` and `birth-date` then pass in the same run, showing that the occlusion cascade reported in #803 is gone.
