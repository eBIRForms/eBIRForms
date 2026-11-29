# e2e smoke on macos

App 2443dcd1, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 745 |  |  |
| 2 | sign-up | pass | 8579 |  |  |
| 3 | tax-year | pass | 6546 |  |  |
| 4 | navigate | pass | 8749 |  |  |
| 5 | open-2551q | pass | 1648 |  |  |
| 6 | money-boxes | pass | 18205 |  |  |
| 7 | sheet-press | skipped | 0 |  | no desktop variant |
| 8 | delete-row | pass | 12991 |  |  |
| 9 | queue-send | pass | 32023 |  |  |
| 10 | queue | pass | 16612 |  |  |
| 11 | birth-date | pass | 4589 |  |  |
| 12 | sign-out | known gap | 11993 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: issue #450: BIR_AUTH_BYPASS=1 leaves no lock screen after Log out) [screenshot](12-sign-out/failure.png) |
