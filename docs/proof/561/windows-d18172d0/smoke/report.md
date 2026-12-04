# e2e smoke on windows

App d18172d0, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 7086 |  |  |
| 2 | setup-start | pass | 674 |  |  |
| 3 | sign-up | pass | 6691 |  |  |
| 4 | tax-year | pass | 3697 |  |  |
| 5 | profile-facts | pass | 56 |  |  |
| 6 | navigate | pass | 8716 |  |  |
| 7 | open-2551q | pass | 2345 |  |  |
| 8 | money-boxes | pass | 15706 |  |  |
| 9 | sheet-press | pass | 10545 |  |  |
| 10 | delete-row | pass | 11474 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 17796 |  |  |
| 13 | birth-date | pass | 3356 |  |  |
| 14 | sign-out | pass | 2726 |  |  |
