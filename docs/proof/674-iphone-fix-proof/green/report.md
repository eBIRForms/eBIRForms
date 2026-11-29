# e2e 674-iphone on ios

App e7b3b7ac, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 650 |  |  |
| 2 | signup-caret | pass | 23043 |  |  |
| 3 | tax-year | pass | 8241 |  |  |
| 4 | open-2551q | pass | 2656 |  |  |
| 5 | amount-caret | fail | 7216 | s6 | node `fp-frm2551Qv2018:txt16` value: expected "500.25", got Some("52500.") [screenshot](05-amount-caret/failure.png) |
| 6 | back-home | pass | 1530 |  |  |
| 7 | navigate | pass | 2408 |  |  |
