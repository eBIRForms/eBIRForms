# e2e smoke on ios

App 5784cf39, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 16133 |  |  |
| 2 | setup-start | pass | 873 |  |  |
| 3 | sign-up | pass | 28842 |  |  |
| 4 | tax-year | pass | 12310 |  |  |
| 5 | profile-facts | pass | 90 |  |  |
| 6 | navigate | pass | 2749 |  |  |
| 7 | open-2551q | pass | 2385 |  |  |
| 8 | money-boxes | pass | 16781 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 10491 |  |  |
| 10 | delete-row | pass | 14063 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 30964 |  |  |
| 13 | birth-date | pass | 8669 |  |  |
| 14 | sign-out | pass | 3485 |  |  |
