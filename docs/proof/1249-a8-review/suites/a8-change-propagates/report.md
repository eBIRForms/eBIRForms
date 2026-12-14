# e2e a8-change-propagates on windows

App 91decead, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5156 |  |  |
| 2 | setup-finish | pass | 1339 |  |  |
| 3 | open-profile | pass | 1650 |  |  |
| 4 | edit-address | pass | 8287 |  |  |
| 5 | saved-line | pass | 2547 |  |  |
| 6 | fresh-device | pass | 80 |  |  |
| 7 | sign-out | pass | 3353 |  |  |
| 8 | return-sign-in | pass | 4265 |  |  |
| 9 | open-profile-again | pass | 1490 |  |  |
| 10 | values-arrived | pass | 3380 |  |  |
