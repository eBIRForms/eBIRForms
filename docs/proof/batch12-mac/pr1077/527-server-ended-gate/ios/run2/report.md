# e2e 527-server-ended-gate on ios

App c80cebbc, gpui-agent-cli 0.5.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 9671 |  |  |
| 2 | setup-start | pass | 1253 |  |  |
| 3 | sign-up | pass | 23629 |  |  |
| 4 | tax-year | pass | 8295 |  |  |
| 5 | profile-facts | pass | 81 |  |  |
| 6 | open-2551q | pass | 2765 |  |  |
| 7 | prepare-queue | pass | 25842 |  |  |
| 8 | queue-return | pass | 1620 |  |  |
| 9 | jobs-open | pass | 2075 |  |  |
| 10 | jobs-queued-proof | pass | 163 |  |  |
| 11 | server-ends-session | pass | 1021 |  |  |
| 12 | gate-over-jobs | pass | 22779 |  |  |
| 13 | nothing-sent-after-end | pass | 0 |  |  |
