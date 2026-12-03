# e2e smoke on macos

App 30e95c1a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4656 |  |  |
| 2 | setup-start | pass | 577 |  |  |
| 3 | sign-up | pass | 7595 |  |  |
| 4 | tax-year | pass | 6108 |  |  |
| 5 | navigate | pass | 8375 |  |  |
| 6 | open-2551q | pass | 1873 |  |  |
| 7 | money-boxes | pass | 17073 |  |  |
| 8 | sheet-press | pass | 11123 |  |  |
| 9 | delete-row | pass | 12435 |  |  |
| 10 | queue-send | pass | 32608 |  |  |
| 11 | queue | pass | 30134 |  |  |
| 12 | birth-date | pass | 4612 |  |  |
| 13 | sign-out | pass | 3049 |  |  |
