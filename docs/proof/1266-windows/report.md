# e2e a7-copy-state on windows

App 81d1869a, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 4906 |  |  |
| 2 | finish-setup | pass | 736 |  |  |
| 3 | copy-off | pass | 4195 |  |  |
| 4 | copy-setting-on | pass | 28 |  |  |
| 5 | copy-on | pass | 6094 |  |  |
| 6 | copy-setting-waiting | pass | 13 |  |  |
| 7 | copy-waiting | pass | 5238 |  |  |
| 8 | copy-absent-shared-and-test | pass | 8600 |  |  |
