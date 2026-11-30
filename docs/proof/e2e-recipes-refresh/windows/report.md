# e2e smoke on windows

App 40b737b4, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 972 |  |  |
| 2 | sign-up | pass | 7353 |  |  |
| 3 | tax-year | pass | 4358 |  |  |
| 4 | navigate | pass | 9811 |  |  |
| 5 | open-2551q | pass | 9495 |  |  |
| 6 | money-boxes | pass | 17635 |  |  |
| 7 | sheet-press | pass | 11650 |  |  |
| 8 | delete-row | pass | 11716 |  |  |
| 9 | queue-send | pass | 25117 |  |  |
| 10 | queue | pass | 16020 |  |  |
| 11 | birth-date | pass | 3809 |  |  |
| 12 | sign-out | known gap | 11211 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: Log out is refused on a fresh database: endSession requires an admin PIN (or TOTP) for an admin session, and the suite safety rules forbid typing into a PIN box, so no run of this suite can sign out) [screenshot](12-sign-out/failure.png) |
