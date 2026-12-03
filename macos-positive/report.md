# e2e 527-server-ended-positive on macos

App eeca48cd, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4575 |  |  |
| 2 | setup-start | pass | 623 |  |  |
| 3 | sign-up | pass | 7750 |  |  |
| 4 | tax-year | pass | 6490 |  |  |
| 5 | profile-facts | pass | 84 |  |  |
| 6 | open-2551q | pass | 1873 |  |  |
| 7 | prepare-queue | pass | 16435 |  |  |
| 8 | queue-return | pass | 1532 |  |  |
| 9 | positive-send-arrives | pass | 0 |  |  |
