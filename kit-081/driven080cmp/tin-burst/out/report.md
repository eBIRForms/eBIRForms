# e2e tin-burst on windows

App c7054724, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | fail | 22244 | s7 `wait_until auth-tin --timeout-ms 20000` | wait_until timed out: node `auth-tin` not found [screenshot](01-sign-in-mock/failure.png) |
| 2 | tin-burst | not run | 0 |  | sign-in-mock failed and the suite needs it |
