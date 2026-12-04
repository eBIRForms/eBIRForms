# e2e 527-server-ended-gate on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4695 |  |  |
| 2 | setup-start | pass | 582 |  |  |
| 3 | sign-up | pass | 6553 |  |  |
| 4 | tax-year | pass | 3715 |  |  |
| 5 | profile-facts | pass | 82 |  |  |
| 6 | open-2551q | pass | 2195 |  |  |
| 7 | prepare-queue | pass | 16902 |  |  |
| 8 | queue-return | pass | 1534 |  |  |
| 9 | jobs-open | pass | 1394 |  |  |
| 10 | jobs-queued-proof | pass | 234 |  |  |
| 11 | server-ends-session | pass | 1172 |  |  |
| 12 | gate-over-jobs | pass | 34663 |  |  |
