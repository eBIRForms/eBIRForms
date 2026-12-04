# e2e receipt-authenticity on linux

App 9af71e87, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5201 |  |  |
| 2 | setup-start | pass | 561 |  |  |
| 3 | sign-up | pass | 9891 |  |  |
| 4 | tax-year | pass | 6944 |  |  |
| 5 | queue-send | pass | 24297 |  |  |
| 6 | receipt-authenticity-store | pass | 59 |  |  |
| 7 | receipt-authenticity | pass | 1572 |  |  |
