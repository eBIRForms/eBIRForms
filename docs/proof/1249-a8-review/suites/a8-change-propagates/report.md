# e2e a8-change-propagates on windows

App 8d71c596, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 8275 |  |  |
| 2 | setup-finish | pass | 1300 |  |  |
| 3 | open-profile | pass | 1560 |  |  |
| 4 | edit-address | pass | 9028 |  |  |
| 5 | saved-line | pass | 2216 |  |  |
| 6 | fresh-device | pass | 274 |  |  |
| 7 | sign-out | pass | 3204 |  |  |
| 8 | return-sign-in | pass | 4144 |  |  |
| 9 | open-profile-again | pass | 1826 |  |  |
| 10 | values-arrived | pass | 3601 |  |  |
