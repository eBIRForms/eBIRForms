# e2e smoke on ios

App 9d55267d, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 6479 |  |  |
| 2 | setup-start | pass | 1714 |  |  |
| 3 | sign-up | pass | 23979 |  |  |
| 4 | tax-year | pass | 15046 |  |  |
| 5 | navigate | pass | 3722 |  |  |
| 6 | open-2551q | pass | 3871 |  |  |
| 7 | money-boxes | pass | 21096 |  |  |
| 8 | sheet-press | pass | 12590 |  |  |
| 9 | delete-row | pass | 14843 |  |  |
| 10 | queue-send | pass | 39011 |  |  |
| 11 | queue | pass | 32776 |  |  |
| 12 | birth-date | pass | 9359 |  |  |
| 13 | sign-out | known gap | 13415 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: issue #450: a fresh database has no local PIN or authenticator, so Log out cannot lock it, and the suite safety rules forbid typing into a PIN box) [screenshot](12-sign-out/failure.png) |
