# e2e smoke on ios

App cc62b53b, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 6390 |  |  |
| 2 | setup-start | pass | 1670 |  |  |
| 3 | sign-up | pass | 23849 |  |  |
| 4 | tax-year | pass | 13307 |  |  |
| 5 | navigate | pass | 3432 |  |  |
| 6 | open-2551q | pass | 3843 |  |  |
| 7 | money-boxes | pass | 19226 |  | fallback: needs a host listing system.keyboard_hide |
| 8 | sheet-press | pass | 12095 |  |  |
| 9 | delete-row | pass | 14870 |  |  |
| 10 | queue-send | pass | 38755 |  |  |
| 11 | queue | pass | 32995 |  |  |
| 12 | birth-date | pass | 9683 |  |  |
| 13 | sign-out | known gap | 13389 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: issue #450: a fresh database has no local PIN or authenticator, so Log out cannot lock it, and the suite safety rules forbid typing into a PIN box) [screenshot](12-sign-out/failure.png) |
