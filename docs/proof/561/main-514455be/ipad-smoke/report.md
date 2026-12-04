# e2e smoke on ios

App 514455be, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9534 |  |  |
| 2 | setup-start | pass | 631 |  |  |
| 3 | sign-up | pass | 23485 |  |  |
| 4 | tax-year | pass | 11890 |  |  |
| 5 | profile-facts | pass | 93 |  |  |
| 6 | navigate | pass | 2740 |  |  |
| 7 | open-2551q | pass | 3029 |  |  |
| 8 | money-boxes | pass | 18805 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 10979 |  |  |
| 10 | delete-row | pass | 14270 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 30168 |  |  |
| 13 | birth-date | pass | 8661 |  |  |
| 14 | sign-out | pass | 3501 |  |  |
