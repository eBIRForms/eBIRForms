# e2e smoke on windows

App 7d9b3107, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1390 |  |  |
| 2 | sign-up | pass | 8657 |  |  |
| 3 | tax-year | pass | 4425 |  |  |
| 4 | navigate | pass | 9839 |  |  |
| 5 | open-2551q | pass | 9603 |  |  |
| 6 | money-boxes | pass | 17883 |  |  |
| 7 | sheet-press | pass | 11795 |  |  |
| 8 | delete-row | pass | 11895 |  |  |
| 9 | queue-send | pass | 24821 |  |  |
| 10 | queue | pass | 16342 |  |  |
| 11 | birth-date | pass | 4052 |  |  |
| 12 | sign-out | known gap | 11178 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: Log out is refused on a fresh database: endSession requires an admin PIN (or TOTP) for an admin session, and the suite safety rules forbid typing into a PIN box, so no run of this suite can sign out) [screenshot](12-sign-out/failure.png) |
