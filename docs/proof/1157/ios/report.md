# e2e verify-tin-create on ios

App 7a93c2d5, gpui-agent-cli 0.6.0, host mobile (phone), features: press, scroll, drag, swipe, long_press, system.back, software_keyboard, paste, system.keyboard_show, system.keyboard_hide, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock-fresh | pass | 11886 |  |  |
| 2 | setup-start | pass | 1656 |  |  |
| 3 | verify-fill | pass | 25240 |  |  |
| 4 | verify-start | pass | 1220 |  |  |
| 5 | verify-tin-paper | pass | 1113 |  |  |
| 6 | verify-partial | pass | 7485 |  |  |
| 7 | verify-tin-paper-after-switch | pass | 1109 |  |  |
| 8 | verify-selfie-paper | pass | 1117 |  |  |
| 9 | verify-create-review | pass | 1866 |  |  |
| 10 | verify-needs-fix | pass | 1131 |  |  |
| 11 | verify-fix-card | pass | 2353 |  |  |
