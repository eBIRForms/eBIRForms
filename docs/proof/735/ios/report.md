# e2e smoke on ios

App e0fea340, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 13825 |  |  |
| 2 | setup-start | pass | 1677 |  |  |
| 3 | sign-up | pass | 26521 |  |  |
| 4 | tax-year | pass | 13341 |  |  |
| 5 | navigate | pass | 3465 |  |  |
| 6 | open-2551q | pass | 3897 |  |  |
| 7 | money-boxes | pass | 18942 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 12310 |  |  |
| 9 | delete-row | pass | 14905 |  |  |
| 10 | queue-send | pass | 41608 |  |  |
| 11 | queue | pass | 33230 |  |  |
| 12 | birth-date | pass | 9480 |  |  |
| 13 | sign-out | pass | 5218 |  |  |
