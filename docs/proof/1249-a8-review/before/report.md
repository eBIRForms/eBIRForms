# e2e a8-change-propagates on windows

App 5efd373e, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5725 |  |  |
| 2 | setup-finish | pass | 1476 |  |  |
| 3 | open-profile | pass | 1967 |  |  |
| 4 | edit-address | pass | 8077 |  |  |
| 5 | saved-line | pass | 3432 |  |  |
| 6 | fresh-device | pass | 80 |  |  |
| 7 | sign-out | pass | 3654 |  |  |
| 8 | return-sign-in | fail | 3261 | s8 `type owner-lock-pin $owner_pin` | target_gone: owner-lock-pin [screenshot](08-return-sign-in/failure.png) |
| 9 | open-profile-again | not run | 0 |  | return-sign-in failed and the suite needs it |
| 10 | values-arrived | not run | 0 |  | return-sign-in failed and the suite needs it |
