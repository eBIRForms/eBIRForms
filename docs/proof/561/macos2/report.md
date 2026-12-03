# e2e smoke on macos

App 5784cf39, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4917 |  |  |
| 2 | setup-start | pass | 588 |  |  |
| 3 | sign-up | pass | 7964 |  |  |
| 4 | tax-year | pass | 6513 |  |  |
| 5 | profile-facts | pass | 92 |  |  |
| 6 | navigate | pass | 8663 |  |  |
| 7 | open-2551q | pass | 1882 |  |  |
| 8 | money-boxes | pass | 16603 |  |  |
| 9 | sheet-press | pass | 11079 |  |  |
| 10 | delete-row | pass | 12503 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 18679 |  |  |
| 13 | birth-date | pass | 4620 |  |  |
| 14 | sign-out | pass | 2886 |  |  |
