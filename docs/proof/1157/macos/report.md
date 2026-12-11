# e2e verify-tin-create on macos

App 16b28d98, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 5058 |  |  |
| 2 | setup-start | pass | 616 |  |  |
| 3 | verify-fill | pass | 7878 |  |  |
| 4 | verify-start | pass | 1416 |  |  |
| 5 | verify-tin-paper | pass | 111 |  |  |
| 6 | verify-partial | pass | 8394 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 108 |  |  |
| 8 | verify-selfie-paper | pass | 90 |  |  |
| 9 | verify-create-review | pass | 2727 |  |  |
| 10 | verify-needs-fix | pass | 62 |  |  |
| 11 | verify-fix-card | pass | 1016 |  |  |
