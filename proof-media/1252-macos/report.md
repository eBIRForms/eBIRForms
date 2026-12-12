# e2e account-confirmations on macos

App 0b92ebb5, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5269 |  |  |
| 2 | setup-start | pass | 572 |  |  |
| 3 | sign-up | pass | 8174 |  |  |
| 4 | tax-year | pass | 5948 |  |  |
| 5 | profile-facts | pass | 72 |  |  |
| 6 | fill-valid-2551q | pass | 18554 |  |  |
| 7 | feed-stage-sync | pass | 317 |  |  |
| 8 | feed-match-raw-proof | pass | 6232 |  |  |
