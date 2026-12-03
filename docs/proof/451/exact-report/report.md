# e2e smoke on windows

App ef86d302, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 6150 |  |  |
| 2 | setup-start | pass | 1062 |  |  |
| 3 | sign-up | pass | 9550 |  |  |
| 4 | tax-year | pass | 6234 |  |  |
| 5 | navigate | pass | 11096 |  |  |
| 6 | open-2551q | pass | 9492 |  |  |
| 7 | money-boxes | pass | 16275 |  |  |
| 8 | sheet-press | pass | 10770 |  |  |
| 9 | delete-row | pass | 11232 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | pass | 21962 |  |  |
| 12 | birth-date | pass | 3444 |  |  |
| 13 | sign-out | fail | 22591 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](13-sign-out/failure.png) |
