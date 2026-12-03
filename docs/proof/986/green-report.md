# e2e 527-server-ended-gate on macos

App f65fc4b3, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5115 |  |  |
| 2 | setup-start | pass | 617 |  |  |
| 3 | sign-up | pass | 8428 |  |  |
| 4 | tax-year | pass | 6756 |  |  |
| 5 | profile-facts | pass | 55 |  |  |
| 6 | open-2551q | pass | 1967 |  |  |
| 7 | prepare-queue | pass | 17180 |  |  |
| 8 | queue-return | pass | 1879 |  |  |
| 9 | jobs-open | pass | 2131 |  |  |
| 10 | jobs-queued-proof | pass | 207 |  |  |
| 11 | server-ends-session | pass | 1019 |  |  |
| 12 | gate-over-jobs | pass | 33416 |  |  |
