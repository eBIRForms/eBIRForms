# e2e verify-tin-create on macos

App 0523454d, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4896 |  |  |
| 2 | setup-start | pass | 1020 |  |  |
| 3 | verify-fill | pass | 7926 |  |  |
| 4 | verify-start | pass | 1453 |  |  |
| 5 | verify-tin-paper | pass | 124 |  |  |
| 6 | verify-partial | pass | 8299 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 55 |  |  |
| 8 | verify-selfie-paper | pass | 80 |  |  |
| 9 | verify-create-review | pass | 3421 |  |  |
| 10 | verify-needs-fix | pass | 90 |  |  |
| 11 | verify-fix-card | pass | 1034 |  |  |
