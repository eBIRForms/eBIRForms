# e2e smoke on ios

App 5784cf39, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9331 |  |  |
| 2 | setup-start | pass | 678 |  |  |
| 3 | sign-up | pass | 24265 |  |  |
| 4 | tax-year | pass | 7326 |  |  |
| 5 | profile-facts | pass | 73 |  |  |
| 6 | navigate | pass | 2849 |  |  |
| 7 | open-2551q | pass | 4628 |  |  |
| 8 | money-boxes | pass | 18512 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 12566 |  |  |
| 10 | delete-row | pass | 15261 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 35278 |  |  |
| 13 | birth-date | pass | 9759 |  |  |
| 14 | sign-out | pass | 4223 |  |  |
