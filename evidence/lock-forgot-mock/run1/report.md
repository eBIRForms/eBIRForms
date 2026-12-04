# e2e lock-forgot-mock on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 8761 |  |  |
| 2 | lock-forgot-mock | fail | 7147 | s10 `wait_until lock-forgot-note --timeout-ms 5000 --screenshot` | wait_until timed out: node `lock-forgot-note` not found [screenshot](02-lock-forgot-mock/failure.png) |
| 3 | pin-reset-mails | not run | 0 |  | lock-forgot-mock failed and the suite needs it |
