# e2e a8-change-propagates on windows

App 1bf88457, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5097 |  |  |
| 2 | setup-finish | pass | 1281 |  |  |
| 3 | open-profile | pass | 1693 |  |  |
| 4 | edit-address | pass | 8643 |  |  |
| 5 | saved-line | pass | 2610 |  |  |
| 6 | fresh-device | pass | 94 |  |  |
| 7 | sign-out | pass | 3444 |  |  |
| 8 | return-sign-in | pass | 4133 |  |  |
| 9 | open-profile-again | pass | 1774 |  |  |
| 10 | values-arrived | pass | 4077 |  |  |
