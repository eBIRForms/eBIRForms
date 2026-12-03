# e2e 527-server-ended-gate on macos

App 60fe2443, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5096 |  |  |
| 2 | setup-start | pass | 601 |  |  |
| 3 | sign-up | pass | 8136 |  |  |
| 4 | tax-year | pass | 7386 |  |  |
| 5 | open-2551q | pass | 2050 |  |  |
| 6 | prepare-queue | pass | 28408 |  |  |
| 7 | queue-return | pass | 1746 |  |  |
| 8 | jobs-open | pass | 1745 |  |  |
| 9 | jobs-queued-proof | pass | 230 |  |  |
| 10 | server-ends-session | pass | 22 |  |  |
| 11 | gate-over-jobs | pass | 22802 |  |  |
