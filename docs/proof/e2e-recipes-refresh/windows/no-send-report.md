# e2e smoke on windows

App 40b737b4, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 678 |  |  |
| 2 | sign-up | pass | 7383 |  |  |
| 3 | tax-year | pass | 4628 |  |  |
| 4 | navigate | pass | 9674 |  |  |
| 5 | open-2551q | pass | 9569 |  |  |
| 6 | money-boxes | pass | 17542 |  |  |
| 7 | sheet-press | pass | 11519 |  |  |
| 8 | delete-row | pass | 11684 |  |  |
| 9 | queue-send | skipped (needs --allow-send) | 0 |  | needs --allow-send |
| 10 | queue | pass | 23242 |  |  |
| 11 | birth-date | pass | 3839 |  |  |
| 12 | sign-out | known gap | 11246 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: Log out is refused on a fresh database: endSession requires an admin PIN (or TOTP) for an admin session, and the suite safety rules forbid typing into a PIN box, so no run of this suite can sign out) [screenshot](12-sign-out/failure.png) |
