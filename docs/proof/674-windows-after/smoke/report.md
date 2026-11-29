# e2e smoke on windows

App e7b3b7ac, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 649 |  |  |
| 2 | sign-up | pass | 6962 |  |  |
| 3 | tax-year | pass | 3642 |  |  |
| 4 | navigate | pass | 8414 |  |  |
| 5 | open-2551q | pass | 8736 |  |  |
| 6 | money-boxes | pass | 16986 |  |  |
| 7 | sheet-press | pass | 11555 |  |  |
| 8 | delete-row | pass | 4274 |  |  |
| 9 | queue | pass | 13375 |  |  |
| 10 | birth-date | pass | 3445 |  |  |
| 11 | sign-out | known gap | 11050 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: Log out is refused on a fresh database: endSession requires an admin PIN (or TOTP) for an admin session, and the suite safety rules forbid typing into a PIN box, so no run of this suite can sign out) [screenshot](11-sign-out/failure.png) |
