# e2e smoke on ios

App 2c9a4cee, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12710 |  |  |
| 2 | setup-start | pass | 1741 |  |  |
| 3 | sign-up | pass | 26006 |  |  |
| 4 | tax-year | pass | 13255 |  |  |
| 5 | navigate | pass | 4131 |  |  |
| 6 | open-2551q | pass | 4067 |  |  |
| 7 | money-boxes | pass | 17351 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 12750 |  |  |
| 9 | delete-row | pass | 15339 |  |  |
| 10 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 11 | queue | fail | 21341 | eopte | target_gone: fp-election-eight_percent [screenshot](11-queue/failure.png) |
| 12 | birth-date | pass | 10230 |  |  |
| 13 | sign-out | fail | 24586 | s10 `wait_until gate-start --timeout-ms 20000` | wait_until timed out: node `gate-start` not found [screenshot](13-sign-out/failure.png) |
