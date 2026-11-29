# e2e 674-caret-diagnosis on ios

App e7b3b7ac, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1708 |  |  |
| 2 | signup-caret | pass | 23870 |  |  |
| 3 | tax-year | pass | 8296 |  |  |
| 4 | open-2551q | pass | 4090 |  |  |
| 5 | amount-caret | fail | 1018 |  | param `amount` is declared but no step uses $amount [screenshot](05-amount-caret/failure.png) |
