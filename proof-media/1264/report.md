# e2e smoke on macos

App 1086470a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4620 |  |  |
| 2 | setup-start | pass | 605 |  |  |
| 3 | sign-up | pass | 7587 |  |  |
| 4 | tax-year | pass | 6030 |  |  |
| 5 | profile-facts | pass | 77 |  |  |
| 6 | activate-own-tin | pass | 1159 |  |  |
| 7 | navigate | pass | 7950 |  |  |
| 8 | open-2551q | pass | 1718 |  |  |
| 9 | money-boxes | pass | 12429 |  |  |
| 10 | sheet-press | pass | 9461 |  |  |
| 11 | delete-row | pass | 11976 |  |  |
| 12 | queue-send | pass | 25282 |  |  |
| 13 | queue | pass | 30079 |  |  |
| 14 | birth-date | pass | 4852 |  |  |
| 15 | sign-out | pass | 2628 |  |  |
