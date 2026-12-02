# e2e receipt-authenticity on linux

App 9c89eeb6, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 561 |  |  |
| 2 | sign-up | pass | 9853 |  |  |
| 3 | tax-year | pass | 6945 |  |  |
| 4 | queue-send | pass | 24794 |  |  |
| 5 | receipt-authenticity-store | pass | 61 |  |  |
| 6 | receipt-authenticity | pass | 1602 |  |  |
