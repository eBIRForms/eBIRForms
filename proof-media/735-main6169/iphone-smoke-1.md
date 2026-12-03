# e2e smoke on ios

App 6169a30e, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 10290 |  |  |
| 2 | setup-start | pass | 626 |  |  |
| 3 | sign-up | pass | 22801 |  |  |
| 4 | tax-year | pass | 8373 |  |  |
| 5 | profile-facts | pass | 97 |  |  |
| 6 | navigate | pass | 2407 |  |  |
| 7 | open-2551q | pass | 2926 |  |  |
| 8 | money-boxes | pass | 16798 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 11093 |  |  |
| 10 | delete-row | pass | 14002 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | fail | 22234 | eoptn | target_gone: fp-frm2551Qv2018:taxRateNA [screenshot](12-queue/failure.png) |
| 13 | birth-date | pass | 8366 |  |  |
| 14 | sign-out | pass | 3973 |  |  |
