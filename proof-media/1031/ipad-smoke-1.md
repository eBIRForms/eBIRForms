# e2e smoke on ios

App 4a85fda7, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9757 |  |  |
| 2 | setup-start | pass | 732 |  |  |
| 3 | sign-up | pass | 24043 |  |  |
| 4 | tax-year | pass | 7533 |  |  |
| 5 | profile-facts | pass | 52 |  |  |
| 6 | navigate | pass | 2957 |  |  |
| 7 | open-2551q | pass | 3237 |  |  |
| 8 | money-boxes | pass | 16417 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 9779 |  |  |
| 10 | delete-row | pass | 14129 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 29081 |  |  |
| 13 | birth-date | pass | 8600 |  |  |
| 14 | sign-out | pass | 3424 |  |  |
