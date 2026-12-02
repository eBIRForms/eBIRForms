# e2e smoke on ios

App 4c636c8f, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 6506 |  |  |
| 2 | setup-start | pass | 644 |  |  |
| 3 | sign-up | pass | 22733 |  |  |
| 4 | tax-year | pass | 8325 |  |  |
| 5 | navigate | pass | 2365 |  |  |
| 6 | open-2551q | pass | 3125 |  |  |
| 7 | money-boxes | pass | 18260 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 11080 |  |  |
| 9 | delete-row | pass | 14014 |  |  |
| 10 | queue-send | pass | 40511 |  |  |
| 11 | queue | pass | 31861 |  |  |
| 12 | birth-date | pass | 9007 |  |  |
| 13 | sign-out | pass | 4003 |  |  |
