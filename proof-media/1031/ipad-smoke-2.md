# e2e smoke on ios

App f6488875, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9120 |  |  |
| 2 | setup-start | pass | 707 |  |  |
| 3 | sign-up | pass | 23769 |  |  |
| 4 | tax-year | pass | 12138 |  |  |
| 5 | profile-facts | pass | 103 |  |  |
| 6 | navigate | pass | 2972 |  |  |
| 7 | open-2551q | pass | 3036 |  |  |
| 8 | money-boxes | pass | 16307 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 9721 |  |  |
| 10 | delete-row | pass | 14133 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 29146 |  |  |
| 13 | birth-date | pass | 8660 |  |  |
| 14 | sign-out | pass | 3453 |  |  |
