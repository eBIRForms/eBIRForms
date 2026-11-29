# e2e smoke on macos

App be5e007d, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | setup-start | pass | 1033 |  |  |
| 2 | sign-up | pass | 8921 |  |  |
| 3 | tax-year | pass | 6556 |  |  |
| 4 | navigate | pass | 9203 |  |  |
| 5 | open-2551q | pass | 1901 |  |  |
| 6 | money-boxes | pass | 18022 |  |  |
| 7 | sheet-press | skipped | 0 |  | no desktop variant |
| 8 | delete-row | pass | 13138 |  |  |
| 9 | queue-send | fail | 22322 | s27a | wait_until timed out: node `fp-pill-count` exists but should be absent [screenshot](09-queue-send/failure.png) |
| 10 | queue | fail | 16357 | s27a | wait_until timed out: node `fp-pill-count` exists but should be absent [screenshot](10-queue/failure.png) |
| 11 | birth-date | pass | 4644 |  |  |
| 12 | sign-out | known gap | 12332 | s4 `wait_until locked-screen --timeout-ms 10000 --screenshot` | wait_until timed out: node `locked-screen` not found (known gap: issue #450: BIR_AUTH_BYPASS=1 leaves no lock screen after Log out) [screenshot](12-sign-out/failure.png) |
