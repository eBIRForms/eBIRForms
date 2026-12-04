# e2e j6-row3 on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | pass | 1988 |  |  |
| 2 | legacy-unlock-one-pin | pass | 1188 |  |  |
| 3 | r3-hide1 | fail | 415 | reopen | keybinding_unavailable: app not focused (a focused-scope binding needs the OS-focused window; pass activate=true / `--activate` to bring it to front first) [screenshot](03-r3-hide1/failure.png) |
| 4 | r3-back | not run | 0 |  | r3-hide1 failed and the suite needs it |
| 5 | r3-unlock | not run | 0 |  | r3-hide1 failed and the suite needs it |
| 6 | r3-lock2 | not run | 0 |  | r3-hide1 failed and the suite needs it |
| 7 | r3-hide2 | not run | 0 |  | r3-hide1 failed and the suite needs it |
