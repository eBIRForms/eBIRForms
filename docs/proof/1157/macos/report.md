# e2e verify-tin-create on macos

App 1bf7888a, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 4762 |  |  |
| 2 | setup-start | pass | 628 |  |  |
| 3 | verify-fill | pass | 7968 |  |  |
| 4 | verify-start | pass | 1365 |  |  |
| 5 | verify-tin-paper | pass | 105 |  |  |
| 6 | verify-partial | pass | 8237 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 99 |  |  |
| 8 | verify-selfie-paper | pass | 77 |  |  |
| 9 | verify-create-review | pass | 2672 |  |  |
| 10 | verify-needs-fix | pass | 66 |  |  |
| 11 | verify-fix-card | pass | 992 |  |  |
