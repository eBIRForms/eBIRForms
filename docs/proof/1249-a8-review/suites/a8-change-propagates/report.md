# e2e a8-change-propagates on windows

App c5ecb909, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 9773 |  |  |
| 2 | setup-finish | pass | 1744 |  |  |
| 3 | open-profile | pass | 1924 |  |  |
| 4 | edit-address | pass | 9207 |  |  |
| 5 | saved-line | pass | 2391 |  |  |
| 6 | fresh-device | pass | 88 |  |  |
| 7 | sign-out | pass | 3594 |  |  |
| 8 | return-sign-in | pass | 4046 |  |  |
| 9 | open-profile-again | pass | 1591 |  |  |
| 10 | values-arrived | pass | 3466 |  |  |
