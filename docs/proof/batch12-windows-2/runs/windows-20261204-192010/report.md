# e2e j6-row3 on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 1959 |  |  |
| 2 | legacy-unlock-one-pin | pass | 1123 |  |  |
| 3 | r3-hide1 | pass | 1333 |  |  |
| 4 | r3-back | pass | 431 |  |  |
| 5 | r3-unlock | pass | 981 |  |  |
| 6 | r3-lock2 | fail | 29 | lock | binding `keymap.8.ctrl-l` is registered as focused, not global [screenshot](06-r3-lock2/failure.png) |
| 7 | r3-hide2 | not run | 0 |  | r3-lock2 failed and the suite needs it |
