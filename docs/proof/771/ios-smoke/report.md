# e2e smoke on ios

App 99d570c2, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1593 |  |  |
| 2 | sign-up | pass | 24553 |  |  |
| 3 | tax-year | pass | 8374 |  |  |
| 4 | navigate | pass | 3716 |  |  |
| 5 | open-2551q | fail | 8352 | s2 `wait_until new-return-2551Q --timeout-ms 5000` | wait_until timed out: node `new-return-2551Q` not found [screenshot](05-open-2551q/failure.png) |
| 6 | money-boxes | not run | 0 |  | open-2551q failed and the suite needs it |
| 7 | sheet-press | not run | 0 |  | open-2551q failed and the suite needs it |
| 8 | delete-row | not run | 0 |  | open-2551q failed and the suite needs it |
| 9 | queue | not run | 0 |  | open-2551q failed and the suite needs it |
| 10 | birth-date | not run | 0 |  | open-2551q failed and the suite needs it |
| 11 | sign-out | not run | 0 |  | open-2551q failed and the suite needs it |
