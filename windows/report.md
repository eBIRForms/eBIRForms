# e2e smoke on windows

App 7fed171e, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5410 |  |  |
| 2 | setup-start | pass | 551 |  |  |
| 3 | sign-up | pass | 6670 |  |  |
| 4 | tax-year | pass | 3734 |  |  |
| 5 | navigate | pass | 8796 |  |  |
| 6 | open-2551q | pass | 8702 |  |  |
| 7 | money-boxes | pass | 15695 |  |  |
| 8 | sheet-press | pass | 10874 |  |  |
| 9 | delete-row | pass | 11322 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | pass | 22605 |  |  |
| 12 | birth-date | pass | 3339 |  |  |
| 13 | sign-out | fail | 22722 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](13-sign-out/failure.png) |
