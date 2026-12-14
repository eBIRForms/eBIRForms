# e2e a8-change-propagates on windows

App d774bd47, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 6516 |  |  |
| 2 | setup-finish | pass | 1249 |  |  |
| 3 | open-profile | pass | 1490 |  |  |
| 4 | edit-address | pass | 7619 |  |  |
| 5 | saved-line | pass | 2192 |  |  |
| 6 | fresh-device | pass | 179 |  |  |
| 7 | sign-out | pass | 3353 |  |  |
| 8 | return-sign-in | pass | 4221 |  |  |
| 9 | open-profile-again | pass | 1488 |  |  |
| 10 | values-arrived | pass | 3306 |  |  |
