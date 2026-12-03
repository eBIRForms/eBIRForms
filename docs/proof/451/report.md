# e2e smoke on linux

App c1f77550, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5225 |  |  |
| 2 | setup-start | pass | 558 |  |  |
| 3 | sign-up | pass | 9989 |  |  |
| 4 | tax-year | pass | 7138 |  |  |
| 5 | profile-facts | pass | 71 |  |  |
| 6 | navigate | pass | 1965 |  |  |
| 7 | open-2551q | pass | 1837 |  |  |
| 8 | money-boxes | pass | 12041 |  |  |
| 9 | sheet-press | pass | 10487 |  |  |
| 10 | delete-row | pass | 10254 |  |  |
| 11 | queue-send | pass | 21593 |  |  |
| 12 | queue | pass | 23412 |  |  |
| 13 | birth-date | pass | 6116 |  |  |
| 14 | sign-out | pass | 2566 |  |  |
