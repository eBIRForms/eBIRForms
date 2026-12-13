# e2e account-confirmations on windows

App 4a2b76ed, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5000 |  |  |
| 2 | setup-start | pass | 774 |  |  |
| 3 | sign-up | pass | 8550 |  |  |
| 4 | tax-year | pass | 4361 |  |  |
| 5 | profile-facts | pass | 84 |  |  |
| 6 | fill-valid-2551q | pass | 14819 |  |  |
| 7 | feed-stage-sync | pass | 393 |  |  |
| 8 | feed-match-raw-proof | pass | 3893 |  |  |
