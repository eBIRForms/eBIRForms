# e2e smoke on ios

App 6169a30e, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10949 |  |  |
| 2 | setup-start | pass | 733 |  |  |
| 3 | sign-up | pass | 24024 |  |  |
| 4 | tax-year | pass | 7711 |  |  |
| 5 | profile-facts | pass | 55 |  |  |
| 6 | navigate | pass | 2872 |  |  |
| 7 | open-2551q | pass | 3231 |  |  |
| 8 | money-boxes | pass | 16438 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 9895 |  |  |
| 10 | delete-row | pass | 14112 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 30122 |  |  |
| 13 | birth-date | pass | 8647 |  |  |
| 14 | sign-out | pass | 3550 |  |  |
