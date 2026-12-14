# e2e a8-change-propagates on windows

App 0f30fb04, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 8436 |  |  |
| 2 | setup-finish | pass | 1783 |  |  |
| 3 | open-profile | pass | 1743 |  |  |
| 4 | edit-address | pass | 9046 |  |  |
| 5 | saved-line | pass | 2386 |  |  |
| 6 | fresh-device | pass | 72 |  |  |
| 7 | sign-out | pass | 3350 |  |  |
| 8 | return-sign-in | pass | 4294 |  |  |
| 9 | open-profile-again | pass | 1437 |  |  |
| 10 | values-arrived | pass | 3294 |  |  |
