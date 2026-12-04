# e2e 527-server-ended-gate on macos

App 60fe2443, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4790 |  |  |
| 2 | setup-start | pass | 715 |  |  |
| 3 | sign-up | pass | 8082 |  |  |
| 4 | tax-year | pass | 6671 |  |  |
| 5 | open-2551q | pass | 2117 |  |  |
| 6 | prepare-queue | pass | 28577 |  |  |
| 7 | queue-return | pass | 1625 |  |  |
| 8 | jobs-open | pass | 1667 |  |  |
| 9 | jobs-queued-proof | pass | 203 |  |  |
| 10 | server-ends-session | pass | 13 |  |  |
| 11 | gate-over-jobs | fail | 90145 | s1 `wait_until gate-start visible=true --timeout-ms 90000 --screenshot` | wait_until timed out: node `gate-start` not found [screenshot](11-gate-over-jobs/failure.png) |
