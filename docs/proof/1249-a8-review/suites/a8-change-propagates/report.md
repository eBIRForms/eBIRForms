# e2e a8-change-propagates on windows

App d59731f1, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 8797 |  |  |
| 2 | setup-finish | pass | 1397 |  |  |
| 3 | open-profile | pass | 1649 |  |  |
| 4 | edit-address | pass | 8255 |  |  |
| 5 | saved-line | pass | 3193 |  |  |
| 6 | fresh-device | pass | 164 |  |  |
| 7 | sign-out | pass | 3258 |  |  |
| 8 | return-sign-in | pass | 4099 |  |  |
| 9 | open-profile-again | pass | 1528 |  |  |
| 10 | values-arrived | pass | 3909 |  |  |
