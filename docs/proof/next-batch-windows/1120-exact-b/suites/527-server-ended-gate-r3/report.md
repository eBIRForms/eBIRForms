# e2e 527-server-ended-gate on windows

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4662 |  |  |
| 2 | setup-start | pass | 592 |  |  |
| 3 | sign-up | pass | 6510 |  |  |
| 4 | tax-year | pass | 3720 |  |  |
| 5 | profile-facts | pass | 88 |  |  |
| 6 | open-2551q | pass | 1961 |  |  |
| 7 | prepare-queue | pass | 17337 |  |  |
| 8 | queue-return | pass | 1514 |  |  |
| 9 | jobs-open | pass | 1435 |  |  |
| 10 | jobs-queued-proof | pass | 232 |  |  |
| 11 | server-ends-session | pass | 1081 |  |  |
| 12 | gate-over-jobs | pass | 36273 |  |  |
