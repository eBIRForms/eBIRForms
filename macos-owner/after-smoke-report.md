# e2e smoke on macos

App 90861a4d, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | fail | 3507 | s8 `type set-pin-first $owner_pin` | a press at (600, 509) did not give node 384 the focus: nothing has it [screenshot](01-sign-in-mock-fresh/failure.png) |
| 2 | setup-start | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 3 | sign-up | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 4 | tax-year | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 5 | navigate | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 6 | open-2551q | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 7 | money-boxes | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 8 | sheet-press | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 9 | delete-row | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 10 | queue-send | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 11 | queue | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 12 | birth-date | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
| 13 | sign-out | not run | 0 |  | sign-in-mock-fresh failed and the suite needs it |
