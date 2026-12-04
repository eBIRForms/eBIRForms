# e2e 527-server-ended-gate on macos

App c80cebbc, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4662 |  |  |
| 2 | setup-start | pass | 630 |  |  |
| 3 | sign-up | pass | 8016 |  |  |
| 4 | tax-year | pass | 6599 |  |  |
| 5 | profile-facts | pass | 53 |  |  |
| 6 | open-2551q | pass | 2004 |  |  |
| 7 | prepare-queue | pass | 16271 |  |  |
| 8 | queue-return | pass | 1645 |  |  |
| 9 | jobs-open | pass | 1609 |  |  |
| 10 | jobs-queued-proof | pass | 195 |  |  |
| 11 | server-ends-session | pass | 1020 |  |  |
| 12 | gate-over-jobs | pass | 30821 |  |  |
| 13 | nothing-sent-after-end | pass | 0 |  |  |
