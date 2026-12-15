# e2e a8-change-propagates on windows

App 670c7109, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 6892 |  |  |
| 2 | setup-finish | pass | 1436 |  |  |
| 3 | open-profile | pass | 2004 |  |  |
| 4 | edit-address | pass | 8735 |  |  |
| 5 | saved-line | pass | 2510 |  |  |
| 6 | fresh-device | pass | 72 |  |  |
| 7 | sign-out | pass | 3452 |  |  |
| 8 | return-sign-in | pass | 4008 |  |  |
| 9 | open-profile-again | pass | 1774 |  |  |
| 10 | values-arrived | pass | 3374 |  |  |
