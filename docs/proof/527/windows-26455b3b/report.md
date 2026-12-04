# e2e windows-notice-facts-mock on windows

App 26455b3b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, viewport, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4787 |  |  |
| 2 | setup-start | pass | 725 |  |  |
| 3 | sign-up | pass | 7386 |  |  |
| 4 | tax-year | pass | 4193 |  |  |
| 5 | profile-facts | pass | 119 |  |  |
| 6 | open-2551q | pass | 1942 |  |  |
| 7 | prepare-queue | pass | 19241 |  |  |
| 8 | queue-return | pass | 1236 |  |  |
| 9 | positive-send-arrives | pass | 1 |  |  |
| 10 | notice-wait-frame | pass | 364 |  |  |
| 11 | sign-out-a | pass | 3098 |  |  |
| 12 | notice-wait-gate | pass | 267 |  |  |
| 13 | account-b-sign-in | pass | 4513 |  |  |
| 14 | notice-wait-b | pass | 282 |  |  |
