# e2e smoke on windows

App ef86d302, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4426 |  |  |
| 2 | setup-start | pass | 598 |  |  |
| 3 | sign-up | pass | 6563 |  |  |
| 4 | tax-year | pass | 3725 |  |  |
| 5 | navigate | pass | 8388 |  |  |
| 6 | open-2551q | pass | 8821 |  |  |
| 7 | money-boxes | pass | 16294 |  |  |
| 8 | sheet-press | pass | 10984 |  |  |
| 9 | delete-row | pass | 11445 |  |  |
| 10 | queue-send | pass | 23666 |  |  |
| 11 | queue | pass | 26442 |  |  |
| 12 | birth-date | pass | 3540 |  |  |
| 13 | sign-out | fail | 22562 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](13-sign-out/failure.png) |
