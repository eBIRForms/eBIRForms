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
| 6 | money-boxes | pass | 18731 |  | fallback: needs a host listing `system.keyboard_hide`; filed as #806 |
| 7 | sheet-press | skipped | 0 |  | no phone variant; filed as #807 |
| 8 | delete-row | known gap | 12456 | s10 | `` `node 8170` is disabled ``; see #802 |
| 9 | queue-send | fail | 1419 | s0a | `occluded_by: n395` — cascade from #802 (the delete-row sheet stayed open) |
| 10 | queue | fail | 1419 | s0a | `occluded_by: n395` — cascade from #802 (the delete-row sheet stayed open) |
| 11 | birth-date | fail | 1391 | s1 | `occluded_by: n395` — cascade from #802 (the delete-row sheet stayed open) |
| 12 | sign-out | fail | 1402 | s1 | `occluded_by: n395` — blocked by #802: the click was refused at the avatar, before Log out |

The generated table is in [report.md](report.md), machine-readable results in [report.json](report.json), and each recipe folder holds its receipt, screenshots/failure tree where produced, and `recording.mp4`.

## Failure interpretation

`delete-row` reached the phone row sheet and typed `1000` into the taxable amount. The failure screenshot shows that value visible and the field still focused, while **Delete row** is disabled. Step `s10` therefore failed with `` `node 8170` is disabled ``. This is filed as #802.

Because the sheet could not be deleted/closed, its full-screen enabled button `n395` (`x=0 y=0 w=402 h=874`) remained over the app. The queue-send, queue, birth-date, and sign-out failures are occlusion cascades from that state — all blocked by #802 — not independent evidence that those flows failed.

One more reading of the delete-row evidence: the failure tree at [08-delete-row/failure-tree.json](08-delete-row/failure-tree.json) records the taxable-amount box with value `"1000\t"` after the s9b Tab — a literal tab character inside the field value. The cause may therefore be the pending Tab/commit (the Tab was never turned into a commit, so the edit never settled and Delete row stayed disabled) and not focus alone.

On the occlusion refusals the click was refused as occluded; gpui-agent reports `delivery_uncertain`, and the queue shows no send.

## Corrections to the machine-generated fields

`report.json` is written by the runner. One hand-correction was made on review, and one field is left as the runner wrote it:

- `sign-out` — hand-corrected: `"status"` now reads `"fail"` and `"known_gap"` names #802. The runner had written `"known gap"` with `"issue #450: BIR_AUTH_BYPASS=1 leaves no lock screen after Log out"`, but the run failed at s1 (`click nb-avatar`, occluded by the row sheet left open), before Log out was ever reached, so the #450 lock-screen gap never applied.
- `delete-row` — left as written: `"known_gap": "gap 1: the row drawer is a sheet on a phone"` is the suite's generic gap text; the concrete issue is #802.
