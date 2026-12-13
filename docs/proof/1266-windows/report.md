# e2e a7-copy-state on windows

App 20943cf8, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 5380 |  |  |
| 2 | finish-setup | pass | 977 |  |  |
| 3 | copy-off | pass | 3082 |  |  |
| 4 | copy-setting-on | pass | 66 |  |  |
| 5 | copy-on | pass | 8486 |  |  |
| 6 | copy-setting-waiting | pass | 2 |  |  |
| 7 | copy-waiting | pass | 4832 |  |  |
| 8 | copy-absent-shared-and-test | pass | 6259 |  |  |
