# e2e smoke on macos

App 30e95c1a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4960 |  |  |
| 2 | setup-start | pass | 620 |  |  |
| 3 | sign-up | pass | 8210 |  |  |
| 4 | tax-year | pass | 7041 |  |  |
| 5 | navigate | pass | 9741 |  |  |
| 6 | open-2551q | pass | 2038 |  |  |
| 7 | money-boxes | pass | 17563 |  |  |
| 8 | sheet-press | pass | 10953 |  |  |
| 9 | delete-row | pass | 12544 |  |  |
| 10 | queue-send | pass | 31773 |  |  |
| 11 | queue | pass | 29768 |  |  |
| 12 | birth-date | pass | 4625 |  |  |
| 13 | sign-out | pass | 2802 |  |  |
