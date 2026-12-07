# e2e smoke on android

App 772ee91a, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.rotate, system.keyboard_show, system.keyboard_hide, system.background, system.foreground, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11533 |  |  |
| 2 | setup-start | pass | 2016 |  |  |
| 3 | sign-up | pass | 13833 |  |  |
| 4 | tax-year | pass | 11855 |  |  |
| 5 | profile-facts | pass | 53 |  |  |
| 6 | navigate | pass | 2947 |  |  |
| 7 | open-2551q | pass | 3892 |  |  |
| 8 | money-boxes | pass | 25185 |  |  |
| 9 | sheet-press | pass | 12650 |  |  |
| 10 | delete-row | pass | 20286 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 43723 |  |  |
| 13 | birth-date | pass | 14380 |  |  |
| 14 | sign-out | pass | 4120 |  |  |
