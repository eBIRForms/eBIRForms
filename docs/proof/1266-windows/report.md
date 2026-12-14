# e2e a7-copy-state on windows

App ffcd7755, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 4798 |  |  |
| 2 | finish-setup | pass | 741 |  |  |
| 3 | copy-off | pass | 2881 |  |  |
| 4 | copy-setting-on | pass | 38 |  |  |
| 5 | copy-on | pass | 3833 |  |  |
| 6 | copy-setting-waiting | pass | 14 |  |  |
| 7 | copy-waiting | pass | 3241 |  |  |
| 8 | copy-absent-shared-and-test | pass | 4963 |  |  |
