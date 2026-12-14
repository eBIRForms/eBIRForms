# e2e a7-copy-state on windows

App 0f1aef9b, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5007 |  |  |
| 2 | finish-setup | pass | 728 |  |  |
| 3 | copy-off | pass | 2747 |  |  |
| 4 | copy-setting-on | pass | 21 |  |  |
| 5 | copy-on | pass | 4646 |  |  |
| 6 | copy-setting-waiting | pass | 18 |  |  |
| 7 | copy-waiting | pass | 3909 |  |  |
| 8 | copy-absent-shared-and-test | pass | 5859 |  |  |
