# e2e smoke on macos

App 514455be, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4891 |  |  |
| 2 | setup-start | pass | 571 |  |  |
| 3 | sign-up | pass | 7884 |  |  |
| 4 | tax-year | pass | 6390 |  |  |
| 5 | profile-facts | pass | 78 |  |  |
| 6 | navigate | pass | 8492 |  |  |
| 7 | open-2551q | pass | 1826 |  |  |
| 8 | money-boxes | pass | 16788 |  |  |
| 9 | sheet-press | pass | 10645 |  |  |
| 10 | delete-row | pass | 12415 |  |  |
| 11 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 12 | queue | pass | 18198 |  |  |
| 13 | birth-date | pass | 4543 |  |  |
| 14 | sign-out | pass | 2961 |  |  |
