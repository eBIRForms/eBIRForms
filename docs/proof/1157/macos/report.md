# e2e verify-tin-create on macos

App a0f71f2d, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4831 |  |  |
| 2 | setup-start | pass | 900 |  |  |
| 3 | verify-fill | pass | 7735 |  |  |
| 4 | verify-start | pass | 1419 |  |  |
| 5 | verify-tin-paper | pass | 67 |  |  |
| 6 | verify-partial | pass | 8270 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 73 |  |  |
| 8 | verify-selfie-paper | pass | 75 |  |  |
| 9 | verify-create-review | pass | 2631 |  |  |
| 10 | verify-needs-fix | pass | 72 |  |  |
| 11 | verify-fix-card | pass | 1084 |  |  |
