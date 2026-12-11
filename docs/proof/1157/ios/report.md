# e2e verify-tin-create on ios

App 332d32c7, gpui-agent-cli 0.6.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 12019 |  |  |
| 2 | setup-start | pass | 1655 |  |  |
| 3 | verify-fill | pass | 25199 |  |  |
| 4 | verify-start | pass | 1232 |  |  |
| 5 | verify-tin-paper | pass | 1116 |  |  |
| 6 | verify-partial | pass | 7420 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 1091 |  |  |
| 8 | verify-selfie-paper | pass | 1091 |  |  |
| 9 | verify-create-review | pass | 2327 |  |  |
| 10 | verify-needs-fix | pass | 1116 |  |  |
| 11 | verify-fix-card | pass | 2440 |  |  |
