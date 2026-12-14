# e2e a7-copy-state on windows

App c7071933, gpui-agent-cli 0.5.0, host desktop (desktop), features: press, scroll, hover, drag, paste, viewport, secondary_press, press_within, assert_states, snapshot_since, snapshot_compact, expect_fingerprint, secret_redaction, screenshot_inline.

| # | recipe | result | ms | failing step | error / note |
|---|---|---|---|---|---|
| 1 | sign-in-mock | pass | 4900 |  |  |
| 2 | finish-setup | pass | 751 |  |  |
| 3 | copy-off | pass | 4474 |  |  |
| 4 | copy-setting-on | pass | 25 |  |  |
| 5 | copy-on | pass | 6239 |  |  |
| 6 | copy-setting-waiting | pass | 9 |  |  |
| 7 | copy-waiting | pass | 5510 |  |  |
| 8 | copy-absent-shared-and-test | pass | 8821 |  |  |
