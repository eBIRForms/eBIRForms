# e2e smoke on ios

App 4a85fda7, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9153 |  |  |
| 2 | setup-start | pass | 1369 |  |  |
| 3 | sign-up | pass | 22694 |  |  |
| 4 | tax-year | pass | 8322 |  |  |
| 5 | profile-facts | pass | 79 |  |  |
| 6 | navigate | pass | 2402 |  |  |
| 7 | open-2551q | pass | 2941 |  |  |
| 8 | money-boxes | pass | 17199 |  | fallback: needs a host listing system.keyboard_hide |
| 9 | sheet-press | pass | 11148 |  |  |
| 10 | delete-row | pass | 13723 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 28126 |  |  |
| 13 | birth-date | pass | 8307 |  |  |
| 14 | sign-out | pass | 3883 |  |  |
