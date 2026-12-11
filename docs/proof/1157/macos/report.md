# e2e verify-tin-create on macos

App 7d40e8af, gpui-agent-cli 0.6.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 6087 |  |  |
| 2 | setup-start | pass | 589 |  |  |
| 3 | verify-fill | pass | 8054 |  |  |
| 4 | verify-start | pass | 1445 |  |  |
| 5 | verify-tin-paper | pass | 101 |  |  |
| 6 | verify-partial | pass | 8098 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 64 |  |  |
| 8 | verify-selfie-paper | pass | 72 |  |  |
| 9 | verify-create-review | pass | 2648 |  |  |
| 10 | verify-needs-fix | pass | 59 |  |  |
| 11 | verify-fix-card | pass | 1035 |  |  |
