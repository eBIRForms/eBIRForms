# e2e a7-copy-state on windows

App 8983b6fa, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5101 |  |  |
| 2 | finish-setup | pass | 747 |  |  |
| 3 | copy-off | pass | 2935 |  |  |
| 4 | copy-setting-on | pass | 23 |  |  |
| 5 | copy-on | pass | 3876 |  |  |
| 6 | copy-setting-waiting | pass | 23 |  |  |
| 7 | copy-waiting | pass | 3513 |  |  |
| 8 | copy-absent-shared-and-test | pass | 5101 |  |  |
