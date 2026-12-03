# e2e sign-out-mock on macos

App 1110c36a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | fail | 21634 | s5 `wait_until gate-code-boxes --timeout-ms 20000` | wait_until timed out: node `gate-code-boxes` not found [screenshot](01-sign-in-mock/failure.png) |
| 2 | sign-out-mock | not run | 0 |  | sign-in-mock failed and the suite needs it |
