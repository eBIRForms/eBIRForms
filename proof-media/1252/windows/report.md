# e2e account-confirmations on windows

App f52cf0f7, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 7327 |  |  |
| 2 | setup-start | pass | 1031 |  |  |
| 3 | sign-up | pass | 8651 |  |  |
| 4 | tax-year | pass | 4499 |  |  |
| 5 | profile-facts | pass | 62 |  |  |
| 6 | fill-valid-2551q | pass | 15782 |  |  |
| 7 | feed-stage-sync | pass | 367 |  |  |
| 8 | feed-match-raw-proof | pass | 4870 |  |  |
