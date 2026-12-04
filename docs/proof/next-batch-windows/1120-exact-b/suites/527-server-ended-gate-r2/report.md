# e2e 527-server-ended-gate on windows

App c5c5592b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4586 |  |  |
| 2 | setup-start | pass | 641 |  |  |
| 3 | sign-up | pass | 6641 |  |  |
| 4 | tax-year | pass | 3735 |  |  |
| 5 | profile-facts | pass | 92 |  |  |
| 6 | open-2551q | pass | 2018 |  |  |
| 7 | prepare-queue | pass | 17144 |  |  |
| 8 | queue-return | pass | 1547 |  |  |
| 9 | jobs-open | pass | 1354 |  |  |
| 10 | jobs-queued-proof | pass | 234 |  |  |
| 11 | server-ends-session | pass | 1086 |  |  |
| 12 | gate-over-jobs | pass | 34689 |  |  |
