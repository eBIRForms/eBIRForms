# e2e a8-change-propagates on windows

App 18ae7d9c, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 8210 |  |  |
| 2 | setup-finish | pass | 1439 |  |  |
| 3 | open-profile | pass | 1522 |  |  |
| 4 | edit-address | pass | 8104 |  |  |
| 5 | saved-line | pass | 2339 |  |  |
| 6 | fresh-device | pass | 73 |  |  |
| 7 | sign-out | pass | 3202 |  |  |
| 8 | return-sign-in | pass | 3859 |  |  |
| 9 | open-profile-again | pass | 1463 |  |  |
| 10 | values-arrived | pass | 3317 |  |  |
