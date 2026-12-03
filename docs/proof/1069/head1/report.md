# e2e lock-background-ios-suite on ios

App a249eec5, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9645 |  |  |
| 2 | setup-start | pass | 617 |  |  |
| 3 | sign-up | pass | 22801 |  |  |
| 4 | tax-year | pass | 8633 |  |  |
| 5 | open-2551q | pass | 2759 |  |  |
| 6 | lock-background-ios | fail | 33406 | same-room | wait_until timed out: node `form-page` not found [screenshot](06-lock-background-ios/failure.png) |
