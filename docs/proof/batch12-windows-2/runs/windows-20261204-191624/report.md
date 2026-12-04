# e2e j6-row3 on windows

App b64af2d3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | legacy-unlock-sign-in | fail | 21502 | s5 `wait_until gate-code-boxes --timeout-ms 20000` | wait_until timed out: node `gate-code-boxes` not found [screenshot](01-legacy-unlock-sign-in/failure.png) |
| 2 | legacy-unlock-one-pin | not run | 0 |  | legacy-unlock-sign-in failed and the suite needs it |
| 3 | r3-hide1 | not run | 0 |  | legacy-unlock-sign-in failed and the suite needs it |
| 4 | r3-back | not run | 0 |  | legacy-unlock-sign-in failed and the suite needs it |
| 5 | r3-unlock | not run | 0 |  | legacy-unlock-sign-in failed and the suite needs it |
| 6 | r3-lock2 | not run | 0 |  | legacy-unlock-sign-in failed and the suite needs it |
| 7 | r3-hide2 | not run | 0 |  | legacy-unlock-sign-in failed and the suite needs it |
