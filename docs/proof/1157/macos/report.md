# e2e verify-tin-create on macos

App 7a93c2d5, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5250 |  |  |
| 2 | setup-start | pass | 1482 |  |  |
| 3 | verify-fill | pass | 7719 |  |  |
| 4 | verify-start | pass | 1355 |  |  |
| 5 | verify-tin-paper | pass | 73 |  |  |
| 6 | verify-partial | pass | 7988 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 59 |  |  |
| 8 | verify-selfie-paper | pass | 81 |  |  |
| 9 | verify-create-review | pass | 1913 |  |  |
| 10 | verify-needs-fix | pass | 93 |  |  |
| 11 | verify-fix-card | pass | 1245 |  |  |
