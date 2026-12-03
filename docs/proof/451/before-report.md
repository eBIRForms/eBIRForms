# e2e smoke on linux

App c1f77550, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5276 |  |  |
| 2 | setup-start | pass | 592 |  |  |
| 3 | sign-up | pass | 10017 |  |  |
| 4 | tax-year | pass | 6918 |  |  |
| 5 | queue | fail | 26010 | s27a | wait_until timed out: node `fp-pill-count` exists but should be absent [screenshot](12-queue/failure.png) |
