# e2e smoke on ios

App db379a49, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10234 |  |  |
| 2 | setup-start | pass | 660 |  |  |
| 3 | sign-up | pass | 23101 |  |  |
| 4 | tax-year | pass | 8250 |  |  |
| 5 | profile-facts | pass | 51 |  |  |
| 6 | navigate | pass | 2430 |  |  |
| 7 | open-2551q | pass | 3114 |  |  |
| 8 | money-boxes | pass | 18750 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 10738 |  |  |
| 10 | delete-row | pass | 13604 |  |  |
| 11 | queue-send | pass | 29644 |  |  |
| 12 | queue | pass | 32936 |  |  |
| 13 | birth-date | pass | 8381 |  |  |
| 14 | sign-out | pass | 4042 |  |  |
