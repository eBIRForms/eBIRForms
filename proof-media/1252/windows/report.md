# e2e account-confirmations on windows

App bfa779a1, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11533 |  |  |
| 2 | setup-start | pass | 1757 |  |  |
| 3 | sign-up | pass | 8832 |  |  |
| 4 | tax-year | pass | 5192 |  |  |
| 5 | profile-facts | pass | 65 |  |  |
| 6 | fill-valid-2551q | pass | 15787 |  |  |
| 7 | feed-stage-sync | pass | 381 |  |  |
| 8 | feed-match-raw-proof | pass | 3827 |  |  |
