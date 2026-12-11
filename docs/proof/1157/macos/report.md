# e2e verify-tin-create on macos

App 332d32c7, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4836 |  |  |
| 2 | setup-start | pass | 567 |  |  |
| 3 | verify-fill | pass | 7861 |  |  |
| 4 | verify-start | pass | 1447 |  |  |
| 5 | verify-tin-paper | pass | 67 |  |  |
| 6 | verify-partial | pass | 8016 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 89 |  |  |
| 8 | verify-selfie-paper | pass | 67 |  |  |
| 9 | verify-create-review | pass | 1859 |  |  |
| 10 | verify-needs-fix | pass | 60 |  |  |
| 11 | verify-fix-card | pass | 1087 |  |  |
