# e2e smoke on ios

App 6169a30e, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9366 |  |  |
| 2 | setup-start | pass | 697 |  |  |
| 3 | sign-up | pass | 23593 |  |  |
| 4 | tax-year | pass | 7086 |  |  |
| 5 | profile-facts | pass | 73 |  |  |
| 6 | navigate | pass | 2946 |  |  |
| 7 | open-2551q | pass | 3190 |  |  |
| 8 | money-boxes | pass | 16318 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 9813 |  |  |
| 10 | delete-row | pass | 14093 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 30316 |  |  |
| 13 | birth-date | pass | 8516 |  |  |
| 14 | sign-out | pass | 3549 |  |  |
