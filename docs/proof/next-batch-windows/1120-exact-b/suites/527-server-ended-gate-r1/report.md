# e2e 527-server-ended-gate on windows

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4554 |  |  |
| 2 | setup-start | pass | 741 |  |  |
| 3 | sign-up | pass | 6593 |  |  |
| 4 | tax-year | pass | 3733 |  |  |
| 5 | profile-facts | pass | 95 |  |  |
| 6 | open-2551q | pass | 1947 |  |  |
| 7 | prepare-queue | pass | 17352 |  |  |
| 8 | queue-return | pass | 1513 |  |  |
| 9 | jobs-open | pass | 1360 |  |  |
| 10 | jobs-queued-proof | pass | 221 |  |  |
| 11 | server-ends-session | pass | 1147 |  |  |
| 12 | gate-over-jobs | pass | 34385 |  |  |
