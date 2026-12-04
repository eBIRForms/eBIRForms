# e2e 527-server-ended-gate on macos

App c80cebbc, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4828 |  |  |
| 2 | setup-start | pass | 646 |  |  |
| 3 | sign-up | pass | 8067 |  |  |
| 4 | tax-year | pass | 6253 |  |  |
| 5 | profile-facts | pass | 85 |  |  |
| 6 | open-2551q | pass | 1976 |  |  |
| 7 | prepare-queue | pass | 16422 |  |  |
| 8 | queue-return | pass | 1674 |  |  |
| 9 | jobs-open | pass | 1588 |  |  |
| 10 | jobs-queued-proof | pass | 210 |  |  |
| 11 | server-ends-session | pass | 1014 |  |  |
| 12 | gate-over-jobs | pass | 30805 |  |  |
| 13 | nothing-sent-after-end | pass | 0 |  |  |
