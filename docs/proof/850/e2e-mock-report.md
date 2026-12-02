# e2e receipt-authenticity on linux

App 9c89eeb6, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | fail | 22524 | s7 `wait_until setup-solo --timeout-ms 20000` | wait_until timed out: node `setup-solo` not found [screenshot](01-sign-in-mock-fresh/failure.png) |
| 2 | setup-start | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 3 | sign-up | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 4 | tax-year | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 5 | queue-send | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 6 | receipt-authenticity-store | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 7 | receipt-authenticity | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
