# e2e smoke on windows

App ee19da6e, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5808 |  |  |
| 2 | setup-start | pass | 628 |  |  |
| 3 | sign-up | pass | 6942 |  |  |
| 4 | tax-year | pass | 4093 |  |  |
| 5 | navigate | pass | 8622 |  |  |
| 6 | open-2551q | pass | 9094 |  |  |
| 7 | money-boxes | pass | 16368 |  |  |
| 8 | sheet-press | pass | 10966 |  |  |
| 9 | delete-row | pass | 11574 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | pass | 22346 |  |  |
| 12 | birth-date | pass | 3536 |  |  |
| 13 | sign-out | pass | 2882 |  |  |
