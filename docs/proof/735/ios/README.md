# iPhone smoke proof for #735

Run at app commit `703894e2` (`703894e2c4a4193677c525f20e7cf0225356bce9`) on an iPhone 17 Pro simulator (iOS 26.5), with gpui-agent-cli 0.5.0 and the NSH kit at `c47f05efb2aa2f3f8e6028400a51a060d24e16a6`.

Command:

```sh
just e2e ios smoke --allow-send --record
```

The run used a scratch database (`app.info` reported database `test`, removed by the runner) and:

```sh
BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1
```

No live SFTP, production relay, real BIR, or store Submit was used. The production account server sign-in permission was not needed: `sign-up` is local taxpayer creation and passed with no iOS known gap.

## Run table

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---:|---|---|
| 1 | setup-start | pass | 1859 |  |  |
| 2 | sign-up | pass | 25898 |  |  |
| 3 | tax-year | pass | 13372 |  |  |
| 4 | navigate | pass | 3435 |  |  |
| 5 | open-2551q | pass | 3830 |  |  |
| 6 | money-boxes | pass | 18731 |  | fallback: needs a host listing `system.keyboard_hide` |
| 7 | sheet-press | skipped | 0 |  | no phone variant |
| 8 | delete-row | known gap | 12456 | s10 | `` `node 8170` is disabled ``; see #802 |
| 9 | queue-send | fail | 1419 | s0a | `occluded_by: n395` after the row sheet stayed open |
| 10 | queue | fail | 1419 | s0a | `occluded_by: n395` after the row sheet stayed open |
| 11 | birth-date | fail | 1391 | s1 | `occluded_by: n395` after the row sheet stayed open |
| 12 | sign-out | known gap | 1402 | s1 | `occluded_by: n395`; suite gap text names #450 |

The generated table is in [report.md](report.md), machine-readable results in [report.json](report.json), and each recipe folder holds its receipt, screenshots/failure tree where produced, and `recording.mp4`.

## Failure interpretation

`delete-row` reached the phone row sheet and typed `1000` into the taxable amount. The failure screenshot shows that value visible and the field still focused, while **Delete row** is disabled. Step `s10` therefore failed with `` `node 8170` is disabled ``. This is filed as #802.

Because the sheet could not be deleted/closed, its full-screen enabled button `n395` (`x=0 y=0 w=402 h=874`) remained over the app. The queue, birth-date, and sign-out failures are occlusion cascades from that state, not independent evidence that those flows failed.
