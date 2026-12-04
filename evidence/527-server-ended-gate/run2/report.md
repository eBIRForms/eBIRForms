# e2e 527-server-ended-gate on windows

App b0c16367, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4594 |  |  |
| 2 | setup-start | pass | 561 |  |  |
| 3 | sign-up | pass | 6529 |  |  |
| 4 | tax-year | pass | 3628 |  |  |
| 5 | profile-facts | pass | 93 |  |  |
| 6 | open-2551q | pass | 2011 |  |  |
| 7 | prepare-queue | pass | 17279 |  |  |
| 8 | queue-return | pass | 1530 |  |  |
| 9 | jobs-open | pass | 1423 |  |  |
| 10 | jobs-queued-proof | pass | 224 |  |  |
| 11 | server-ends-session | pass | 1075 |  |  |
| 12 | gate-over-jobs | pass | 36457 |  |  |
