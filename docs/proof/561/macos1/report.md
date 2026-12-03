# e2e smoke on macos

App 5784cf39, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4850 |  |  |
| 2 | setup-start | pass | 751 |  |  |
| 3 | sign-up | pass | 8440 |  |  |
| 4 | tax-year | pass | 6612 |  |  |
| 5 | profile-facts | pass | 67 |  |  |
| 6 | navigate | pass | 8721 |  |  |
| 7 | open-2551q | pass | 1913 |  |  |
| 8 | money-boxes | pass | 16972 |  |  |
| 9 | sheet-press | pass | 11109 |  |  |
| 10 | delete-row | pass | 12390 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 18698 |  |  |
| 13 | birth-date | pass | 4643 |  |  |
| 14 | sign-out | pass | 3055 |  |  |
