# e2e 527-server-ended-gate on macos

App eeca48cd, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4823 |  |  |
| 2 | setup-start | pass | 599 |  |  |
| 3 | sign-up | pass | 7576 |  |  |
| 4 | tax-year | pass | 6043 |  |  |
| 5 | profile-facts | pass | 61 |  |  |
| 6 | open-2551q | pass | 1977 |  |  |
| 7 | prepare-queue | pass | 16029 |  |  |
| 8 | queue-return | pass | 1678 |  |  |
| 9 | jobs-open | pass | 1579 |  |  |
| 10 | jobs-queued-proof | pass | 213 |  |  |
| 11 | server-ends-session | pass | 1016 |  |  |
| 12 | gate-over-jobs | pass | 32012 |  |  |
| 13 | nothing-sent-after-end | pass | 0 |  |  |
