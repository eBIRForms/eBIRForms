# e2e smoke on ios

App a0fba393, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 13702 |  |  |
| 2 | setup-start | pass | 2202 |  |  |
| 3 | sign-up | pass | 29115 |  |  |
| 4 | tax-year | pass | 15070 |  |  |
| 5 | navigate | pass | 3800 |  |  |
| 6 | open-2551q | pass | 3431 |  |  |
| 7 | money-boxes | pass | 17778 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 12549 |  |  |
| 9 | delete-row | pass | 15173 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | fail | 20965 | eopte | target_gone: fp-election-eight_percent [screenshot](11-queue/failure.png) |
| 12 | birth-date | pass | 9507 |  |  |
| 13 | sign-out | fail | 25066 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](13-sign-out/failure.png) |
