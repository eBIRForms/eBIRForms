# e2e smoke on windows

App fb6a129d, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4495 |  |  |
| 2 | setup-start | pass | 741 |  |  |
| 3 | sign-up | pass | 7426 |  |  |
| 4 | tax-year | pass | 4208 |  |  |
| 5 | profile-facts | pass | 67 |  |  |
| 6 | navigate | pass | 10217 |  |  |
| 7 | open-2551q | pass | 2590 |  |  |
| 8 | money-boxes | pass | 18218 |  |  |
| 9 | sheet-press | pass | 12865 |  |  |
| 10 | delete-row | pass | 12424 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 19401 |  |  |
| 13 | birth-date | pass | 4079 |  |  |
| 14 | sign-out | pass | 3111 |  |  |
