# e2e account-confirmations on windows

App 7f960680, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5483 |  |  |
| 2 | setup-start | pass | 893 |  |  |
| 3 | sign-up | pass | 9649 |  |  |
| 4 | tax-year | pass | 4563 |  |  |
| 5 | profile-facts | pass | 98 |  |  |
| 6 | fill-valid-2551q | pass | 14727 |  |  |
| 7 | feed-stage-sync | pass | 345 |  |  |
| 8 | feed-match-raw-proof | pass | 4078 |  |  |
