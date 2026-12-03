# e2e smoke on ios

App 5784cf39, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9742 |  |  |
| 2 | setup-start | pass | 732 |  |  |
| 3 | sign-up | pass | 23396 |  |  |
| 4 | tax-year | pass | 9170 |  |  |
| 5 | profile-facts | pass | 73 |  |  |
| 6 | navigate | pass | 2573 |  |  |
| 7 | open-2551q | pass | 2691 |  |  |
| 8 | money-boxes | fail | 16535 | s19 | this step scrolled 1 time(s) to reach its target; add 's19' to this suite entry's "may_scroll" if that is intended [screenshot](08-money-boxes/failure.png) |
| 9 | sheet-press | pass | 11311 |  |  |
| 10 | delete-row | pass | 13967 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | fail | 22836 | eoptn | target_gone: fp-frm2551Qv2018:taxRateNA [screenshot](12-queue/failure.png) |
| 13 | birth-date | pass | 8449 |  |  |
| 14 | sign-out | pass | 4097 |  |  |
